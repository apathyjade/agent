use std::path::Path;
use std::process::Command;

use agent_core::error::{AppError, Result};

#[derive(Debug, Clone)]
pub struct GitCommandOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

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
