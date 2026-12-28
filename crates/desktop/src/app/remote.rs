use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

use agent_api::state::Paths;
use agent_client::{Client, ClientError};
use agent_protocol::initialize::default_pipe_name;

const CONNECT_ATTEMPTS: u32 = 100;
const CONNECT_INTERVAL: Duration = Duration::from_millis(100);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

pub struct RemoteState {
    pub client: Arc<Client>,
    _runtime: tokio::runtime::Runtime,
}

impl RemoteState {
    pub fn connect_blocking(paths: &Paths, client_version: &str) -> Result<Self, String> {
        let paths = paths.clone();
        let client_version = client_version.to_string();
        let (runtime, client) = std::thread::spawn(move || -> Result<_, String> {
            let runtime = tokio::runtime::Runtime::new()
                .map_err(|error| format!("failed to create daemon runtime: {error}"))?;
            let client = runtime.block_on(establish(&paths, &client_version))?;
            Ok((runtime, client))
        })
        .join()
        .map_err(|_| "daemon connection thread panicked".to_string())??;

        Ok(Self {
            client,
            _runtime: runtime,
        })
    }
}

pub fn spawn_event_pump(app: AppHandle, client: Arc<Client>) {
    tauri::async_runtime::spawn(async move {
        let mut events = client.subscribe();
        let mut cursor = EventCursor::new(client.last_seq());
        match handshake(&client, env!("CARGO_PKG_VERSION"), Some(cursor.last_seq())).await {
            Ok(result) => {
                if result.last_seq > cursor.last_seq() {
                    log::debug!(
                        "event replay requested after seq {} up to {}",
                        cursor.last_seq(),
                        result.last_seq
                    );
                }
            }
            Err(error) => log::error!("initial event replay failed: {error}"),
        }
        loop {
            match events.recv().await {
                Ok(frame) => {
                    if !cursor.accept(frame.seq) {
                        continue;
                    }
                    if let Err(error) = app.emit(&frame.topic, &frame.payload) {
                        log::warn!("emit `{}` failed: {error}", frame.topic);
                    }
                }
                Err(RecvError::Lagged(skipped)) => {
                    log::warn!(
                        "event pump lagged {skipped} frames; replaying after seq {}",
                        cursor.last_seq()
                    );
                    match handshake(&client, env!("CARGO_PKG_VERSION"), Some(cursor.last_seq()))
                        .await
                    {
                        Ok(result) => {
                            if result.last_seq > cursor.last_seq() {
                                log::debug!(
                                    "event replay requested after seq {} up to {}",
                                    cursor.last_seq(),
                                    result.last_seq
                                );
                            }
                        }
                        Err(error) => log::error!("event replay failed: {error}"),
                    }
                }
                Err(RecvError::Closed) => {
                    log::warn!("daemon event stream closed");
                    break;
                }
            }
        }
    });
}

struct EventCursor {
    last_seq: u64,
}

impl EventCursor {
    fn new(last_seq: u64) -> Self {
        Self { last_seq }
    }

    fn last_seq(&self) -> u64 {
        self.last_seq
    }

    fn accept(&mut self, seq: u64) -> bool {
        if seq <= self.last_seq {
            return false;
        }
        if self.last_seq > 0 && seq > self.last_seq + 1 {
            log::warn!("event gap: expected seq {} got {seq}", self.last_seq + 1);
        }
        self.last_seq = seq;
        true
    }
}

pub fn map_client_error(error: ClientError) -> String {
    match error {
        ClientError::Rpc(rpc) => rpc.message,
        other => other.to_string(),
    }
}

async fn establish(paths: &Paths, client_version: &str) -> Result<Arc<Client>, String> {
    let name = default_pipe_name();
    let mut client = match Client::connect_pipe(&name).await {
        Ok(client) => client,
        Err(_) => {
            log::info!("no daemon on {name}; starting one");
            spawn_daemon(paths)?;
            connect_with_retry(&name).await?
        }
    };

    for _ in 0..3 {
        let result = handshake(&client, client_version, None).await?;
        if result.is_compatible() {
            log::info!(
                "connected to agent-server {} (pid {})",
                result.server_version,
                result.pid
            );
            return Ok(Arc::new(client));
        }

        if result.busy {
            return Err(format!(
                "daemon protocol v{} is incompatible with client v{} and sessions are running; \
                 close the old window before retrying",
                result.protocol_version,
                agent_protocol::PROTOCOL_VERSION
            ));
        }
        if result.pid == 0 {
            return Err(
                "daemon protocol is incompatible and it does not report its pid; restart it manually"
                    .to_string(),
            );
        }

        log::warn!(
            "daemon protocol v{} != client v{}, restarting pid {}",
            result.protocol_version,
            agent_protocol::PROTOCOL_VERSION,
            result.pid
        );
        kill_daemon(result.pid)?;
        drop(client);
        wait_pipe_closed(&name).await;
        spawn_daemon(paths)?;
        client = connect_with_retry(&name).await?;
    }

    Err("daemon kept reporting an incompatible protocol version after restart".to_string())
}

async fn handshake(
    client: &Client,
    client_version: &str,
    since_seq: Option<u64>,
) -> Result<agent_protocol::initialize::InitializeResult, String> {
    match tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        client.initialize(client_version, since_seq),
    )
    .await
    {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(error)) => Err(format!("daemon handshake failed: {error}")),
        Err(_) => Err("daemon handshake timed out".to_string()),
    }
}

async fn connect_with_retry(name: &str) -> Result<Client, String> {
    for _ in 0..CONNECT_ATTEMPTS {
        match Client::connect_pipe(name).await {
            Ok(client) => return Ok(client),
            Err(_) => tokio::time::sleep(CONNECT_INTERVAL).await,
        }
    }
    Err(format!(
        "daemon did not become ready on {name} within {}s",
        CONNECT_ATTEMPTS as u64 * CONNECT_INTERVAL.as_millis() as u64 / 1000
    ))
}

async fn wait_pipe_closed(name: &str) {
    for _ in 0..CONNECT_ATTEMPTS {
        if Client::connect_pipe(name).await.is_err() {
            return;
        }
        tokio::time::sleep(CONNECT_INTERVAL).await;
    }
}

fn server_binary() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("cannot locate current executable: {error}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| "current executable has no parent directory".to_string())?;
    let name = if cfg!(windows) {
        "agent-server.exe"
    } else {
        "agent-server"
    };
    let path = dir.join(name);
    if !path.is_file() {
        return Err(format!(
            "agent-server binary not found at {}; rebuild the workspace or check bundle.externalBin",
            path.display()
        ));
    }
    Ok(path)
}

fn spawn_daemon(paths: &Paths) -> Result<(), String> {
    let exe = server_binary()?;
    std::fs::create_dir_all(&paths.data_dir)
        .map_err(|error| format!("create data dir failed: {error}"))?;
    let log_path = paths.data_dir.join("agent-server.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|error| format!("open {} failed: {error}", log_path.display()))?;
    let log_err = log
        .try_clone()
        .map_err(|error| format!("clone log handle failed: {error}"))?;

    let mut cmd = Command::new(&exe);
    cmd.arg("--pipe")
        .arg(default_pipe_name())
        .arg("--data-dir")
        .arg(root_of(&paths.data_dir))
        .arg("--config-dir")
        .arg(root_of(&paths.config_dir))
        .arg("--resource-dir")
        .arg(&paths.resource_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }

    cmd.spawn()
        .map(|child| {
            log::info!("started agent-server pid {}", child.id());
        })
        .map_err(|error| format!("failed to start {}: {error}", exe.display()))
}

fn root_of(dir: &Path) -> PathBuf {
    if dir.file_name().and_then(|name| name.to_str()) == Some("agent") {
        if let Some(parent) = dir.parent() {
            return parent.to_path_buf();
        }
    }
    dir.to_path_buf()
}

#[cfg(windows)]
fn kill_daemon(pid: u32) -> Result<(), String> {
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("cannot run taskkill: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("taskkill failed for pid {pid}"))
    }
}

#[cfg(unix)]
fn kill_daemon(pid: u32) -> Result<(), String> {
    let pid = i32::try_from(pid).map_err(|_| format!("invalid daemon pid {pid}"))?;
    let rc = unsafe { libc::kill(pid, libc::SIGTERM) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "failed to terminate pid {pid}: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_of_strips_agent_segment() {
        assert_eq!(
            root_of(Path::new("C:/Users/x/AppData/Roaming/agent")),
            PathBuf::from("C:/Users/x/AppData/Roaming")
        );
        assert_eq!(
            root_of(Path::new("C:/tmp/data")),
            PathBuf::from("C:/tmp/data")
        );
    }

    #[test]
    fn rpc_error_keeps_message() {
        let error = ClientError::Rpc(agent_protocol::jsonrpc::RpcError::new(1001, "busy"));
        assert_eq!(map_client_error(error), "busy");
    }

    #[test]
    fn event_cursor_drops_replayed_duplicates_and_keeps_order() {
        let mut cursor = EventCursor::new(3);
        assert!(!cursor.accept(2));
        assert!(!cursor.accept(3));
        assert!(cursor.accept(4));
        assert!(!cursor.accept(4));
        assert!(cursor.accept(5));
        assert_eq!(cursor.last_seq(), 5);
    }
}
