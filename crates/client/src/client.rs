//! 请求多路复用器。
//!
//! 一个 [`Client`] 背后只有一条连接：写任务独占写半边，读任务独占读半边。
//! 调用方并发发起请求时，各自拿到递增 id 与一个 oneshot 通道；读任务把
//! 响应按 id 交还，把事件推给广播频道。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<serde_json::Value, RpcError>>>>>;

/// 与单个服务端进程/管道通信的客户端。
pub struct Client {
    tx: mpsc::Sender<String>,
    pending: Pending,
    events: broadcast::Sender<EventFrame>,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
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
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));

        tokio::spawn(write_loop(write, rx, closed.clone()));
        tokio::spawn(read_loop(
            read,
            pending.clone(),
            events.clone(),
            closed.clone(),
        ));

        Self {
            tx,
            pending,
            events,
            next_id: AtomicU64::new(1),
            closed,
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
        serde_json::from_value(result)
            .map_err(|error| ClientError::Protocol(format!("decode initialize result: {error}")))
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
        if self.closed.load(Ordering::SeqCst) {
            return Err(ClientError::Closed);
        }

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (response_tx, response_rx) = oneshot::channel();
        self.pending.lock().await.insert(id, response_tx);

        let frame = Message::Request(Request {
            id,
            method: method.to_string(),
            params,
        });

        if self.tx.send(jsonrpc::encode(&frame)).await.is_err() {
            self.pending.lock().await.remove(&id);
            return Err(ClientError::Closed);
        }

        match response_rx.await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => Err(ClientError::Rpc(error)),
            Err(_) => Err(ClientError::Closed),
        }
    }
}

async fn write_loop(
    mut write: Box<dyn TransportWrite>,
    mut rx: mpsc::Receiver<String>,
    closed: Arc<AtomicBool>,
) {
    while let Some(line) = rx.recv().await {
        if let Err(e) = write.send_line(line).await {
            log::warn!("client write half failed: {e}");
            closed.store(true, Ordering::SeqCst);
            break;
        }
    }
}

async fn read_loop(
    mut read: Box<dyn TransportRead>,
    pending: Pending,
    events: broadcast::Sender<EventFrame>,
    closed: Arc<AtomicBool>,
) {
    loop {
        match read.recv_line().await {
            Ok(Some(line)) => match jsonrpc::decode(&line) {
                Ok(Message::Response { id, result }) => resolve(&pending, id, Ok(result)).await,
                Ok(Message::Error { id, error }) => resolve(&pending, id, Err(error)).await,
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

    closed.store(true, Ordering::SeqCst);
    // 丢弃未完成的响应通道，等待方会收到 `Closed`。
    pending.lock().await.clear();
}

async fn resolve(
    pending: &Pending,
    id: u64,
    outcome: Result<serde_json::Value, RpcError>,
) {
    if let Some(tx) = pending.lock().await.remove(&id) {
        let _ = tx.send(outcome);
    } else {
        log::warn!("response for unknown request id {id}");
    }
}
