//! toolchain / mcp 域的协议方法：happy path 与参数校验。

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
async fn toolchain_cached_runtimes_returns_array() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("toolchain.get_cached_runtimes", json!({})))
        .await;
    let runtimes = result_of(&outcome);
    assert!(runtimes.is_array(), "缓存结果必须是数组");
}

#[tokio::test]
async fn mcp_list_connections_returns_array() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("mcp.list_mcp_connections", json!({})))
        .await;
    let connections = result_of(&outcome);
    assert!(connections.is_array(), "连接列表必须是数组");
}

#[tokio::test]
async fn malformed_toolchain_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let missing = server
        .handle(request(
            "toolchain.resolve_version",
            json!({ "runtime_type": "node" }),
        ))
        .await;
    assert_eq!(error_code(&missing), -32602);
}

#[tokio::test]
async fn malformed_mcp_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let missing = server
        .handle(request(
            "mcp.update_mcp_tool_config",
            json!({ "connection_id": "x", "tool_name": "t", "enabled": true }),
        ))
        .await;
    assert_eq!(error_code(&missing), -32602);
}
