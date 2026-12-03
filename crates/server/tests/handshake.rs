use std::path::Path;
use std::time::Duration;

use agent_client::Client;
use serde_json::json;

/// 用隔离目录拉起真实 `agent-server` 二进制。
fn spawn_server(dir: &Path) -> Client {
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_agent-server"));
    cmd.arg("--stdio")
        .arg("--data-dir")
        .arg(dir)
        .arg("--config-dir")
        .arg(dir)
        .arg("--resource-dir")
        .arg(dir);
    Client::spawn_child(cmd).expect("agent-server should spawn")
}

#[tokio::test]
async fn initialize_reports_protocol_version() {
    let dir = tempfile::tempdir().unwrap();
    let client = spawn_server(dir.path());

    let v = tokio::time::timeout(
        Duration::from_secs(120),
        client.request("initialize", json!({ "client_version": "test" })),
    )
    .await
    .expect("initialize should answer")
    .unwrap();

    assert_eq!(v["protocol_version"], 1);
    assert!(!v["server_version"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn unknown_method_is_method_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let client = spawn_server(dir.path());

    let err = tokio::time::timeout(
        Duration::from_secs(120),
        client.request("does.not_exist", json!({})),
    )
    .await
    .expect("server should answer")
    .unwrap_err();

    assert_eq!(err.code(), -32601);
}

/// 客户端握手助手直接返回强类型结果，便于调用方判断兼容性。
#[tokio::test]
async fn initialize_helper_returns_compatible_result() {
    let dir = tempfile::tempdir().unwrap();
    let client = spawn_server(dir.path());

    let result = tokio::time::timeout(
        Duration::from_secs(120),
        client.initialize("test", Some(0)),
    )
    .await
    .expect("initialize should answer")
    .unwrap();

    assert!(result.is_compatible());
    assert_eq!(result.protocol_version, agent_protocol::PROTOCOL_VERSION);
    assert!(!result.server_version.is_empty());
    assert!(!result.busy);
    assert_eq!(result.last_seq, 0);
}
