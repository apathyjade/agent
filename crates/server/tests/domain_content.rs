//! 内容域（memory / persona / prompt）的协议方法：happy path 与参数校验。

use std::sync::{Arc, Mutex};

use agent_api::state::{AppState, Paths};
use agent_protocol::jsonrpc::{Message, Request};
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
async fn memory_create_then_get() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "memory.create_memory",
            json!({ "params": { "content": "remember this", "tags": ["t1"] } }),
        ))
        .await;
    let created = result_of(&created);
    let id = created["id"].as_str().expect("id").to_string();

    let fetched = server
        .handle(request("memory.get_memory", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&fetched)["content"], "remember this");
}

#[tokio::test]
async fn persona_create_then_list() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "persona.create_persona",
            json!({
                "params": {
                    "name": "tester",
                    "system_prompt": "You test things.",
                }
            }),
        ))
        .await;
    assert_eq!(result_of(&created)["name"], "tester");

    let listed = server
        .handle(request("persona.list_personas", json!({})))
        .await;
    let personas = result_of(&listed)
        .as_array()
        .expect("personas array")
        .clone();
    assert!(personas.iter().any(|p| p["name"] == "tester"));
}

#[tokio::test]
async fn prompt_create_then_set_default() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "prompt.create_system_prompt",
            json!({ "name": "p1", "content": "be nice" }),
        ))
        .await;
    let created = result_of(&created);
    let id = created["id"].as_str().expect("id").to_string();

    let set = server
        .handle(request(
            "prompt.set_default_system_prompt",
            json!({ "id": id }),
        ))
        .await;
    assert_eq!(result_of(&set), Value::Null);

    let default = server
        .handle(request("prompt.get_default_system_prompt", json!({})))
        .await;
    assert_eq!(result_of(&default)["id"], id);
}

#[tokio::test]
async fn malformed_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let missing_id = server.handle(request("memory.get_memory", json!({}))).await;
    assert_eq!(error_code(&missing_id), -32602);

    let bad_params = server
        .handle(request("persona.create_persona", json!({ "params": 1 })))
        .await;
    assert_eq!(error_code(&bad_params), -32602);
}
