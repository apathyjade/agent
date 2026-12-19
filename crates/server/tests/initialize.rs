//! `initialize` 握手：状态上报与 `since_seq` 补发。

use std::sync::{Arc, Mutex};

use agent_api::state::{AppState, Paths};
use agent_core::events::EventSink;
use agent_protocol::initialize::InitializeResult;
use agent_protocol::jsonrpc::{Message, Request};
use agent_server::dispatch::Server;
use agent_server::sink::{LineWriter, ProtocolEventSink};
use serde_json::{json, Value};

/// 收下所有写出的行，测试里不需要断言内容。
#[derive(Default)]
struct MemoryWriter {
    lines: Mutex<Vec<String>>,
}

impl LineWriter for MemoryWriter {
    fn write_line(&self, line: String) {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(line);
    }
}

/// 在隔离目录里装配真实 [`AppState`]，并挂上可补发的事件泵。
fn test_server(dir: &std::path::Path) -> (Arc<Server>, Arc<ProtocolEventSink>, Arc<AppState>) {
    let paths = Paths {
        data_dir: dir.join("data"),
        config_dir: dir.join("config"),
        resource_dir: dir.join("resource"),
    };
    let sink = Arc::new(ProtocolEventSink::new(
        Arc::new(MemoryWriter::default()),
        10,
    ));
    let state = Arc::new(AppState::new(sink.clone(), paths).expect("AppState should build"));
    let server = Arc::new(Server::new(state.clone(), sink.clone()));
    (server, sink, state)
}

fn request(method: &str, params: Value) -> Message {
    Message::Request(Request {
        id: 1,
        method: method.to_string(),
        params,
    })
}

/// 取响应里的 result 字段。
fn result_of(outcome: &agent_server::dispatch::Outcome) -> Value {
    match outcome.response.as_ref().expect("response") {
        Message::Response { result, .. } => result.clone(),
        other => panic!("expected response, got {other:?}"),
    }
}

#[tokio::test]
async fn initialize_reports_state_and_replays_after_since_seq() {
    let dir = tempfile::tempdir().unwrap();
    let (server, sink, _state) = test_server(dir.path());
    sink.emit("stream_chunk", None, None, json!({ "i": 1 }));
    sink.emit("stream_chunk", None, None, json!({ "i": 2 }));

    let outcome = server
        .handle(request(
            "initialize",
            json!({ "client_version": "t", "since_seq": 1 }),
        ))
        .await;

    let result: InitializeResult = serde_json::from_value(result_of(&outcome)).unwrap();
    assert_eq!(result.protocol_version, agent_protocol::PROTOCOL_VERSION);
    assert!(!result.busy);
    assert_eq!(result.last_seq, 2);
    assert_eq!(
        outcome.replay.iter().map(|f| f.seq).collect::<Vec<_>>(),
        vec![2]
    );
}

#[tokio::test]
async fn initialize_reports_busy_when_a_turn_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let (server, _sink, state) = test_server(dir.path());
    state.turn_logs.begin("s1", Some("t1"), "hi", false);

    let outcome = server.handle(request("initialize", json!({}))).await;

    let result: InitializeResult = serde_json::from_value(result_of(&outcome)).unwrap();
    assert!(result.busy);
    assert_eq!(result.last_seq, 0);
    assert!(outcome.replay.is_empty());
}

#[tokio::test]
async fn handshake_window_replays_events_emitted_before_subscribe() {
    let dir = tempfile::tempdir().unwrap();
    let (server, sink, _state) = test_server(dir.path());

    // 第一次握手只建立游标，不补发历史。
    let first = server
        .handle(request("initialize", json!({ "client_version": "t" })))
        .await;
    let first_result: InitializeResult = serde_json::from_value(result_of(&first)).unwrap();
    assert_eq!(first_result.last_seq, 0);
    assert!(first.replay.is_empty());

    // 握手完成后到订阅补发前广播的事件落在窗口内。
    for i in 1..=3 {
        sink.emit("stream_chunk", None, None, json!({ "i": i }));
    }

    let second = server
        .handle(request(
            "initialize",
            json!({ "client_version": "t", "since_seq": first_result.last_seq }),
        ))
        .await;
    let second_result: InitializeResult = serde_json::from_value(result_of(&second)).unwrap();
    assert_eq!(second_result.last_seq, 3);
    assert_eq!(
        second.replay.iter().map(|f| f.seq).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
}

#[tokio::test]
async fn initialize_rejects_bad_params() {
    let dir = tempfile::tempdir().unwrap();
    let (server, _sink, _state) = test_server(dir.path());

    let outcome = server
        .handle(request("initialize", json!({ "since_seq": "nope" })))
        .await;

    match outcome.response.as_ref().expect("response") {
        Message::Error { error, .. } => assert_eq!(error.code, -32602),
        other => panic!("expected error, got {other:?}"),
    }
}
