use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

const MAX_OUTPUT_BYTES: usize = 10 * 1024 * 1024;

pub const DEFAULT_SHELL_TIMEOUT_SECS: u64 = 300;

fn effective_timeout(timeout_secs: Option<u64>) -> Duration {
    match timeout_secs {
        None => Duration::from_secs(DEFAULT_SHELL_TIMEOUT_SECS),
        Some(0) => Duration::from_secs(1),
        Some(secs) => Duration::from_secs(secs),
    }
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShellArgs {
    pub command: String,
    pub cwd: Option<String>,
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub background: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct Shell {
    pub base: Option<std::path::PathBuf>,
    pub procs: Option<std::sync::Arc<crate::tools::shell_process::ShellProcesses>>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellKind {
    Pwsh,
    PowerShell,
    Cmd,
    #[cfg_attr(windows, allow(dead_code))]
    Sh,
}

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

fn rewrite_for_legacy_pwsh(command: &str) -> String {
    let count = command.matches("&&").count();
    let mut out = command.replace("&&", "; if($?) {");
    for _ in 0..count {
        out.push_str(" }");
    }
    out
}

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

pub use agent_core::util::extract_abs_paths;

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
