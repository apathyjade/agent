//! 请求多路复用器。
//!
//! 一个 [`Client`] 背后只有一条连接：写任务独占写半边，读任务独占读半边。
//! 调用方并发发起请求时，各自拿到递增 id 与一个 oneshot 通道；读任务把
//! 响应按 id 交还，把事件推给广播频道。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::{broadcast, mpsc, oneshot, Mutex};

use agent_protocol::initialize::{InitializeParams, InitializeResult};
use agent_protocol::jsonrpc::{self, codes, EventFrame, Message, Request, RpcError};
use agent_protocol::methods;

use crate::transport::{Transport, TransportRead, TransportWrite};

/// 客户端调用失败的原因。
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// 服务端返回了 JSON-RPC 错误。
    #[error("rpc error {0:?}")]
    Rpc(RpcError),
    /// 传输层读写失败。
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// 连接已关闭（EOF、进程退出或写端失效）。
    #[error("connection closed")]
    Closed,
    /// 载荷与协议类型不匹配（编解码失败）。
    #[error("protocol error: {0}")]
    Protocol(String),
}

impl ClientError {
    /// 统一成 JSON-RPC 错误码，便于上层无差别处理。
    pub fn code(&self) -> i64 {
        match self {
            ClientError::Rpc(e) => e.code,
            ClientError::Io(_) | ClientError::Closed | ClientError::Protocol(_) => codes::INTERNAL,
        }
    }
}

/// 单个请求的等待结果。
type PendingResult = Result<serde_json::Value, ClientError>;

/// 连接状态：未完成请求与关闭标志放在同一临界区，避免关闭竞态。
struct ConnectionState {
    pending: HashMap<u64, oneshot::Sender<PendingResult>>,
    closed: bool,
}

type SharedState = Arc<Mutex<ConnectionState>>;

/// 与单个服务端进程/管道通信的客户端。
pub struct Client {
    tx: mpsc::Sender<String>,
    state: SharedState,
    events: broadcast::Sender<EventFrame>,
    next_id: AtomicU64,
    last_seq: AtomicU64,
}

impl Client {
    /// 在给定传输上启动客户端。必须在 tokio 运行时内调用。
    pub fn spawn<T: Transport>(transport: T) -> Self {
        let (read, write) = transport.split();
        Self::spawn_halves(Box::new(read), Box::new(write))
    }

    fn spawn_halves(read: Box<dyn TransportRead>, write: Box<dyn TransportWrite>) -> Self {
        let (tx, rx) = mpsc::channel::<String>(64);
        let (events, _) = broadcast::channel(256);
        let state: SharedState = Arc::new(Mutex::new(ConnectionState {
            pending: HashMap::new(),
            closed: false,
        }));

        tokio::spawn(write_loop(write, rx, state.clone()));
        tokio::spawn(read_loop(read, state.clone(), events.clone()));

        Self {
            tx,
            state,
            events,
            next_id: AtomicU64::new(1),
            last_seq: AtomicU64::new(0),
        }
    }

    /// 握手：提交客户端版本与最后已收事件序号，返回服务端状态。
    ///
    /// 调用方应先检查 [`InitializeResult::is_compatible`]，再决定是否继续交互。
    pub async fn initialize(
        &self,
        client_version: &str,
        since_seq: Option<u64>,
    ) -> Result<InitializeResult, ClientError> {
        let params = InitializeParams {
            client_version: client_version.to_string(),
            since_seq,
        };
        let params = serde_json::to_value(params)
            .map_err(|error| ClientError::Protocol(format!("encode initialize params: {error}")))?;
        let result = self.request(methods::INITIALIZE, params).await?;
        let result: InitializeResult = serde_json::from_value(result)
            .map_err(|error| ClientError::Protocol(format!("decode initialize result: {error}")))?;
        // 记录服务端事件流末尾序号，供事件泵衔接订阅窗口。
        self.last_seq.store(result.last_seq, Ordering::SeqCst);
        Ok(result)
    }

    /// 最近一次握手报告的事件流末尾序号。
    pub fn last_seq(&self) -> u64 {
        self.last_seq.load(Ordering::SeqCst)
    }

    /// 订阅服务端推送的事件。
    pub fn subscribe(&self) -> broadcast::Receiver<EventFrame> {
        self.events.subscribe()
    }

    /// 发起一次调用并等待结果。
    pub async fn request(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, ClientError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (response_tx, response_rx) = oneshot::channel();
        {
            let mut state = self.state.lock().await;
            if state.closed {
                return Err(ClientError::Closed);
            }
            state.pending.insert(id, response_tx);
        }

        let frame = Message::Request(Request {
            id,
            method: method.to_string(),
            params,
        });

        if self.tx.send(jsonrpc::encode(&frame)).await.is_err() {
            close(&self.state).await;
            return Err(ClientError::Closed);
        }

        match response_rx.await {
            Ok(result) => result,
            Err(_) => Err(ClientError::Closed),
        }
    }
}

/// 统一的关闭路径：置位关闭标志并唤醒全部 pending 请求，幂等。
async fn close(state: &SharedState) {
    let pending = {
        let mut guard = state.lock().await;
        if guard.closed {
            return;
        }
        guard.closed = true;
        std::mem::take(&mut guard.pending)
    };
    for (_, tx) in pending {
        let _ = tx.send(Err(ClientError::Closed));
    }
}

async fn write_loop(
    mut write: Box<dyn TransportWrite>,
    mut rx: mpsc::Receiver<String>,
    state: SharedState,
) {
    while let Some(line) = rx.recv().await {
        if let Err(e) = write.send_line(line).await {
            log::warn!("client write half failed: {e}");
            close(&state).await;
            return;
        }
    }
    close(&state).await;
}

async fn read_loop(
    mut read: Box<dyn TransportRead>,
    state: SharedState,
    events: broadcast::Sender<EventFrame>,
) {
    loop {
        match read.recv_line().await {
            Ok(Some(line)) => match jsonrpc::decode(&line) {
                Ok(Message::Response { id, result }) => {
                    resolve(&state, id, Ok(result)).await;
                }
                Ok(Message::Error { id, error }) => {
                    resolve(&state, id, Err(error)).await;
                }
                Ok(Message::Event(frame)) => {
                    let _ = events.send(frame);
                }
                Ok(Message::Request(req)) => {
                    log::warn!("server sent unexpected request `{}`", req.method);
                }
                Err(e) => {
                    // 单帧损坏不应中断整条连接。
                    log::warn!("dropping malformed frame: {e}");
                }
            },
            Ok(None) => break,
            Err(e) => {
                log::warn!("client read half failed: {e}");
                break;
            }
        }
    }

    // 读端结束也走统一关闭路径，唤醒全部未完成请求。
    close(&state).await;
}

async fn resolve(state: &SharedState, id: u64, outcome: Result<serde_json::Value, RpcError>) {
    let tx = state.lock().await.pending.remove(&id);
    if let Some(tx) = tx {
        let _ = tx.send(outcome.map_err(ClientError::Rpc));
    } else {
        log::warn!("response for unknown request id {id}");
    }
}
