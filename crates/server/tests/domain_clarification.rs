//! 澄清域（clarification）的协议方法：参数校验与待答查询。

use std::sync::{Arc, Mutex};

use agent_api::state::{AppState, Paths};
use agent_protocol::jsonrpc::{codes, Message, Request};
use agent_server::dispatch::Server;
use agent_server::sink::{LineWriter, ProtocolEventSink};
use serde_json::{json, Value};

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

fn test_server(dir: &std::path::Path) -> Arc<Server> {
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
    Arc::new(Server::new(state, sink))
}

fn request(method: &str, params: Value) -> Message {
    Message::Request(Request {
        id: 1,
        method: method.to_string(),
        params,
    })
}

fn result_of(outcome: &agent_server::dispatch::Outcome) -> Value {
    match outcome.response.as_ref().expect("response") {
        Message::Response { result, .. } => result.clone(),
        other => panic!("expected response, got {other:?}"),
    }
}

fn error_code(outcome: &agent_server::dispatch::Outcome) -> i64 {
    match outcome.response.as_ref().expect("response") {
        Message::Error { error, .. } => error.code,
        other => panic!("expected error, got {other:?}"),
    }
}

#[tokio::test]
async fn pending_without_session_is_null() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    // 会话没有待答澄清时返回 null。
    let outcome = server
        .handle(request(
            "clarification.get_pending",
            json!({ "session_id": "missing-session" }),
        ))
        .await;
    assert!(result_of(&outcome).is_null());
}

#[tokio::test]
async fn pending_missing_session_id_is_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    // 缺少 session_id 返回参数错误。
    let outcome = server
        .handle(request("clarification.get_pending", json!({})))
        .await;
    assert_eq!(error_code(&outcome), codes::INVALID_PARAMS);
}
