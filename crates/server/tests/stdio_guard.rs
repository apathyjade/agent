use std::path::Path;
use std::time::Duration;

use agent_client::Client;
use tokio::process::{Child, Command};

fn unique_pipe_name() -> String {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pid = std::process::id();
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\agent-stdio-guard-{pid}-{n}")
    }
    #[cfg(unix)]
    {
        std::env::temp_dir()
            .join(format!("agent-stdio-guard-{pid}-{n}.sock"))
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
        .env("AGENT_SERVER_NO_BOOTSTRAP", "1")
        .kill_on_drop(true)
        .spawn()
        .expect("agent-server should spawn")
}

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
async fn stdio_refuses_to_start_when_daemon_is_serving() {
    let daemon_dir = tempfile::tempdir().unwrap();
    let stdio_dir = tempfile::tempdir().unwrap();
    let name = unique_pipe_name();
    let mut daemon = spawn_daemon(&name, daemon_dir.path());
    let _client = connect_with_retry(&name).await;

    let mut stdio = Command::new(env!("CARGO_BIN_EXE_agent-server"))
        .arg("--stdio")
        .arg("--data-dir")
        .arg(stdio_dir.path())
        .arg("--config-dir")
        .arg(stdio_dir.path())
        .arg("--resource-dir")
        .arg(stdio_dir.path())
        .env("AGENT_SERVER_NO_BOOTSTRAP", "1")
        .env("AGENT_SERVER_STDIO_GUARD_ENDPOINT", &name)
        .kill_on_drop(true)
        .spawn()
        .expect("stdio server should spawn");

    let status = tokio::time::timeout(Duration::from_secs(30), stdio.wait())
        .await
        .expect("stdio process must exit promptly")
        .expect("stdio status");
    assert_eq!(status.code(), Some(3), "stdio must report busy");

    let _ = daemon.kill().await;
}
