//! 本地 IPC 传输（Windows 命名管道 / Unix 域套接字）：往返、单例选举、多客户端共享。

use std::path::Path;
use std::time::Duration;

use agent_client::Client;
use serde_json::json;
use tokio::process::{Child, Command};

/// 每个测试用独立端点，避免并行测试互相踩。
fn unique_pipe_name() -> String {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pid = std::process::id();
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\agent-test-{pid}-{n}")
    }
    #[cfg(unix)]
    {
        std::env::temp_dir()
            .join(format!("agent-test-{pid}-{n}.sock"))
            .to_string_lossy()
            .into_owned()
    }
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

/// daemon 创建端点有延迟，连接需要重试。
async fn connect_with_retry(name: &str) -> Client {
    for _ in 0..100 {
        match Client::connect_pipe(name).await {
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

/// 停机信号到达后监听循环退出并释放端点。
#[tokio::test]
async fn listener_shutdown_exits_and_releases_pipe() {
    use std::sync::Arc;

    use agent_api::state::{AppState, Paths};
    use agent_server::dispatch::Server;
    use agent_server::pipe;
    use agent_server::sink::{BroadcastWriter, LineWriter, ProtocolEventSink};

    let dir = tempfile::tempdir().unwrap();
    let name = unique_pipe_name();
    let listener = pipe::listen(name.clone()).expect("pipe should listen");

    let hub = BroadcastWriter::new();
    let out: Arc<dyn LineWriter> = hub.clone();
    let sink = Arc::new(ProtocolEventSink::new(out, 10));
    let paths = Paths {
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
        resource_dir: dir.path().join("resource"),
    };
    let state = Arc::new(AppState::new(sink.clone(), paths).expect("AppState should build"));
    let server = Arc::new(Server::new(state, sink));

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        listener
            .serve_with_shutdown(server, hub, async {
                let _ = rx.await;
            })
            .await
    });

    tx.send(()).expect("send shutdown signal");
    let result = tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("listener must stop on shutdown")
        .expect("listener task should not panic");
    assert!(result.is_ok(), "listener shutdown should succeed");

    // 端点已释放，可再次抢占。
    let relisten = pipe::listen(name).expect("pipe name should be released after shutdown");
    drop(relisten);
}

/// 重复监听同一端点必须报告「已占用」，且首个监听器释放后可重新监听。
#[tokio::test]
async fn duplicate_listener_reports_already_serving() {
    use agent_server::pipe;

    let name = unique_pipe_name();
    let first = pipe::listen(name.clone()).expect("first listener should bind");
    let error = match pipe::listen(name.clone()) {
        Ok(_) => panic!("second listener must fail"),
        Err(error) => error,
    };
    assert!(
        pipe::is_already_serving(&error),
        "second listener error must be classified as already serving: {error:?}"
    );
    drop(first);
    let relisten =
        pipe::listen(name).expect("endpoint should be released after first listener drop");
    drop(relisten);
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

/// Unix 崩溃残留的 socket 文件无人监听，应被识别为陈旧并回收。
#[cfg(unix)]
#[tokio::test]
async fn stale_unix_socket_is_reclaimed() {
    use agent_server::pipe;

    let name = unique_pipe_name();
    {
        // std 的 UnixListener 在 Drop 时不会 unlink，模拟进程崩溃留下的僵尸 socket。
        let _stale = std::os::unix::net::UnixListener::bind(&name).expect("bind stale socket");
    }
    assert!(Path::new(&name).exists(), "stale socket file should linger");

    let listener = pipe::listen(name.clone()).expect("stale socket should be reclaimed");
    drop(listener);
    assert!(
        !Path::new(&name).exists(),
        "listener drop should unlink the socket file"
    );
}

/// AddrInUse 是跨平台的「端点已被占用」错误，必须与 Windows 的 ACCESS_DENIED 等价。
#[test]
fn addr_in_use_counts_as_already_serving() {
    let error = std::io::Error::from(std::io::ErrorKind::AddrInUse);
    assert!(agent_server::pipe::is_already_serving(&error));
}
