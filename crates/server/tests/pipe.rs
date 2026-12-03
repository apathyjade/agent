#![cfg(windows)]

//! 命名管道传输：往返、单例选举、多客户端共享。

use std::path::Path;
use std::time::Duration;

use agent_client::Client;
use serde_json::json;
use tokio::process::{Child, Command};

/// 每个测试用独立管道名，避免并行测试互相踩。
fn unique_pipe_name() -> String {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!(r"\\.\pipe\agent-test-{}-{n}", std::process::id())
}

fn spawn_daemon(name: &str, dir: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_agent-server"))
        .arg("--pipe")
        .arg(name)
        .arg("--data-dir")
        .arg(dir)
        .arg("--config-dir")
        .arg(dir)
        .arg("--resource-dir")
        .arg(dir)
        .kill_on_drop(true)
        .spawn()
        .expect("agent-server should spawn")
}

/// daemon 创建管道有延迟，连接需要重试。
async fn connect_with_retry(name: &str) -> Client {
    for _ in 0..100 {
        match Client::connect_pipe(name) {
            Ok(client) => return client,
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    panic!("daemon never started listening on {name}");
}

#[tokio::test]
async fn pipe_roundtrip_and_single_instance() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_pipe_name();
    let mut first = spawn_daemon(&name, dir.path());

    let client = connect_with_retry(&name).await;
    let handshake = client
        .request("initialize", json!({ "client_version": "test" }))
        .await
        .expect("initialize should answer");
    assert_eq!(handshake["protocol_version"], 1);
    assert!(
        handshake["pid"].as_u64().unwrap_or(0) > 0,
        "handshake must report the daemon pid"
    );

    // 第二个进程抢同一个名字：必须在开库之前失败并退出 3。
    let mut second = spawn_daemon(&name, dir.path());
    let status = tokio::time::timeout(Duration::from_secs(30), second.wait())
        .await
        .expect("second instance must exit")
        .expect("second instance status");
    assert_eq!(status.code(), Some(3), "second instance must report busy");

    // 第一个实例仍在服务。
    let listed = client
        .request("session.list_sessions", json!({}))
        .await
        .expect("daemon still alive");
    assert!(listed.is_array());

    let _ = first.kill().await;
}

#[tokio::test]
async fn two_clients_share_one_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_pipe_name();
    let mut daemon = spawn_daemon(&name, dir.path());

    let a = connect_with_retry(&name).await;
    let b = connect_with_retry(&name).await;

    for client in [&a, &b] {
        let handshake = client
            .request("initialize", json!({ "client_version": "test" }))
            .await
            .expect("initialize should answer");
        assert_eq!(handshake["protocol_version"], 1);
        let listed = client
            .request("session.list_sessions", json!({}))
            .await
            .expect("list_sessions should answer");
        assert!(listed.is_array());
    }

    let _ = daemon.kill().await;
}

/// 客户端断开后 daemon 不应崩溃：断开全部连接后再连一次仍可用。
#[tokio::test]
async fn daemon_survives_client_disconnect() {
    let dir = tempfile::tempdir().unwrap();
    let name = unique_pipe_name();
    let mut daemon = spawn_daemon(&name, dir.path());

    {
        let client = connect_with_retry(&name).await;
        client
            .request("initialize", json!({}))
            .await
            .expect("initialize should answer");
    }

    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(daemon.try_wait().unwrap().is_none(), "daemon must stay up");

    let client = connect_with_retry(&name).await;
    let handshake = client
        .request("initialize", json!({}))
        .await
        .expect("daemon should accept a new connection");
    assert_eq!(handshake["protocol_version"], 1);

    let _ = daemon.kill().await;
}
