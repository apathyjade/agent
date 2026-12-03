//! 协议帧的出口与事件泵。
//!
//! stdout 只能出现协议帧，因此所有写操作都收敛到 [`LineWriter`]；日志一律走
//! stderr。事件泵给每条事件分配全局递增 `seq`，客户端据此判断是否丢帧。

use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use agent_core::events::EventSink;
use agent_protocol::jsonrpc::{self, EventFrame, Message};

/// 按行写出协议帧的出口。
///
/// 实现必须线程安全：事件泵与请求响应可能来自不同任务。
pub trait LineWriter: Send + Sync {
    /// 写出一整行（实现负责补行尾换行并刷新）。
    fn write_line(&self, line: String);
}

/// 写到进程 stdout 的出口。
pub struct StdoutLineWriter {
    out: Mutex<std::io::Stdout>,
}

impl StdoutLineWriter {
    /// 构造并返回可共享的句柄。
    pub fn shared() -> Arc<dyn LineWriter> {
        Arc::new(Self {
            out: Mutex::new(std::io::stdout()),
        })
    }
}

impl LineWriter for StdoutLineWriter {
    fn write_line(&self, line: String) {
        let mut out = self
            .out
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // 管道已断开时无处可说，只能静默丢弃。
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

/// 事件历史默认保留条数。断线重连时最多补发这么多条。
pub const HISTORY_CAPACITY: usize = 2000;

/// 把业务事件编码成协议事件帧，并保留最近若干帧供补发。
pub struct ProtocolEventSink {
    out: Arc<dyn LineWriter>,
    seq: AtomicU64,
    capacity: usize,
    history: Mutex<VecDeque<EventFrame>>,
}

impl ProtocolEventSink {
    /// 绑定一个出口；`seq` 从 1 开始，历史最多保留 `capacity` 帧。
    pub fn new(out: Arc<dyn LineWriter>, capacity: usize) -> Self {
        Self {
            out,
            seq: AtomicU64::new(0),
            capacity,
            history: Mutex::new(VecDeque::new()),
        }
    }

    /// 取序号大于 `seq` 的历史帧，用于断线补发。
    ///
    /// 若 `seq` 已被淘汰，返回的帧不会接续客户端持有的序号；调用方应结合
    /// [`Self::last_seq`] 判断缺口，而不是假定补发是连续的。
    pub fn since(&self, seq: u64) -> Vec<EventFrame> {
        let history = self
            .history
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        history
            .iter()
            .filter(|frame| frame.seq > seq)
            .cloned()
            .collect()
    }

    /// 当前事件流的最大序号；没有事件时为 0。
    pub fn last_seq(&self) -> u64 {
        self.seq.load(Ordering::Relaxed)
    }
}

impl EventSink for ProtocolEventSink {
    fn emit(
        &self,
        topic: &str,
        session_id: Option<&str>,
        turn_id: Option<&str>,
        payload: serde_json::Value,
    ) {
        // 序号分配与入历史放在同一把锁里，保证 `since` 看到的总是连续前缀。
        let frame = {
            let mut history = self
                .history
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
            let frame = EventFrame {
                topic: topic.to_string(),
                seq,
                session_id: session_id.map(str::to_string),
                turn_id: turn_id.map(str::to_string),
                payload,
            };
            if self.capacity > 0 {
                while history.len() >= self.capacity {
                    history.pop_front();
                }
                history.push_back(frame.clone());
            }
            frame
        };
        self.out
            .write_line(jsonrpc::encode(&Message::Event(frame)));
    }
}

/// 把写入分发给所有订阅者的广播出口。
///
/// 事件泵只往这里写一份，由它复制给每条连接。断开的连接用 [`Self::remove`]
/// 摘掉，之后不再收到任何行。
pub struct BroadcastWriter {
    next_id: AtomicU64,
    subscribers: Mutex<Vec<(u64, Arc<dyn LineWriter>)>>,
}

impl BroadcastWriter {
    /// 构造并返回可共享的句柄。
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            next_id: AtomicU64::new(0),
            subscribers: Mutex::new(Vec::new()),
        })
    }

    /// 订阅一条出口，返回订阅号用于后续摘除。
    pub fn add(&self, writer: Arc<dyn LineWriter>) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((id, writer));
        id
    }

    /// 摘除一条已断开的订阅；重复摘除是安全的。
    pub fn remove(&self, id: u64) {
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|(existing, _)| *existing != id);
    }

    /// 当前订阅者数量。
    pub fn len(&self) -> usize {
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// 是否没有订阅者。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl LineWriter for BroadcastWriter {
    fn write_line(&self, line: String) {
        // 复制一份订阅者快照再写，避免持锁调用写端导致长时间阻塞广播。
        let targets: Vec<Arc<dyn LineWriter>> = self
            .subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .map(|(_, writer)| writer.clone())
            .collect();
        for writer in targets {
            writer.write_line(line.clone());
        }
    }
}

/// 把行塞进无界通道的出口，供单条连接的写任务消费。
///
/// `send` 不阻塞事件泵；接收端消失后静默丢弃。
pub struct ChannelWriter {
    tx: mpsc::UnboundedSender<String>,
}

impl ChannelWriter {
    /// 构造出口与对应的接收端。
    pub fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Arc::new(Self { tx }), rx)
    }
}

impl LineWriter for ChannelWriter {
    fn write_line(&self, line: String) {
        // 连接已断开时无人接收，丢弃即可，不影响其他订阅者。
        let _ = self.tx.send(line);
    }
}
