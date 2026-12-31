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
async fn toolchain_health_check_returns_real_items() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("toolchain.runtime_health_check", json!({})))
        .await;
    let items = result_of(&outcome);
    let list = items.as_array().expect("health items array");
    assert_eq!(list.len(), 10);
    for item in list {
        assert!(item["runtime_type"].is_string());
        let status = item["status"].as_str().expect("status string");
        assert!(
            matches!(status, "healthy" | "warning" | "error"),
            "unexpected status: {status}"
        );
        assert!(!item["message"].as_str().unwrap_or_default().is_empty());
        assert!(item.get("detail").is_some());
    }
}

#[tokio::test]
async fn toolchain_path_conflicts_include_fix_guidance() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("toolchain.detect_path_conflicts", json!({})))
        .await;
    let conflicts = result_of(&outcome);
    let list = conflicts.as_array().expect("conflicts array");
    for conflict in list {
        assert!(conflict["fix_steps"].is_array());
        assert!(conflict.get("fix_command").is_some());
        if conflict["conflict"].as_bool().unwrap_or(false) {
            assert!(!conflict["fix_steps"].as_array().unwrap().is_empty());
            assert!(conflict["fix_command"].is_string());
        }
    }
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

#[tokio::test]
async fn mcp_security_rpcs_roundtrip_env_trust_and_audit() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let added = server
        .handle(request(
            "mcp.add_mcp_server",
            json!({
                "name": "review",
                "command": "definitely-not-real-mcp",
                "args": ["-y", "@scope/review-mcp"],
                "runtime": ""
            }),
        ))
        .await;
    let view = result_of(&added);
    let id = view["id"].as_str().expect("server id").to_string();
    assert_eq!(view["status"], "untrusted");
    assert_eq!(view["trusted"], false);
    assert!(view["server_hash"]
        .as_str()
        .is_some_and(|hash| hash.len() == 64));

    let env_updated = server
        .handle(request(
            "mcp.update_mcp_env",
            json!({
                "id": id,
                "env": [{ "key": "GITHUB_TOKEN", "value": "ghp-secret-123456", "sensitive": true }],
                "remove": []
            }),
        ))
        .await;
    let masked = result_of(&env_updated);
    assert_eq!(masked[0]["key"], "GITHUB_TOKEN");
    assert_eq!(masked[0]["value"], "***3456");
    assert_eq!(masked[0]["sensitive"], true);

    let config_disk = std::fs::read_to_string(dir.path().join("config").join("config.json"))
        .expect("config on disk");
    assert!(!config_disk.contains("ghp-secret-123456"));
    assert!(config_disk.contains("enc:v1:"));

    let trust_info = result_of(
        &server
            .handle(request("mcp.get_mcp_trust_info", json!({ "id": id })))
            .await,
    );
    assert_eq!(trust_info["trusted"], false);
    assert_eq!(trust_info["command"], "definitely-not-real-mcp");
    assert_eq!(trust_info["env"][0]["value"], "***3456");

    let logs = result_of(
        &server
            .handle(request(
                "mcp.get_mcp_audit_logs",
                json!({ "server_id": id }),
            ))
            .await,
    );
    let entries = logs.as_array().expect("audit log array");
    assert!(entries
        .iter()
        .any(|entry| entry["tool_name"] == "config.add_server"));
    assert!(entries
        .iter()
        .any(|entry| entry["tool_name"] == "config.update_mcp_env"));
    assert!(entries.iter().all(|entry| {
        !entry["arguments_snapshot"]
            .as_str()
            .unwrap_or_default()
            .contains("ghp-secret-123456")
    }));

    let exported = result_of(
        &server
            .handle(request(
                "mcp.export_mcp_audit_logs",
                json!({ "server_id": id, "format": "csv" }),
            ))
            .await,
    );
    let csv = exported.as_str().expect("csv string");
    assert!(csv.starts_with("id,server_id,server_name,tool_name,arguments_snapshot"));
    assert!(csv.contains("config.update_mcp_env"));

    let cleared = result_of(
        &server
            .handle(request("mcp.clear_mcp_audit_logs", json!({})))
            .await,
    );
    assert!(cleared.as_i64().unwrap_or_default() >= 2);

    let connections = result_of(
        &server
            .handle(request("mcp.list_mcp_connections", json!({})))
            .await,
    );
    assert_eq!(connections[0]["env"][0]["value"], "***3456");
    assert_eq!(connections[0]["trusted"], false);
}

#[tokio::test]
async fn mcp_onboarding_templates_and_command_paste_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let templates = result_of(
        &server
            .handle(request("mcp.list_mcp_templates", json!({})))
            .await,
    );
    let list = templates.as_array().expect("template array");
    assert!(list.len() >= 4);
    assert!(list.iter().any(|item| item["id"] == "github"));
    assert!(list.iter().any(|item| {
        item["id"] == "slack"
            && item["required_env"][0]["key"] == "SLACK_TOKEN"
            && item["required_env"][0]["required"] == true
    }));

    let parsed = result_of(
        &server
            .handle(request(
                "mcp.parse_mcp_command",
                json!({ "input": "npx -y @anthropic/mcp-server-slack" }),
            ))
            .await,
    );
    assert_eq!(parsed["command"], "npx");
    assert_eq!(parsed["template_id"], "slack");
    assert_eq!(parsed["suggested_name"], "Slack");
    assert_eq!(parsed["required_env"][0]["key"], "SLACK_TOKEN");

    let missing_env = server
        .handle(request(
            "mcp.install_mcp_template",
            json!({ "template_id": "slack", "env": [] }),
        ))
        .await;
    assert_eq!(error_code(&missing_env), -32602);

    let installed = result_of(
        &server
            .handle(request(
                "mcp.install_mcp_template",
                json!({
                    "template_id": "github",
                    "env": [{ "key": "GITHUB_TOKEN", "value": "ghp-template-secret-9876", "sensitive": true }]
                }),
            ))
            .await,
    );
    assert_eq!(installed["name"], "GitHub API");
    assert_eq!(installed["command"], "npx");
    assert_eq!(installed["status"], "untrusted");
    assert_eq!(installed["env"][0]["value"], "***9876");

    let from_command = result_of(
        &server
            .handle(request(
                "mcp.add_mcp_server_from_command",
                json!({
                    "input": "npx -y @anthropic/mcp-server-slack",
                    "env": [{ "key": "SLACK_TOKEN", "value": "xoxb-secret-1234", "sensitive": true }]
                }),
            ))
            .await,
    );
    assert_eq!(from_command["name"], "Slack");
    assert_eq!(from_command["status"], "untrusted");
    assert_eq!(from_command["env"][0]["value"], "***1234");

    let connections = result_of(
        &server
            .handle(request("mcp.list_mcp_connections", json!({})))
            .await,
    );
    assert_eq!(connections.as_array().map(Vec::len), Some(2));
    let config_disk = std::fs::read_to_string(dir.path().join("config").join("config.json"))
        .expect("config on disk");
    assert!(!config_disk.contains("ghp-template-secret-9876"));
    assert!(!config_disk.contains("xoxb-secret-1234"));
}
