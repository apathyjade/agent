//! 项目域（project / project_env）的协议方法：happy path 与参数校验。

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
async fn project_create_then_list() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "project.create_project",
            json!({ "name": "demo", "path": dir.path().to_string_lossy() }),
        ))
        .await;
    let project = result_of(&created);
    assert_eq!(project["name"], "demo");
    assert!(project["id"].is_string());

    let listed = server
        .handle(request("project.list_projects", json!({})))
        .await;
    let projects = result_of(&listed)
        .as_array()
        .expect("projects array")
        .clone();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0]["name"], "demo");
}

#[tokio::test]
async fn project_env_list_starts_empty() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("project_env.list_bound_projects", json!({})))
        .await;
    let bound = result_of(&outcome);
    assert_eq!(bound.as_array().expect("bound array").len(), 0);
}

#[tokio::test]
async fn malformed_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let missing_project = server
        .handle(request("project.get_project_tree", json!({})))
        .await;
    assert_eq!(error_code(&missing_project), -32602);

    let bad_path = server
        .handle(request("project_env.scan_project", json!({ "path": 1 })))
        .await;
    assert_eq!(error_code(&bad_path), -32602);
}
