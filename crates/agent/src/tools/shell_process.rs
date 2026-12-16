//! shell 后台进程表：非阻塞启动、日志增量读取、进程树终止与会话归属。
//!
//! 进程输出写进 `<log_dir>/<id>.log`，单文件 10 MB 上限；表内保存状态，
//! 监视任务在子进程退出后只更新仍处于 `Running` 的条目。

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rig::tool::ToolExecutionError;
use serde::{Deserialize, Serialize};

use crate::tools::shell::{build_command, shell_kind};

/// 单次读取的最大字节数。
const READ_CHUNK: usize = 256 * 1024;
/// 单个日志文件上限（10 MB）。
const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;
/// 达到上限后追加的提示行。
const LOG_CAP_NOTICE: &str = "[输出已达上限，已停止记录]";
/// 可写正文的软上限：为提示行（含换行）预留字节。
const LOG_BODY_LIMIT: usize = MAX_LOG_BYTES as usize - LOG_CAP_NOTICE.len() - 1;
/// 日志目录内文件数量上限。
const MAX_LOG_FILES: usize = 200;

/// 后台进程状态；序列化带标签，如 `{"state":"exited","value":0}`。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", content = "value", rename_all = "snake_case")]
pub enum ProcessStatus {
    /// 正在运行。
    Running,
    /// 正常退出，携带退出码。
    Exited(i32),
    /// 被主动终止。
    Killed,
    /// 启动或等待失败。
    Failed(String),
}

/// 后台进程元信息。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessInfo {
    /// 进程 id（`bg-` 前缀）。
    pub id: String,
    /// 系统 pid；无法获取时为 `None`。
    pub pid: Option<u32>,
    /// 启动命令。
    pub command: String,
    /// 工作目录。
    pub cwd: Option<String>,
    /// 所属会话 id。
    pub session_id: Option<String>,
    /// 启动时间（Unix 毫秒）。
    pub started_at_ms: u64,
    /// 当前状态。
    pub status: ProcessStatus,
    /// 日志文件路径。
    pub log_path: String,
}

/// 增量读取结果。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadResult {
    /// 本次读到的输出。
    pub output: String,
    /// 下次读取应使用的偏移。
    pub next_offset: u64,
    /// 读取时的进程状态。
    pub status: ProcessStatus,
}

/// 进程状态变更事件。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessEvent {
    /// 进程 id。
    pub id: String,
    /// 新状态。
    pub status: ProcessStatus,
}

/// 状态变化通知回调。
pub type ProcessNotify = Arc<dyn Fn(ProcessEvent) + Send + Sync>;

/// 后台进程表。
pub struct ShellProcesses {
    table: Arc<Mutex<HashMap<String, ProcessInfo>>>,
    log_dir: PathBuf,
    notify: ProcessNotify,
}

impl std::fmt::Debug for ShellProcesses {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellProcesses")
            .field("log_dir", &self.log_dir)
            .finish()
    }
}

impl ShellProcesses {
    /// 创建进程表，日志写入 `log_dir`。
    pub fn new(log_dir: PathBuf) -> Self {
        Self {
            table: Arc::new(Mutex::new(HashMap::new())),
            log_dir,
            notify: Arc::new(|_| {}),
        }
    }

    /// 设置状态变化通知回调。
    pub fn with_notify(mut self, notify: ProcessNotify) -> Self {
        self.notify = notify;
        self
    }

    fn lock_table(&self) -> std::sync::MutexGuard<'_, HashMap<String, ProcessInfo>> {
        self.table.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn emit(&self, event: ProcessEvent) {
        (self.notify)(event);
    }

    /// 启动后台进程并立即返回，不等待其退出。
    pub async fn start(
        &self,
        command: &str,
        cwd: Option<PathBuf>,
        session_id: Option<String>,
    ) -> Result<ProcessInfo, ToolExecutionError> {
        std::fs::create_dir_all(&self.log_dir)
            .map_err(|e| ToolExecutionError::other(format!("创建日志目录失败：{e}")))?;
        self.gc_logs();

        let id = {
            let table = self.lock_table();
            next_id(&table)
        };
        let log_path = self.log_dir.join(format!("{id}.log"));
        let log = LogFile::create(&log_path)
            .map_err(|e| ToolExecutionError::other(format!("创建日志文件失败：{e}")))?;
        let log = Arc::new(Mutex::new(log));

        let mut cmd = build_command(shell_kind(), command);
        if let Some(dir) = &cwd {
            cmd.current_dir(dir);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(false);
        #[cfg(unix)]
        {
            // 独立进程组，便于按组终止整棵进程树。
            cmd.process_group(0);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| ToolExecutionError::other(format!("启动 shell 失败：{e}")))?;
        let pid = child.id();

        if let Some(stdout) = child.stdout.take() {
            tokio::spawn(forward_pipe(stdout, log.clone()));
        }
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(forward_pipe(stderr, log.clone()));
        }

        let started_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let info = ProcessInfo {
            id: id.clone(),
            pid,
            command: command.to_string(),
            cwd: cwd.map(|p| p.to_string_lossy().into_owned()),
            session_id,
            started_at_ms,
            status: ProcessStatus::Running,
            log_path: log_path.to_string_lossy().into_owned(),
        };
        self.lock_table().insert(id.clone(), info.clone());
        self.emit(ProcessEvent {
            id: id.clone(),
            status: ProcessStatus::Running,
        });

        let table = self.table.clone();
        let notify = self.notify.clone();
        tokio::spawn(async move {
            let status = match child.wait().await {
                Ok(exit) => ProcessStatus::Exited(exit.code().unwrap_or(-1)),
                Err(err) => ProcessStatus::Failed(err.to_string()),
            };
            let changed = {
                let mut map = table.lock().unwrap_or_else(|e| e.into_inner());
                match map.get_mut(&id) {
                    Some(info) if matches!(info.status, ProcessStatus::Running) => {
                        info.status = status.clone();
                        true
                    }
                    _ => false,
                }
            };
            if changed {
                notify(ProcessEvent { id, status });
            }
        });

        Ok(info)
    }

    /// 按字节偏移增量读取日志；越界 offset 返回空输出且不报错。
    pub fn read(&self, id: &str, offset: u64) -> Result<ReadResult, ToolExecutionError> {
        let (status, log_path) = {
            let table = self.lock_table();
            match table.get(id) {
                Some(info) => (info.status.clone(), PathBuf::from(&info.log_path)),
                None => {
                    return Err(ToolExecutionError::other(format!(
                        "未找到后台进程：{id}"
                    )))
                }
            }
        };
        let mut file = std::fs::File::open(&log_path)
            .map_err(|e| ToolExecutionError::other(format!("打开日志文件失败：{e}")))?;
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let start = offset.min(len);
        file.seek(SeekFrom::Start(start))
            .map_err(|e| ToolExecutionError::other(format!("定位日志失败：{e}")))?;
        let mut buf = vec![0u8; READ_CHUNK];
        let n = file
            .read(&mut buf)
            .map_err(|e| ToolExecutionError::other(format!("读取日志失败：{e}")))?;
        let (output, consumed) = decode_utf8_chunk(&buf[..n]);
        Ok(ReadResult {
            output,
            next_offset: start + consumed as u64,
            status,
        })
    }

    /// 列出全部进程，按启动时间倒序。
    pub fn list(&self) -> Vec<ProcessInfo> {
        let mut list: Vec<ProcessInfo> = self.lock_table().values().cloned().collect();
        list.sort_by_key(|info| std::cmp::Reverse(info.started_at_ms));
        list
    }

    /// 终止指定进程树；未知或已终态返回 `false` 且不改写状态。
    pub async fn kill(&self, id: &str) -> bool {
        let pid = {
            let mut table = self.lock_table();
            match table.get_mut(id) {
                Some(info) if matches!(info.status, ProcessStatus::Running) => {
                    info.status = ProcessStatus::Killed;
                    info.pid
                }
                _ => return false,
            }
        };
        self.emit(ProcessEvent {
            id: id.to_string(),
            status: ProcessStatus::Killed,
        });
        if let Some(pid) = pid {
            kill_pid_tree(pid).await;
        }
        true
    }

    /// 终止全部存活进程。
    pub async fn kill_all(&self) {
        let ids: Vec<String> = {
            let table = self.lock_table();
            table
                .values()
                .filter(|p| matches!(p.status, ProcessStatus::Running))
                .map(|p| p.id.clone())
                .collect()
        };
        for id in ids {
            self.kill(&id).await;
        }
    }

    /// 终止指定会话名下的存活进程。
    pub async fn kill_session(&self, session_id: &str) {
        let ids: Vec<String> = {
            let table = self.lock_table();
            table
                .values()
                .filter(|p| {
                    matches!(p.status, ProcessStatus::Running)
                        && p.session_id.as_deref() == Some(session_id)
                })
                .map(|p| p.id.clone())
                .collect()
        };
        for id in ids {
            self.kill(&id).await;
        }
    }

    /// 清理最旧日志，数量控制在 [`MAX_LOG_FILES`] 内，不删运行中进程的日志。
    pub(crate) fn gc_logs(&self) {
        let protected: HashSet<String> = {
            let table = self.lock_table();
            table
                .values()
                .filter(|p| matches!(p.status, ProcessStatus::Running))
                .map(|p| p.log_path.clone())
                .collect()
        };
        let entries = match std::fs::read_dir(&self.log_dir) {
            Ok(entries) => entries,
            Err(_) => return,
        };
        let mut logs: Vec<(SystemTime, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("log") {
                continue;
            }
            if protected.contains(&path.to_string_lossy().into_owned()) {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            logs.push((modified, path));
        }
        // 预留一个位置给即将新建的日志。
        if logs.len() < MAX_LOG_FILES {
            return;
        }
        logs.sort_by_key(|(time, _)| *time);
        let remove_count = logs.len() + 1 - MAX_LOG_FILES;
        for (_, path) in logs.into_iter().take(remove_count) {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Drop for ShellProcesses {
    fn drop(&mut self) {
        let pids: Vec<u32> = {
            let table = self.lock_table();
            table
                .values()
                .filter(|p| matches!(p.status, ProcessStatus::Running))
                .filter_map(|p| p.pid)
                .collect()
        };
        for pid in pids {
            kill_pid_tree_blocking(pid);
        }
    }
}

/// 生成未占用的进程 id。
fn next_id(table: &HashMap<String, ProcessInfo>) -> String {
    loop {
        let raw = uuid::Uuid::new_v4().simple().to_string();
        let id = format!("bg-{}", &raw[..8]);
        if !table.contains_key(&id) {
            return id;
        }
    }
}

/// 把管道内容追加到受限日志文件。
async fn forward_pipe<R>(mut reader: R, log: Arc<Mutex<LogFile>>)
where
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::AsyncReadExt;
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut guard = log.lock().unwrap_or_else(|e| e.into_inner());
                guard.append(&buf[..n]);
            }
        }
    }
}

/// 受限日志文件：到上限后停止追加并写一次提示行。
pub(crate) struct LogFile {
    file: std::fs::File,
    written: usize,
    capped: bool,
}

impl LogFile {
    /// 创建（或截断）日志文件。
    pub(crate) fn create(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let file = std::fs::File::create(path)?;
        Ok(Self {
            file,
            written: 0,
            capped: false,
        })
    }

    /// 追加一段字节；超过上限时截断到上限并追加提示行。
    pub(crate) fn append(&mut self, data: &[u8]) {
        if self.capped || data.is_empty() {
            return;
        }
        let room = LOG_BODY_LIMIT.saturating_sub(self.written);
        if data.len() <= room {
            self.write_bytes(data);
            self.written += data.len();
            return;
        }
        // 回退到 UTF-8 字符边界，避免截断半个字符。
        let mut take = room;
        while take > 0 && take < data.len() && (data[take] & 0b1100_0000) == 0b1000_0000 {
            take -= 1;
        }
        if take > 0 {
            self.write_bytes(&data[..take]);
            self.written += take;
        }
        self.write_bytes(b"\n");
        self.write_bytes(LOG_CAP_NOTICE.as_bytes());
        self.capped = true;
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        let _ = self.file.write_all(bytes);
    }
}

impl Drop for LogFile {
    fn drop(&mut self) {
        let _ = self.file.flush();
    }
}

/// 解码一段可能被截断的 UTF-8：尾部不完整字符留给下一次读取，非法字节跳过。
fn decode_utf8_chunk(bytes: &[u8]) -> (String, usize) {
    let mut out = String::new();
    let mut pos = 0;
    while pos < bytes.len() {
        match std::str::from_utf8(&bytes[pos..]) {
            Ok(text) => {
                out.push_str(text);
                pos = bytes.len();
                break;
            }
            Err(err) => {
                let valid = err.valid_up_to();
                if valid > 0 {
                    if let Ok(text) = std::str::from_utf8(&bytes[pos..pos + valid]) {
                        out.push_str(text);
                    }
                    pos += valid;
                }
                match err.error_len() {
                    Some(len) => pos += len,
                    None => break,
                }
            }
        }
    }
    (out, pos)
}

/// 终止整个进程树。
async fn kill_pid_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = tokio::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
    #[cfg(not(windows))]
    {
        // 负 pid 表示整个进程组。
        let _ = tokio::process::Command::new("kill")
            .args(["-KILL", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
}

/// 同步终止整个进程树（仅用于 `Drop` 兜底）。
fn kill_pid_tree_blocking(pid: u32) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-KILL", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    #[cfg(windows)]
    fn long_running_command() -> &'static str {
        "ping -n 30 127.0.0.1"
    }
    #[cfg(unix)]
    fn long_running_command() -> &'static str {
        "sleep 30"
    }

    #[cfg(windows)]
    fn short_command() -> &'static str {
        "Write-Output a; Write-Output b"
    }
    #[cfg(unix)]
    fn short_command() -> &'static str {
        "printf 'a\\nb\\n'"
    }

    #[cfg(windows)]
    fn big_utf8_command() -> &'static str {
        "Write-Output ('中文' * 100000)"
    }
    #[cfg(unix)]
    fn big_utf8_command() -> &'static str {
        "printf '中文%.0s' $(seq 1 100000)"
    }

    fn temp_log_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "agent-shell-process-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("创建临时日志目录");
        dir
    }

    #[tokio::test]
    async fn start_returns_immediately_with_running_status() {
        let procs = ShellProcesses::new(temp_log_dir());
        let info = procs
            .start(long_running_command(), None, Some("s-1".into()))
            .await
            .expect("start");
        assert!(info.id.starts_with("bg-"));
        assert!(matches!(info.status, ProcessStatus::Running));
        assert_eq!(info.session_id.as_deref(), Some("s-1"));
        assert!(procs.kill(&info.id).await);
        tokio::time::sleep(Duration::from_millis(200)).await;
        let list = procs.list();
        assert!(matches!(list[0].status, ProcessStatus::Killed));
    }

    /// 等待短命令退出（PowerShell 冷启动可能超过 500ms）。
    async fn wait_stopped(procs: &ShellProcesses, id: &str) {
        for _ in 0..100 {
            let done = procs
                .list()
                .iter()
                .any(|p| p.id == id && !matches!(p.status, ProcessStatus::Running));
            if done {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // 等转发任务把管道残余内容写入日志。
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    #[tokio::test]
    async fn read_is_monotonic_and_does_not_lose_output() {
        let procs = ShellProcesses::new(temp_log_dir());
        let info = procs
            .start(short_command(), None, None)
            .await
            .expect("start");
        wait_stopped(&procs, &info.id).await;
        let first = procs.read(&info.id, 0).expect("read");
        let second = procs.read(&info.id, first.next_offset).expect("read");
        assert!(first.output.contains('a'));
        assert_eq!(second.output, "");
        assert_eq!(second.next_offset, first.next_offset);
        assert!(matches!(second.status, ProcessStatus::Exited(_)));
    }

    #[tokio::test]
    async fn offset_past_end_is_not_an_error() {
        let procs = ShellProcesses::new(temp_log_dir());
        let info = procs
            .start(short_command(), None, None)
            .await
            .expect("start");
        wait_stopped(&procs, &info.id).await;
        let res = procs
            .read(&info.id, u64::MAX)
            .expect("超界 offset 不是错误");
        assert_eq!(res.output, "");
        assert_eq!(
            res.next_offset,
            std::fs::metadata(&info.log_path).expect("log").len()
        );
    }

    #[tokio::test]
    async fn kill_is_idempotent_for_finished_process() {
        let procs = ShellProcesses::new(temp_log_dir());
        let info = procs
            .start(short_command(), None, None)
            .await
            .expect("start");
        wait_stopped(&procs, &info.id).await;
        assert!(!procs.kill(&info.id).await);
        assert!(matches!(procs.list()[0].status, ProcessStatus::Exited(_)));
        assert!(!procs.kill("bg-不存在").await);
    }

    #[tokio::test]
    async fn read_never_splits_a_utf8_char() {
        let procs = ShellProcesses::new(temp_log_dir());
        let info = procs
            .start(big_utf8_command(), None, None)
            .await
            .expect("start");
        let mut joined = String::new();
        let mut offset = 0u64;
        for _ in 0..80 {
            let res = procs.read(&info.id, offset).expect("read");
            joined.push_str(&res.output);
            if res.output.is_empty() && !matches!(res.status, ProcessStatus::Running) {
                break;
            }
            offset = res.next_offset;
            if matches!(res.status, ProcessStatus::Running) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        assert!(joined.contains("中文"));
        assert!(!joined.contains('\u{FFFD}'));
    }

    #[tokio::test]
    async fn gc_keeps_running_process_logs() {
        let dir = temp_log_dir();
        let procs = ShellProcesses::new(dir.clone());
        let running = procs
            .start(long_running_command(), None, Some("s-gc".into()))
            .await
            .expect("start");
        for i in 0..200 {
            std::fs::write(dir.join(format!("bg-old-{i}.log")), "x").expect("写旧日志");
        }
        procs.gc_logs();
        assert!(std::path::Path::new(&running.log_path).exists());
        assert!(procs.kill(&running.id).await);
    }

    #[test]
    fn log_cap_stops_appending_and_reports() {
        let dir = temp_log_dir();
        let path = dir.join("cap.log");
        let mut log = LogFile::create(path.clone()).expect("创建日志");
        let chunk = vec![b'a'; 1024 * 1024];
        for _ in 0..12 {
            log.append(&chunk);
        }
        assert!(std::fs::metadata(&path).expect("log").len() <= 10 * 1024 * 1024);
        assert!(std::fs::read_to_string(&path)
            .expect("log")
            .ends_with("[输出已达上限，已停止记录]"));
    }

    #[tokio::test]
    async fn kill_session_only_touches_its_own() {
        let procs = ShellProcesses::new(temp_log_dir());
        let first = procs
            .start(long_running_command(), None, Some("s-1".into()))
            .await
            .expect("start");
        let second = procs
            .start(long_running_command(), None, Some("s-2".into()))
            .await
            .expect("start");
        procs.kill_session("s-1").await;
        let status_of = |id: &str| {
            procs
                .list()
                .into_iter()
                .find(|p| p.id == id)
                .expect("进程在表内")
                .status
        };
        assert!(matches!(status_of(&first.id), ProcessStatus::Killed));
        assert!(matches!(status_of(&second.id), ProcessStatus::Running));
        procs.kill_all().await;
    }
}
