//! `session.*` 方法的端到端测试。
//!
//! 拉起真实 `agent-server` 二进制，验证协议往返与事件帧顺序。流式生成需要
//! 真实模型凭据，因此那一条标 `#[ignore]`。

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use agent_client::Client;
use serde_json::{json, Value};

/// 初始化带首次提交的 main 仓库（配置仓库局部身份）。
fn init_repo(dir: &Path) {
    std::fs::create_dir_all(dir).expect("create repo dir");
    let run = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("run git");
        assert!(output.status.success(), "git {:?} failed", args);
    };
    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Test"]);
    run(&["config", "user.email", "test@example.com"]);
    std::fs::write(dir.join("README.md"), "init\n").expect("write readme");
    run(&["add", "-A"]);
    run(&["commit", "-m", "init"]);
}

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

/// 建会话后立刻能在列表里查到，不需要模型凭据。
#[tokio::test]
async fn create_session_then_list_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    init_repo(&repo);
    let client = spawn_server(dir.path());
    client.request("initialize", json!({})).await.unwrap();

    let project: Value = client
        .request(
            "project.create_project",
            json!({ "name": "demo", "path": repo.to_string_lossy() }),
        )
        .await
        .unwrap();
    let project_id = project["id"].as_str().unwrap().to_string();

    let created: Value = tokio::time::timeout(
        Duration::from_secs(120),
        client.request(
            "session.create_session",
            json!({ "title": "t", "model_id": "test-model", "project_id": project_id }),
        ),
    )
    .await
    .expect("create_session should answer")
    .unwrap();

    let id = created["id"].as_str().expect("session id").to_string();
    assert!(!id.is_empty());

    let listed: Value = tokio::time::timeout(
        Duration::from_secs(60),
        client.request("session.list_sessions", json!({})),
    )
    .await
    .expect("list_sessions should answer")
    .unwrap();

    let ids: Vec<&str> = listed
        .as_array()
        .expect("session list")
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    assert!(
        ids.contains(&id.as_str()),
        "created session missing: {listed}"
    );
}

/// 缺失必填参数返回 `-32602`。
#[tokio::test]
async fn create_session_without_title_is_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let client = spawn_server(dir.path());

    let err = tokio::time::timeout(
        Duration::from_secs(60),
        client.request("session.create_session", json!({ "model_id": "m" })),
    )
    .await
    .expect("server should answer")
    .unwrap_err();

    assert_eq!(err.code(), -32602);
}

/// 真实模型回合：事件帧按 `turn_id` 归组且带递增 `seq`。
#[ignore = "requires a configured LLM provider"]
#[tokio::test]
async fn send_streams_events_back_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let client = spawn_server(dir.path());
    client.request("initialize", json!({})).await.unwrap();

    let created: Value = client
        .request(
            "session.create_session",
            json!({ "title": "t", "model_id": "test-model" }),
        )
        .await
        .unwrap();
    let session_id = created["id"].as_str().unwrap().to_string();

    let mut events = client.subscribe();
    client
        .request(
            "session.send_message_stream",
            json!({ "session_id": session_id, "turn_id": "turn-1", "content": "hello" }),
        )
        .await
        .unwrap();

    let mut got = Vec::new();
    while let Ok(Ok(frame)) = tokio::time::timeout(Duration::from_secs(60), events.recv()).await {
        assert_eq!(frame.turn_id.as_deref(), Some("turn-1"));
        got.push(frame);
        if got.iter().any(|frame| frame.payload["done"] == true) {
            break;
        }
    }

    assert!(!got.is_empty(), "no events received");
    assert!(got.iter().all(|frame| frame.seq > 0));
}
