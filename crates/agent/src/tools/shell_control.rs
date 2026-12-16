//! `shell_output` 与 `shell_kill` 两个后台进程控制工具。

use std::sync::Arc;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::tools::shell_process::{ProcessInfo, ProcessStatus, ShellProcesses};

/// 查看后台进程输出与列表。
#[derive(Clone, Debug, Default)]
pub struct ShellOutput {
    /// 后台进程表；未注入时工具不可用。
    pub procs: Option<Arc<ShellProcesses>>,
}

/// `shell_output` 参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShellOutputArgs {
    /// 进程 id；省略时列出全部后台进程。
    pub id: Option<String>,
    /// 读取起始字节偏移；省略时从 0 开始。
    pub offset: Option<u64>,
}

impl Tool for ShellOutput {
    const NAME: &'static str = "shell_output";
    type Args = ShellOutputArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "查看后台 shell 进程：省略 id 列出全部进程，指定 id 增量读取输出与状态".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<ShellOutputArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Shell Output")
            .with_read_only(true)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let procs = self
            .procs
            .as_ref()
            .ok_or_else(|| ToolExecutionError::other("后台运行未启用"))?;
        match args.id {
            None => Ok(render_list(&procs.list())),
            Some(id) => {
                let res = procs.read(&id, args.offset.unwrap_or(0))?;
                Ok(format!(
                    "状态：{}\nnext_offset：{}\n输出：\n{}",
                    render_status(&res.status),
                    res.next_offset,
                    res.output
                ))
            }
        }
    }
}

/// 结束后台进程树。
#[derive(Clone, Debug, Default)]
pub struct ShellKill {
    /// 后台进程表；未注入时工具不可用。
    pub procs: Option<Arc<ShellProcesses>>,
}

/// `shell_kill` 参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShellKillArgs {
    /// 要结束的进程 id。
    pub id: String,
}

impl Tool for ShellKill {
    const NAME: &'static str = "shell_kill";
    type Args = ShellKillArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "结束后台 shell 进程及其子进程树".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<ShellKillArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Shell Kill")
            .with_read_only(false)
            .with_destructive(true)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let procs = self
            .procs
            .as_ref()
            .ok_or_else(|| ToolExecutionError::other("后台运行未启用"))?;
        if procs.kill(&args.id).await {
            Ok(format!("已结束后台进程 {}", args.id))
        } else {
            Ok(format!("未找到运行中的后台进程：{}", args.id))
        }
    }
}

/// 进程状态的文本展示。
fn render_status(status: &ProcessStatus) -> String {
    match status {
        ProcessStatus::Running => "运行中".to_string(),
        ProcessStatus::Exited(code) => format!("已退出（{code}）"),
        ProcessStatus::Killed => "已终止".to_string(),
        ProcessStatus::Failed(msg) => format!("失败（{msg}）"),
    }
}

/// 进程列表的文本展示。
fn render_list(list: &[ProcessInfo]) -> String {
    if list.is_empty() {
        return "当前没有后台进程".to_string();
    }
    list.iter()
        .map(|p| {
            let pid = p
                .pid
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".to_string());
            let session = p.session_id.as_deref().unwrap_or("-");
            format!(
                "{} pid={} 状态={} 会话={} 命令={}",
                p.id,
                pid,
                render_status(&p.status),
                session,
                p.command
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::shell_process::{ProcessStatus, ShellProcesses};
    use rig::tool::{Tool, ToolContext};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    #[cfg(windows)]
    fn short_command() -> &'static str {
        "Write-Output a"
    }
    #[cfg(unix)]
    fn short_command() -> &'static str {
        "printf 'a\\n'"
    }

    fn temp_log_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "agent-shell-control-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("创建临时日志目录");
        dir
    }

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
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    #[tokio::test]
    async fn shell_output_without_id_lists_processes() {
        let procs = Arc::new(ShellProcesses::new(temp_log_dir()));
        let tool = ShellOutput {
            procs: Some(procs.clone()),
        };
        let out = tool
            .call(
                &mut ToolContext::new(),
                ShellOutputArgs {
                    id: None,
                    offset: None,
                },
            )
            .await
            .expect("列出进程");
        assert!(out.contains("当前没有后台进程"), "{out}");
    }

    #[tokio::test]
    async fn shell_output_returns_increment_and_status() {
        let procs = Arc::new(ShellProcesses::new(temp_log_dir()));
        let info = procs
            .start(short_command(), None, None)
            .await
            .expect("start");
        wait_stopped(&procs, &info.id).await;
        let tool = ShellOutput {
            procs: Some(procs.clone()),
        };
        let out = tool
            .call(
                &mut ToolContext::new(),
                ShellOutputArgs {
                    id: Some(info.id.clone()),
                    offset: None,
                },
            )
            .await
            .expect("读取输出");
        assert!(out.contains('a'), "{out}");
        assert!(out.contains("next_offset"), "{out}");
    }

    #[tokio::test]
    async fn shell_kill_unknown_id_reports_not_found() {
        let procs = Arc::new(ShellProcesses::new(temp_log_dir()));
        let tool = ShellKill {
            procs: Some(procs.clone()),
        };
        let out = tool
            .call(
                &mut ToolContext::new(),
                ShellKillArgs {
                    id: "bg-nope".to_string(),
                },
            )
            .await
            .expect("未知 id 不 panic");
        assert!(out.contains("bg-nope"), "{out}");
    }

    #[tokio::test]
    async fn controls_error_when_background_disabled() {
        let err = ShellOutput { procs: None }
            .call(
                &mut ToolContext::new(),
                ShellOutputArgs {
                    id: None,
                    offset: None,
                },
            )
            .await
            .expect_err("未注入进程表应报错");
        assert!(err.to_string().contains("后台运行未启用"), "{err}");
        let err = ShellKill { procs: None }
            .call(
                &mut ToolContext::new(),
                ShellKillArgs {
                    id: "bg-1".to_string(),
                },
            )
            .await
            .expect_err("未注入进程表应报错");
        assert!(err.to_string().contains("后台运行未启用"), "{err}");
    }
}
