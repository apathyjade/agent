use std::path::PathBuf;
use std::time::Duration;

use agent_client::daemon::{ensure_daemon, kill_daemon, DaemonLaunch};

fn unique_endpoint() -> String {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pid = std::process::id();
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\agent-ensure-test-{pid}-{n}")
    }
    #[cfg(unix)]
    {
        std::env::temp_dir()
            .join(format!("agent-ensure-test-{pid}-{n}.sock"))
            .to_string_lossy()
            .into_owned()
    }
}

fn server_binary() -> PathBuf {
    let exe = std::env::current_exe().expect("current exe");
    let dir = exe
        .parent()
        .and_then(|deps| deps.parent())
        .expect("target dir");
    let name = if cfg!(windows) {
        "agent-server.exe"
    } else {
        "agent-server"
    };
    let path = dir.join(name);
    assert!(
        path.is_file(),
        "agent-server binary must be built before client tests: {}",
        path.display()
    );
    path
}

#[tokio::test]
async fn ensure_daemon_spawns_and_reuses_existing_daemon() {
    std::env::set_var("AGENT_SERVER_NO_BOOTSTRAP", "1");
    let dir = tempfile::tempdir().unwrap();
    let launch = DaemonLaunch::from_paths(
        dir.path().join("data"),
        dir.path().join("config"),
        dir.path().join("resource"),
    )
    .with_binary(server_binary())
    .with_endpoint(unique_endpoint());

    let first = ensure_daemon(&launch, "test-client")
        .await
        .expect("ensure_daemon should start a daemon");
    let pid = first
        .initialize("test-client", None)
        .await
        .expect("initialize")
        .pid;
    assert!(pid > 0, "started daemon must report its pid");

    let second = ensure_daemon(&launch, "test-client")
        .await
        .expect("ensure_daemon should reuse the running daemon");
    let second_pid = second
        .initialize("test-client", None)
        .await
        .expect("initialize")
        .pid;
    assert_eq!(
        second_pid, pid,
        "second ensure must connect to the same daemon"
    );

    drop(second);
    drop(first);
    kill_daemon(pid).expect("kill test daemon");
    tokio::time::sleep(Duration::from_millis(200)).await;
}
