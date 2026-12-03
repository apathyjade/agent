//! 回合执行域（execution / lifecycle / workflow / orchestrate）的协议方法：
//! happy path 与参数校验。
//!
//! `orchestrate.orchestrate_message` 依赖外部模型，无法在单元测试里跑通，
//! 这里只覆盖不需要模型的只读/轻量路径。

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
async fn execution_status_and_lifecycle_config() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    // 无该会话时执行状态为 null。
    let status = server
        .handle(request(
            "execution.get_execution_status",
            json!({ "session_id": "missing-session" }),
        ))
        .await;
    assert!(result_of(&status).is_null());

    // 生命周期配置默认可读。
    let config = server
        .handle(request("lifecycle.get_lifecycle_config", json!({})))
        .await;
    let config = result_of(&config);
    assert!(config.is_object());
}

#[tokio::test]
async fn workflow_list_and_vars() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let workflows = server
        .handle(request("workflow.list_workflows", json!({})))
        .await;
    assert!(result_of(&workflows).is_array());

    let vars = server
        .handle(request("workflow.list_workflow_vars", json!({})))
        .await;
    assert!(result_of(&vars).is_object());
}

#[tokio::test]
async fn missing_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let status = server
        .handle(request("execution.get_execution_status", json!({})))
        .await;
    assert_eq!(error_code(&status), -32602);

    let summaries = server
        .handle(request("lifecycle.get_session_summaries", json!({})))
        .await;
    assert_eq!(error_code(&summaries), -32602);

    let run = server
        .handle(request("workflow.run_workflow", json!({})))
        .await;
    assert_eq!(error_code(&run), -32602);
}
