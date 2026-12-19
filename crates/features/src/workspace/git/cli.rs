//! 系统 `git` CLI 的统一执行入口。

use std::path::Path;
use std::process::Command;

use agent_core::error::{AppError, Result};

/// `git` 命令行调用的输出。
#[derive(Debug, Clone)]
pub struct GitCommandOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// 在指定仓库根目录运行系统 `git`；参数始终以数组传入，不拼接 shell 字符串。
///
/// 所有命令行走 `git` 的调用都收敛到此函数，便于后续统一改为异步/阻塞池执行。
pub(crate) fn run_git(root: Option<&Path>, args: &[&str]) -> Result<GitCommandOutput> {
    let root = root.ok_or_else(|| AppError::Workspace("not a git repository".to_string()))?;
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| AppError::Workspace(format!("run git failed: {e}")))?;
    Ok(GitCommandOutput {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    })
}
