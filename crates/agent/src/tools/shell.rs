//! 跨平台 shell 工具。
//!
//! 之前 `shell` 依赖 `rig-tools` 的 `sh -c`，Windows 上必须有 Git Bash。这里改为
//! 按平台选择解释器：Windows 依次探测 `pwsh`、`powershell`、`cmd`，Unix 用 `sh`。
//! 解释器只探测一次并缓存。

use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

/// stdout + stderr 合计上限。
const MAX_OUTPUT_BYTES: usize = 10 * 1024 * 1024;

/// shell 默认超时秒数：未指定 `timeout_secs` 时也必须受约束，避免后台进程无限挂起。
pub const DEFAULT_SHELL_TIMEOUT_SECS: u64 = 300;

/// 把可选超时换算成实际使用的时长：`None` 用默认值，`Some(0)` 至少 1 秒。
fn effective_timeout(timeout_secs: Option<u64>) -> Duration {
    match timeout_secs {
        None => Duration::from_secs(DEFAULT_SHELL_TIMEOUT_SECS),
        Some(0) => Duration::from_secs(1),
        Some(secs) => Duration::from_secs(secs),
    }
}

/// shell 参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShellArgs {
    /// 要执行的命令。
    pub command: String,
    /// 工作目录；省略时用进程当前目录。
    pub cwd: Option<String>,
    /// 超时秒数；省略时使用默认超时（300 秒）。
    pub timeout_secs: Option<u64>,
    /// 是否后台运行；`true` 时立即返回进程句柄，不等待退出。
    #[serde(default)]
    pub background: Option<bool>,
}

/// 跨平台 shell 工具。
#[derive(Clone, Debug, Default)]
pub struct Shell {
    /// 工作区根目录：未指定 `cwd` 时用它，相对 `cwd` 也以它为基准；`None` 为进程 CWD。
    pub base: Option<std::path::PathBuf>,
    /// 后台进程表；`None` 时后台运行不可用。
    pub procs: Option<std::sync::Arc<crate::tools::shell_process::ShellProcesses>>,
    /// 所属会话 id，写入后台进程记录。
    pub session_id: Option<String>,
}

impl Tool for Shell {
    const NAME: &'static str = "shell";
    type Args = ShellArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "运行 shell 命令并返回退出码、stdout 与 stderr".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<ShellArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Shell")
            .with_read_only(false)
            .with_destructive(true)
            .with_open_world(true)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        if args.background == Some(true) {
            let procs = self
                .procs
                .as_ref()
                .ok_or_else(|| ToolExecutionError::other("后台运行未启用"))?;
            let dir = resolve_cwd(args.cwd.as_deref(), self.base.as_deref());
            let info = procs
                .start(&args.command, dir, self.session_id.clone())
                .await?;
            let pid = info
                .pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "未知".to_string());
            return Ok(format!(
                "后台进程 id={} pid={}；用 shell_output 查看输出，用 shell_kill 结束",
                info.id, pid
            ));
        }
        run_command(args, self.base.as_deref()).await
    }
}

/// 解释器类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellKind {
    Pwsh,
    PowerShell,
    Cmd,
    #[cfg_attr(windows, allow(dead_code))]
    Sh,
}

/// 探测一次并缓存解释器。
pub(crate) fn shell_kind() -> ShellKind {
    static KIND: OnceLock<ShellKind> = OnceLock::new();
    *KIND.get_or_init(detect_shell)
}

fn detect_shell() -> ShellKind {
    #[cfg(windows)]
    {
        for (exe, kind) in [
            ("pwsh", ShellKind::Pwsh),
            ("powershell", ShellKind::PowerShell),
        ] {
            let ok = std::process::Command::new(exe)
                .args(["-NoProfile", "-Command", "exit 0"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                return kind;
            }
        }
        ShellKind::Cmd
    }
    #[cfg(not(windows))]
    {
        ShellKind::Sh
    }
}

/// 探测 pwsh 主版本号（缓存）；运行失败时返回 `None`。
fn pwsh_major() -> Option<u32> {
    static MAJOR: OnceLock<Option<u32>> = OnceLock::new();
    *MAJOR.get_or_init(|| {
        std::process::Command::new("pwsh")
            .args(["-NoProfile", "-Command", "$PSVersionTable.PSVersion.Major"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .ok()
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .parse::<u32>()
                    .ok()
            })
    })
}

/// PowerShell <7 不支持 `&&`；用 `; if($?) { … }` 近似短路语义。
fn rewrite_for_legacy_pwsh(command: &str) -> String {
    let count = command.matches("&&").count();
    let mut out = command.replace("&&", "; if($?) {");
    for _ in 0..count {
        out.push_str(" }");
    }
    out
}

/// 构造命令；Windows 的 PowerShell 与 cmd 走不同的参数形态。
pub(crate) fn build_command(shell: ShellKind, command: &str) -> tokio::process::Command {
    match shell {
        ShellKind::Pwsh => {
            let script = {
                let mut command = command.to_string();
                if pwsh_major().map(|m| m < 7).unwrap_or(false) {
                    command = rewrite_for_legacy_pwsh(&command);
                }
                format!("[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; {command}")
            };
            let mut cmd = tokio::process::Command::new("pwsh");
            cmd.args(["-NoProfile", "-Command", &script]);
            cmd
        }
        ShellKind::PowerShell => {
            let script =
                format!("[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; {command}");
            let mut cmd = tokio::process::Command::new("powershell");
            cmd.args(["-NoProfile", "-Command", &script]);
            cmd
        }
        ShellKind::Cmd => {
            let mut cmd = tokio::process::Command::new("cmd");
            cmd.args(["/C", command]);
            cmd
        }
        ShellKind::Sh => {
            let mut cmd = tokio::process::Command::new("sh");
            cmd.args(["-c", command]);
            cmd
        }
    }
}

/// 提取命令串中出现的绝对路径（Windows 盘符形式与 Unix `/...` 起始形式）。
///
/// 实现已下沉到 `agent_core::util`，此处保留同名转出以兼容既有调用点。
pub use agent_core::util::extract_abs_paths;

/// 解析工作目录：相对 `cwd` 以 `base` 为基准，`PathBuf::join` 遇到绝对路径直接采用它。
fn resolve_cwd(cwd: Option<&str>, base: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    match (cwd, base) {
        (Some(dir), Some(base)) => Some(base.join(dir)),
        (Some(dir), None) => Some(std::path::PathBuf::from(dir)),
        (None, Some(base)) => Some(base.to_path_buf()),
        (None, None) => None,
    }
}

async fn run_command(
    args: ShellArgs,
    base: Option<&std::path::Path>,
) -> Result<String, ToolExecutionError> {
    let mut cmd = build_command(shell_kind(), &args.command);
    // `PathBuf::join` 遇到绝对路径会直接采用它，因此绝对 cwd 不受工作区约束。
    let dir = resolve_cwd(args.cwd.as_deref(), base);
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let child = cmd
        .spawn()
        .map_err(|e| ToolExecutionError::other(format!("启动 shell 失败：{e}")))?;
    let pid = child.id();

    let wait = child.wait_with_output();
    let timeout = effective_timeout(args.timeout_secs);
    let output = match tokio::time::timeout(timeout, wait).await {
        Ok(res) => res.map_err(|e| ToolExecutionError::other(format!("运行 shell 失败：{e}")))?,
        Err(_) => {
            kill_process_tree(pid).await;
            return Err(ToolExecutionError::timeout(format!(
                "命令执行超时（{} 秒）",
                timeout.as_secs()
            )));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let (stdout, stderr) = if stdout.len() + stderr.len() > MAX_OUTPUT_BYTES {
        (
            truncate_middle(&stdout, MAX_OUTPUT_BYTES / 2),
            truncate_middle(&stderr, MAX_OUTPUT_BYTES / 2),
        )
    } else {
        (stdout, stderr)
    };

    Ok(render_shell_output(output.status.code(), &stdout, &stderr))
}

/// 超时后杀掉整个进程树；Unix 上 `kill_on_drop` 已杀主进程，这里补一刀。
async fn kill_process_tree(pid: Option<u32>) {
    #[cfg(windows)]
    if let Some(pid) = pid {
        let _ = tokio::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
    #[cfg(not(windows))]
    let _ = pid;
}

/// 渲染统一输出：首行退出码，随后 stdout，非空 stderr 前加分隔。
pub fn render_shell_output(exit: Option<i32>, stdout: &str, stderr: &str) -> String {
    let mut out = String::new();
    match exit {
        Some(code) => out.push_str(&format!("退出码：{code}")),
        None => out.push_str("退出码：未知"),
    }
    let stdout = stdout.trim_end();
    if !stdout.is_empty() {
        out.push('\n');
        out.push_str(stdout);
    }
    let stderr = stderr.trim_end();
    if !stderr.is_empty() {
        out.push_str("\n--- 标准错误 ---\n");
        out.push_str(stderr);
    }
    out
}

/// 保留首尾、压缩中间的截断。
pub fn truncate_middle(text: &str, limit: usize) -> String {
    if text.len() <= limit || limit == 0 {
        return text.to_string();
    }
    let mut head_end = limit / 2;
    while head_end > 0 && !text.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = text.len() - (limit / 2);
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    format!(
        "{}\n... [已截断 {} 字节] ...\n{}",
        &text[..head_end],
        text.len() - head_end - (text.len() - tail_start),
        &text[tail_start..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_exit_code_and_sections() {
        let out = render_shell_output(Some(2), "out", "boom");
        assert!(out.starts_with("退出码：2"), "{out}");
        assert!(out.contains("out"));
        assert!(out.contains("--- 标准错误 ---"));
        assert!(out.contains("boom"));
    }

    #[test]
    fn empty_stderr_is_omitted() {
        let out = render_shell_output(Some(0), "ok", "");
        assert_eq!(out, "退出码：0\nok");
    }

    #[test]
    fn truncation_keeps_head_and_tail() {
        let text = format!("HEAD{}TAIL", "a".repeat(20_000));
        let cut = truncate_middle(&text, 1024);
        assert!(cut.len() < 2_000);
        assert!(cut.contains("已截断"));
        assert!(cut.starts_with("HEAD"), "{}", &cut[..20]);
        assert!(cut.ends_with("TAIL"));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn powershell_echo_runs_without_git_bash() {
        let out = Shell::default()
            .call(
                &mut ToolContext::new(),
                ShellArgs {
                    command: "Write-Output \"hi\"".into(),
                    cwd: None,
                    timeout_secs: None,
                    background: None,
                },
            )
            .await
            .expect("shell 应可用");
        assert!(out.contains("hi"), "{out}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sh_printf_runs() {
        let out = Shell::default()
            .call(
                &mut ToolContext::new(),
                ShellArgs {
                    command: "printf hi".into(),
                    cwd: None,
                    timeout_secs: None,
                    background: None,
                },
            )
            .await
            .expect("shell 应可用");
        assert!(out.contains("hi"), "{out}");
    }

    #[test]
    fn rewrite_for_legacy_pwsh_approximates_short_circuit() {
        let out = rewrite_for_legacy_pwsh("a && b");
        assert!(out.contains("; if($?) {"));
        assert_eq!(rewrite_for_legacy_pwsh("no separators"), "no separators");
    }

    #[test]
    fn none_timeout_uses_default_shell_timeout() {
        assert_eq!(effective_timeout(None), Duration::from_secs(300));
        assert_eq!(effective_timeout(Some(5)), Duration::from_secs(5));
        assert_eq!(effective_timeout(Some(0)), Duration::from_secs(1));
        assert_eq!(DEFAULT_SHELL_TIMEOUT_SECS, 300);
    }
}
