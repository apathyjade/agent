use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use agent_protocol::initialize::default_pipe_name;

use crate::client::{Client, ClientError};

pub const CONNECT_ATTEMPTS: u32 = 100;
pub const CONNECT_INTERVAL: Duration = Duration::from_millis(100);
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
pub const SERVER_BIN_ENV: &str = "AGENT_SERVER_BIN";

pub fn default_data_dir() -> PathBuf {
    let mut path = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("agent");
    path
}

pub fn default_config_dir() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("agent");
    path
}

#[derive(Debug, Clone)]
pub struct DaemonLaunch {
    pub binary: Option<PathBuf>,
    pub data_root: PathBuf,
    pub config_root: PathBuf,
    pub resource_dir: PathBuf,
    pub endpoint: Option<String>,
}

impl DaemonLaunch {
    pub fn from_paths(data_dir: PathBuf, config_dir: PathBuf, resource_dir: PathBuf) -> Self {
        Self {
            binary: None,
            data_root: root_of(&data_dir),
            config_root: root_of(&config_dir),
            resource_dir,
            endpoint: None,
        }
    }

    pub fn with_binary(mut self, binary: PathBuf) -> Self {
        self.binary = Some(binary);
        self
    }

    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn data_dir(&self) -> PathBuf {
        self.data_root.join("agent")
    }

    pub fn config_dir(&self) -> PathBuf {
        self.config_root.join("agent")
    }
}

pub struct EventCursor {
    last_seq: u64,
}

impl EventCursor {
    pub fn new(last_seq: u64) -> Self {
        Self { last_seq }
    }

    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    pub fn accept(&mut self, seq: u64) -> bool {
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

pub async fn ensure_daemon(
    launch: &DaemonLaunch,
    client_version: &str,
) -> Result<Arc<Client>, String> {
    let name = launch.endpoint.clone().unwrap_or_else(default_pipe_name);
    let mut client = match Client::connect_pipe(&name).await {
        Ok(client) => client,
        Err(_) => {
            log::info!("no daemon on {name}; starting one");
            spawn_daemon(launch, &name)?;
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
        spawn_daemon(launch, &name)?;
        client = connect_with_retry(&name).await?;
    }

    Err("daemon kept reporting an incompatible protocol version after restart".to_string())
}

pub async fn handshake(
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

fn binary_name() -> &'static str {
    if cfg!(windows) {
        "agent-server.exe"
    } else {
        "agent-server"
    }
}

pub fn resolve_server_binary(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
        return Err(format!(
            "agent-server binary not found at explicit path {}",
            path.display()
        ));
    }

    if let Some(value) = std::env::var_os(SERVER_BIN_ENV) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "{SERVER_BIN_ENV} points to missing agent-server binary {}",
            path.display()
        ));
    }

    let mut tried = Vec::new();
    let exe = std::env::current_exe()
        .map_err(|error| format!("cannot locate current executable: {error}"))?;
    if let Some(dir) = exe.parent() {
        let candidate = dir.join(binary_name());
        if candidate.is_file() {
            return Ok(candidate);
        }
        tried.push(candidate.display().to_string());
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(binary_name());
            if candidate.is_file() {
                return Ok(candidate);
            }
            tried.push(candidate.display().to_string());
        }
    }

    Err(format!(
        "agent-server binary not found; tried: {}; build the workspace or set {SERVER_BIN_ENV}",
        tried.join(", ")
    ))
}

fn spawn_daemon(launch: &DaemonLaunch, endpoint: &str) -> Result<(), String> {
    let exe = resolve_server_binary(launch.binary.as_deref())?;
    let data_dir = launch.data_dir();
    std::fs::create_dir_all(&data_dir)
        .map_err(|error| format!("create data dir failed: {error}"))?;
    let log_path = data_dir.join("agent-server.log");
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
        .arg(endpoint)
        .arg("--data-dir")
        .arg(&launch.data_root)
        .arg("--config-dir")
        .arg(&launch.config_root)
        .arg("--resource-dir")
        .arg(&launch.resource_dir)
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

pub fn root_of(dir: &Path) -> PathBuf {
    if dir.file_name().and_then(|name| name.to_str()) == Some("agent") {
        if let Some(parent) = dir.parent() {
            return parent.to_path_buf();
        }
    }
    dir.to_path_buf()
}

#[cfg(windows)]
pub fn kill_daemon(pid: u32) -> Result<(), String> {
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
pub fn kill_daemon(pid: u32) -> Result<(), String> {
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
    fn event_cursor_drops_replayed_duplicates_and_keeps_order() {
        let mut cursor = EventCursor::new(3);
        assert!(!cursor.accept(2));
        assert!(!cursor.accept(3));
        assert!(cursor.accept(4));
        assert!(!cursor.accept(4));
        assert!(cursor.accept(5));
        assert_eq!(cursor.last_seq(), 5);
    }

    #[test]
    fn explicit_binary_must_exist() {
        let missing = PathBuf::from("definitely-missing-agent-server");
        let error = resolve_server_binary(Some(&missing)).expect_err("missing binary must fail");
        assert!(error.contains("definitely-missing-agent-server"));
    }

    #[test]
    fn rpc_error_keeps_message() {
        let error = ClientError::Rpc(agent_protocol::jsonrpc::RpcError::new(1001, "busy"));
        assert_eq!(map_client_error(error), "busy");
    }
}
