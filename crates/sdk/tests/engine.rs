use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agent_client::{Client, Transport, TransportRead, TransportWrite};
use agent_core::clarify::ClarificationOutcome;
use agent_core::paths::Paths;
use agent_protocol::events::STREAM_CHUNK;
use agent_protocol::jsonrpc::{self, EventFrame, Message, RpcError};
use agent_sdk::{CreateSessionOptions, Engine, EngineOptions};
use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

struct TcpTransport(TcpStream);

struct TcpRead(BufReader<ReadHalf<TcpStream>>);

struct TcpWrite(WriteHalf<TcpStream>);

impl Transport for TcpTransport {
    type Read = TcpRead;
    type Write = TcpWrite;

    fn split(self) -> (Self::Read, Self::Write) {
        let (read, write) = tokio::io::split(self.0);
        (TcpRead(BufReader::new(read)), TcpWrite(write))
    }
}

#[async_trait]
impl TransportRead for TcpRead {
    async fn recv_line(&mut self) -> std::io::Result<Option<String>> {
        let mut buf = String::new();
        let n = self.0.read_line(&mut buf).await?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(buf.trim_end_matches(['\r', '\n']).to_string()))
    }
}

#[async_trait]
impl TransportWrite for TcpWrite {
    async fn send_line(&mut self, line: String) -> std::io::Result<()> {
        self.0.write_all(line.as_bytes()).await?;
        self.0.write_all(b"\n").await?;
        self.0.flush().await
    }
}

fn stream_event(seq: u64, session_id: &str, content: &str) -> EventFrame {
    EventFrame {
        topic: STREAM_CHUNK.to_string(),
        seq,
        session_id: Some(session_id.to_string()),
        turn_id: None,
        payload: json!({
            "content": content,
            "done": false,
            "tool_calls": null,
            "session_id": session_id
        }),
    }
}

async fn write_message(writer: &mut tokio::net::tcp::OwnedWriteHalf, msg: &Message) {
    writer
        .write_all(jsonrpc::encode(msg).as_bytes())
        .await
        .unwrap();
    writer.write_all(b"\n").await.unwrap();
    writer.flush().await.unwrap();
}

async fn run_mock_server(listener: TcpListener, seen: Arc<Mutex<Vec<(String, Value)>>>) {
    let (stream, _) = listener.accept().await.unwrap();
    let (read, mut writer) = stream.into_split();
    let mut reader = BufReader::new(read);
    let mut initialize_count = 0u64;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).await.unwrap();
        if n == 0 {
            break;
        }
        let Ok(Message::Request(request)) = jsonrpc::decode(line.trim_end()) else {
            break;
        };
        seen.lock()
            .await
            .push((request.method.clone(), request.params.clone()));
        let id = request.id;
        let mut replay = Vec::new();
        let result = match request.method.as_str() {
            "initialize" => {
                initialize_count += 1;
                let since = request.params.get("since_seq").and_then(Value::as_u64);
                let last_seq = if let Some(since) = since {
                    for seq in since.saturating_sub(1)..=3 {
                        match seq {
                            2 => replay.push(stream_event(2, "s2", "dup")),
                            3 => replay.push(stream_event(3, "s1", "replayed")),
                            _ => {}
                        }
                    }
                    3
                } else if initialize_count == 1 {
                    0
                } else {
                    3
                };
                json!({
                    "protocol_version": 1,
                    "server_version": "mock",
                    "busy": false,
                    "last_seq": last_seq,
                    "pid": 1
                })
            }
            "mock.emit_initial" => {
                let first = Message::Event(stream_event(1, "s1", "hello"));
                let second = Message::Event(stream_event(2, "s2", "other"));
                write_message(&mut writer, &first).await;
                write_message(&mut writer, &second).await;
                Value::Null
            }
            "mock.barrier" => Value::Null,
            "session.send_message_stream" => Value::String("final answer".to_string()),
            "clarification.list_pending" => json!([]),
            "model.get_models" => json!([]),
            "tool.respond_tool_approval" | "clarification.respond" | "session.cancel" => {
                Value::Null
            }
            _ => {
                let error = Message::Error {
                    id,
                    error: RpcError::new(
                        agent_protocol::jsonrpc::codes::METHOD_NOT_FOUND,
                        "method not found",
                    ),
                };
                write_message(&mut writer, &error).await;
                continue;
            }
        };
        write_message(&mut writer, &Message::Response { id, result }).await;
        for frame in replay {
            write_message(&mut writer, &Message::Event(frame)).await;
        }
    }
}

#[tokio::test]
async fn engine_filters_events_dedupes_replay_and_sends_approval_shapes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_for_server = seen.clone();
    tokio::spawn(async move {
        run_mock_server(listener, seen_for_server).await;
    });

    let stream = TcpStream::connect(addr).await.unwrap();
    let client = Arc::new(Client::spawn(TcpTransport(stream)));
    client.initialize("test", None).await.unwrap();
    let engine = Engine::from_client(client, "test");
    let mut subscription = engine.subscribe_session("s1");

    let (driver, first) = tokio::join!(
        engine.request_value("mock.emit_initial", json!({})),
        tokio::time::timeout(Duration::from_secs(5), subscription.recv())
    );
    let first = first
        .expect("first event should arrive")
        .expect("subscription open");
    assert_eq!(first.seq, 1);
    assert_eq!(first.payload["content"], "hello");
    assert!(driver.is_ok());
    engine
        .request_value("mock.barrier", json!({}))
        .await
        .unwrap();

    for _ in 0..100 {
        if engine.last_seq() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(engine.last_seq(), 2);

    engine.reconnect().await.expect("reconnect replay");
    let replayed = tokio::time::timeout(Duration::from_secs(5), subscription.recv())
        .await
        .expect("replayed event should arrive")
        .expect("subscription open");
    assert_eq!(replayed.seq, 3);
    assert_eq!(replayed.payload["content"], "replayed");

    engine.respond_tool_approval("call-1", true).await.unwrap();
    engine
        .respond_clarification("c-1", ClarificationOutcome::Skipped)
        .await
        .unwrap();
    engine.cancel_session("s1").await.unwrap();
    let pending = engine.get_pending_clarifications("s1").await.unwrap();
    assert!(pending.is_empty());
    assert!(engine.list_models().await.unwrap().is_empty());

    let turn = engine.send_message_stream("s1", "hi").await.unwrap();
    assert_eq!(turn.session_id(), "s1");
    let text = tokio::time::timeout(Duration::from_secs(5), turn.wait())
        .await
        .expect("turn should finish")
        .expect("turn outcome");
    assert_eq!(text, "final answer");

    let seen = seen.lock().await;
    let approval = seen
        .iter()
        .find(|(method, _)| method == "tool.respond_tool_approval")
        .expect("approval request");
    assert_eq!(approval.1, json!({"id": "call-1", "approved": true}));
    let clarification = seen
        .iter()
        .find(|(method, _)| method == "clarification.respond")
        .expect("clarification request");
    assert_eq!(
        clarification.1,
        json!({"id": "c-1", "outcome": {"kind": "skipped"}})
    );
    let cancel = seen
        .iter()
        .find(|(method, _)| method == "session.cancel")
        .expect("cancel request");
    assert_eq!(cancel.1, json!({"session_id": "s1"}));
    let send = seen
        .iter()
        .find(|(method, _)| method == "session.send_message_stream")
        .expect("send request");
    assert_eq!(send.1["session_id"], "s1");
    assert_eq!(send.1["content"], "hi");
    assert!(send.1.get("tools_enabled").is_none());
    let reconnects: Vec<_> = seen
        .iter()
        .filter(|(method, params)| {
            method == "initialize" && params.get("since_seq").and_then(Value::as_u64).is_some()
        })
        .collect();
    assert_eq!(reconnects.len(), 1);
    assert_eq!(reconnects[0].1["since_seq"], 2);
}

fn unique_endpoint() -> String {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pid = std::process::id();
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\agent-sdk-test-{pid}-{n}")
    }
    #[cfg(unix)]
    {
        std::env::temp_dir()
            .join(format!("agent-sdk-test-{pid}-{n}.sock"))
            .to_string_lossy()
            .into_owned()
    }
}

fn server_binary() -> PathBuf {
    let exe = std::env::current_exe().expect("current exe");
    let dir = exe
        .parent()
        .and_then(|deps| deps.parent())
        .expect("target dir");
    let name = if cfg!(windows) {
        "agent-server.exe"
    } else {
        "agent-server"
    };
    let path = dir.join(name);
    assert!(
        path.is_file(),
        "agent-server binary must be built before sdk tests: {}",
        path.display()
    );
    path
}

#[tokio::test]
async fn engine_opens_workspace_reports_errors_and_reuses_project() {
    std::env::set_var("AGENT_SERVER_NO_BOOTSTRAP", "1");
    let dir = tempfile::tempdir().unwrap();
    let workspace_path = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace_path).unwrap();
    let paths = Paths {
        data_dir: dir.path().join("data").join("agent"),
        config_dir: dir.path().join("config").join("agent"),
        resource_dir: dir.path().join("resource"),
    };
    let options = EngineOptions::default()
        .with_paths(&paths)
        .with_binary(server_binary())
        .with_endpoint(unique_endpoint());
    let engine = Engine::connect_or_spawn(options)
        .await
        .expect("daemon should start");

    let not_ready = engine
        .open_workspace(&workspace_path, false)
        .await
        .expect_err("non-git workspace must be rejected");
    assert_eq!(not_ready.code(), Some(1004));

    let workspace = engine
        .open_workspace(&workspace_path, true)
        .await
        .expect("workspace with git init");
    assert!(workspace_path.join(".git").exists());

    let reused = engine
        .open_workspace(&workspace_path, true)
        .await
        .expect("existing project reused");
    assert_eq!(reused.project_id, workspace.project_id);

    let error = engine
        .create_session(&workspace, CreateSessionOptions::default())
        .await
        .expect_err("missing default model must fail");
    assert_eq!(error.code(), Some(1005));

    let model = engine
        .request_value("model.get_default_model", json!({}))
        .await
        .unwrap();
    assert!(model.is_null());

    let session = engine
        .create_session(
            &workspace,
            CreateSessionOptions {
                model_id: Some("test-model".to_string()),
                ..CreateSessionOptions::default()
            },
        )
        .await
        .expect("session with explicit model");
    assert_eq!(session.model_id, "test-model");
    assert_eq!(
        session.project_id.as_deref(),
        Some(workspace.project_id.as_str())
    );

    let init = engine
        .request_value("initialize", json!({"client_version": "cleanup"}))
        .await
        .unwrap();
    let pid = init["pid"].as_u64().expect("daemon pid") as u32;
    drop(engine);
    agent_client::daemon::kill_daemon(pid).expect("kill test daemon");
    tokio::time::sleep(Duration::from_millis(200)).await;
}
