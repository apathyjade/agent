//! 远程模式：连接常驻 daemon，必要时把它拉起来。
//!
//! 桌面端只负责「连上或拉起」，**从不终止** daemon：关闭窗口不影响正在运行
//! 的会话，重开时按事件序号补发。握手若发现旧 daemon 协议不兼容，只有在它
//! 空闲（没有进行中的回合）并且报告了 pid 时才替换它，否则明确报错让用户
//! 自己处理。
//!
//! 连接与握手跑在独立的 tokio 运行时上：客户端的读写任务挂在它上面，
//! 因此这个运行时必须与 [`RemoteState`] 同寿。Tauri 的异步运行时只负责
//! 事件泵与命令转发。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

use agent_api::state::Paths;
use agent_client::{Client, ClientError};
use agent_protocol::initialize::default_pipe_name;

/// 连接重试间隔与次数：首次拉起 daemon 到管道可用通常不足 1 秒。
const CONNECT_ATTEMPTS: u32 = 100;
const CONNECT_INTERVAL: Duration = Duration::from_millis(100);
/// 单次握手超时：daemon 卡死时不要让 UI 无限等待。
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// 远程模式托管的全部状态。
pub struct RemoteState {
    /// 与 daemon 的唯一连接；命令层共享同一个客户端。
    pub client: Arc<Client>,
    /// 连接读写任务所在的运行时，drop 即断开（daemon 不受影响）。
    _runtime: tokio::runtime::Runtime,
}

impl RemoteState {
    /// 同步建立连接，供 Tauri 的同步 `setup` 调用。
    ///
    /// 内部另起线程与运行时，避免在已有运行时上下文里 `block_on`。
    pub fn connect_blocking(paths: &Paths, client_version: &str) -> Result<Self, String> {
        // 命名管道目前只有 Windows 实现；桌面端不再内嵌 daemon，无法退回本地。
        if !cfg!(windows) {
            return Err(
                "remote mode requires Windows named pipes; the desktop client no longer \
                 embeds the daemon"
                    .to_string(),
            );
        }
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

/// 事件泵：把协议事件原样转成 Tauri 事件。
///
/// 广播频道积压（`Lagged`）意味着前端漏了帧，必须按最后已收序号重新握手
/// 触发补发，而不是只记日志。
pub fn spawn_event_pump(app: AppHandle, client: Arc<Client>) {
    tauri::async_runtime::spawn(async move {
        // 先订阅，再用握手返回的游标补发握手→订阅窗口内的事件，按 seq 去重。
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
                    match handshake(
                        &client,
                        env!("CARGO_PKG_VERSION"),
                        Some(cursor.last_seq()),
                    )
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

/// 事件序号游标：按 seq 单调接收并跳过补发的重复帧。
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

    /// 接受一帧并推进游标；序号不大于已收游标时返回 `false`（去重）。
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

/// 把客户端错误转成前端可读字符串。
///
/// 服务端返回的 JSON-RPC 错误只取 `message`：与 `AppError` 的字符串序列化
/// 形状一致，前端现有的错误展示逻辑不用改。
pub fn map_client_error(error: ClientError) -> String {
    match error {
        ClientError::Rpc(rpc) => rpc.message,
        other => other.to_string(),
    }
}

/// 连接已有 daemon；不存在时拉起一个再连。
async fn establish(paths: &Paths, client_version: &str) -> Result<Arc<Client>, String> {
    let name = default_pipe_name();
    let mut client = match Client::connect_pipe(&name) {
        Ok(client) => client,
        Err(_) => {
            log::info!("no daemon on {name}; starting one");
            spawn_daemon(paths)?;
            connect_with_retry(&name).await?
        }
    };

    // 允许最多替换三次：处理「进程刚被终止、管道名仍被占用」的竞态。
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

/// 握手并加超时。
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

/// 轮询连接，直到 daemon 的管道可用或超时。
async fn connect_with_retry(name: &str) -> Result<Client, String> {
    for _ in 0..CONNECT_ATTEMPTS {
        match Client::connect_pipe(name) {
            Ok(client) => return Ok(client),
            Err(_) => tokio::time::sleep(CONNECT_INTERVAL).await,
        }
    }
    Err(format!(
        "daemon did not become ready on {name} within {}s",
        CONNECT_ATTEMPTS as u64 * CONNECT_INTERVAL.as_millis() as u64 / 1000
    ))
}

/// 等旧 daemon 释放管道名。
async fn wait_pipe_closed(name: &str) {
    for _ in 0..CONNECT_ATTEMPTS {
        if Client::connect_pipe(name).is_err() {
            return;
        }
        tokio::time::sleep(CONNECT_INTERVAL).await;
    }
}

/// daemon 可执行文件位置：开发期与 `agent` 同目录，打包后由 `bundle.externalBin`
/// 放到同一目录。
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

/// 拉起常驻 daemon。
///
/// 刻意用 `std::process::Command` 且不注册任何退出钩子：daemon 不随 UI 退出。
/// 日志写到 `<data_dir>/agent-server.log`，避免子进程继承控制台。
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
        // 服务端的 `--data-dir` / `--config-dir` 是「根」，内部再拼 `agent`；
        // 桌面端 `Paths` 已经是拼好的目录，这里退一级还原成根。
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
        // CREATE_NO_WINDOW 不让 release 版弹出控制台；
        // CREATE_NEW_PROCESS_GROUP 让 daemon 不随桌面进程的控制台信号退出。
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

/// 去掉末尾的 `agent` 段，还原成服务端期望的「根」目录。
fn root_of(dir: &Path) -> PathBuf {
    if dir.file_name().and_then(|name| name.to_str()) == Some("agent") {
        if let Some(parent) = dir.parent() {
            return parent.to_path_buf();
        }
    }
    dir.to_path_buf()
}

/// 终止旧 daemon。只在协议不兼容且它空闲时调用。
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

#[cfg(not(windows))]
fn kill_daemon(_pid: u32) -> Result<(), String> {
    Err("stopping a daemon is only supported on windows".to_string())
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
