//! `session.*` 会话增删改查与回合日志方法。

use std::sync::{Arc, Mutex};

use agent_api::state::{AppState, Paths};
use agent_protocol::jsonrpc::{Message, Request};
use agent_server::dispatch::{Outcome, Server};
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

fn result_of(outcome: &Outcome) -> Value {
    match outcome.response.as_ref().expect("response") {
        Message::Response { result, .. } => result.clone(),
        other => panic!("expected response, got {other:?}"),
    }
}

fn error_code(outcome: &Outcome) -> i64 {
    match outcome.response.as_ref().expect("response") {
        Message::Error { error, .. } => error.code,
        other => panic!("expected error, got {other:?}"),
    }
}

#[tokio::test]
async fn session_crud_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1" }),
        ))
        .await;
    let id = result_of(&created)["id"]
        .as_str()
        .expect("session id")
        .to_string();

    let fetched = server
        .handle(request("session.get_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&fetched)["title"], "T");

    let retitled = server
        .handle(request(
            "session.update_session_title",
            json!({ "id": id, "title": "T2" }),
        ))
        .await;
    assert_eq!(result_of(&retitled), Value::Null);

    let listed = server
        .handle(request("session.list_sessions", json!({})))
        .await;
    assert!(result_of(&listed)
        .as_array()
        .expect("sessions")
        .iter()
        .any(|s| s["id"] == id && s["title"] == "T2"));

    let messages = server
        .handle(request("session.get_messages", json!({ "session_id": id })))
        .await;
    assert_eq!(result_of(&messages), json!([]));

    let archived = server
        .handle(request("session.archive_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&archived), Value::Null);

    let deleted = server
        .handle(request("session.delete_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&deleted), Value::Null);
}

#[tokio::test]
async fn missing_session_id_returns_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("session.get_session", json!({})))
        .await;
    assert_eq!(error_code(&outcome), -32602);
}

#[tokio::test]
async fn list_children_returns_only_this_parents_children() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let parent = agent_api::session::create_session(
        server.state(),
        "父会话".to_string(),
        "m".to_string(),
        "p".to_string(),
        None,
        None,
        None,
    )
    .await
    .expect("parent");
    let other = agent_api::session::create_session(
        server.state(),
        "别的会话".to_string(),
        "m".to_string(),
        "p".to_string(),
        None,
        None,
        None,
    )
    .await
    .expect("other");
    let child = {
        let db = server.state().db.lock().await;
        db.create_subagent_session(&parent.id, "explorer", "子会话", "m", "p", None)
            .expect("child")
    };

    let listed = server
        .handle(request("session.list_sessions", json!({})))
        .await;
    let listed = result_of(&listed);
    let listed = listed.as_array().expect("sessions");
    assert!(listed.iter().any(|s| s["id"] == parent.id));
    assert!(listed.iter().all(|s| s["id"] != child.id));

    let children = server
        .handle(request(
            "session.list_children",
            json!({ "session_id": parent.id }),
        ))
        .await;
    let children = result_of(&children);
    let children = children.as_array().expect("children");
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["id"], child.id);
    assert_eq!(children[0]["running"], false);
    assert_eq!(children[0]["parent_session_id"], parent.id);

    let empty = server
        .handle(request(
            "session.list_children",
            json!({ "session_id": other.id }),
        ))
        .await;
    assert_eq!(result_of(&empty), json!([]));

    let missing = server
        .handle(request("session.list_children", json!({})))
        .await;
    assert_eq!(error_code(&missing), -32602);
}
