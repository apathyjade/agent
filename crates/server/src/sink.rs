//! 协议帧的出口与事件泵。
//!
//! stdout 只能出现协议帧，因此所有写操作都收敛到 [`LineWriter`]；日志一律走
//! stderr。事件泵给每条事件分配全局递增 `seq`，客户端据此判断是否丢帧。

use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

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

/// 把业务事件编码成协议事件帧。
pub struct ProtocolEventSink {
    out: Arc<dyn LineWriter>,
    seq: AtomicU64,
}

impl ProtocolEventSink {
    /// 绑定一个出口；`seq` 从 1 开始。
    pub fn new(out: Arc<dyn LineWriter>) -> Self {
        Self {
            out,
            seq: AtomicU64::new(0),
        }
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
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let frame = EventFrame {
            topic: topic.to_string(),
            seq,
            session_id: session_id.map(str::to_string),
            turn_id: turn_id.map(str::to_string),
            payload,
        };
        self.out
            .write_line(jsonrpc::encode(&Message::Event(frame)));
    }
}
