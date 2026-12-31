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
async fn memory_config_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let initial = result_of(
        &server
            .handle(request("memory.get_memory_config", json!({})))
            .await,
    );
    assert_eq!(initial["provider"], "file");

    let mcp_config = json!({
        "provider": "mcp",
        "mcp": {
            "server": "mem",
            "recall": { "tool": "search" },
            "remember": { "tool": "add" }
        }
    });
    let updated = server
        .handle(request(
            "memory.update_memory_config",
            json!({ "config": mcp_config }),
        ))
        .await;
    let updated = result_of(&updated);
    assert_eq!(updated["provider"], "mcp");
    assert_eq!(updated["mcp"]["server"], "mem");

    let fetched = result_of(
        &server
            .handle(request("memory.get_memory_config", json!({})))
            .await,
    );
    assert_eq!(fetched, updated);
}

#[tokio::test]
async fn update_memory_config_rejects_incomplete_mcp() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request(
            "memory.update_memory_config",
            json!({ "config": { "provider": "mcp" } }),
        ))
        .await;
    assert_eq!(error_code(&outcome), -32602);

    let current = result_of(
        &server
            .handle(request("memory.get_memory_config", json!({})))
            .await,
    );
    assert_eq!(current["provider"], "file");
}

#[tokio::test]
async fn memory_file_write_and_read_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let written = server
        .handle(request(
            "memory.write_memory_file",
            json!({ "scope": "global", "content": "- hello\n" }),
        ))
        .await;
    let written = result_of(&written);
    let path = written["path"].as_str().expect("path").to_string();

    let view = server
        .handle(request("memory.read_memory_file", json!({})))
        .await;
    let view = result_of(&view);
    assert_eq!(view["global_path"], path);
    assert_eq!(view["global_content"], "- hello\n");
}

#[tokio::test]
async fn write_memory_file_rejects_unknown_scope() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request(
            "memory.write_memory_file",
            json!({ "scope": "workspace", "content": "- x\n" }),
        ))
        .await;
    assert_eq!(error_code(&outcome), -32602);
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
async fn persona_list_project_bindings_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "persona.create_persona",
            json!({
                "params": {
                    "name": "binder",
                    "system_prompt": "You bind things."
                }
            }),
        ))
        .await;
    let persona_id = result_of(&created)["id"]
        .as_str()
        .expect("persona id")
        .to_string();

    let bound = server
        .handle(request(
            "persona.bind_persona_project",
            json!({
                "persona_id": persona_id,
                "project_path": "/repo/demo",
                "auto_select": true
            }),
        ))
        .await;
    assert!(result_of(&bound).is_null());

    let listed = server
        .handle(request(
            "persona.list_persona_projects",
            json!({ "persona_id": persona_id }),
        ))
        .await;
    let bindings = result_of(&listed)
        .as_array()
        .expect("bindings array")
        .clone();
    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0]["project_path"], "/repo/demo");
    assert_eq!(bindings[0]["auto_select"], true);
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

    let missing_scope = server
        .handle(request("memory.write_memory_file", json!({})))
        .await;
    assert_eq!(error_code(&missing_scope), -32602);

    let bad_params = server
        .handle(request("persona.create_persona", json!({ "params": 1 })))
        .await;
    assert_eq!(error_code(&bad_params), -32602);
}
