use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::{broadcast, mpsc, oneshot, Mutex};

use agent_protocol::initialize::{InitializeParams, InitializeResult};
use agent_protocol::jsonrpc::{self, codes, EventFrame, Message, Request, RpcError};
use agent_protocol::methods;

use crate::transport::{Transport, TransportRead, TransportWrite};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("rpc error {0:?}")]
    Rpc(RpcError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("connection closed")]
    Closed,
    #[error("protocol error: {0}")]
    Protocol(String),
}

impl ClientError {
    pub fn code(&self) -> i64 {
        match self {
            ClientError::Rpc(e) => e.code,
            ClientError::Io(_) | ClientError::Closed | ClientError::Protocol(_) => codes::INTERNAL,
        }
    }
}

type PendingResult = Result<serde_json::Value, ClientError>;

struct ConnectionState {
    pending: HashMap<u64, oneshot::Sender<PendingResult>>,
    closed: bool,
}

type SharedState = Arc<Mutex<ConnectionState>>;

pub struct Client {
    tx: mpsc::Sender<String>,
    state: SharedState,
    events: broadcast::Sender<EventFrame>,
    next_id: AtomicU64,
    last_seq: AtomicU64,
}

impl Client {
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
        self.last_seq.store(result.last_seq, Ordering::SeqCst);
        Ok(result)
    }

    pub fn last_seq(&self) -> u64 {
        self.last_seq.load(Ordering::SeqCst)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EventFrame> {
        self.events.subscribe()
    }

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
