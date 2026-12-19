//! 仓库提交身份兜底配置。

use agent_core::error::{AppError, Result};

/// 仓库未配置 `user.name`/`user.email` 时仅在仓库本地配置写入兜底身份。
///
/// 已有身份时直接返回，不写任何配置；只在仓库本地层级写入，
/// 不会修改用户的全局 git 配置。
pub(crate) fn ensure_identity(repo: &git2::Repository) -> Result<()> {
    if repo.signature().is_ok() {
        return Ok(());
    }
    // 从仓库配置快照中取本地层级，只在仓库本地 `.git/config` 写入兜底身份。
    let base = repo
        .config()
        .map_err(|e| AppError::Workspace(format!("Git config error: {e}")))?;
    let mut config = base
        .open_level(git2::ConfigLevel::Local)
        .map_err(|e| AppError::Workspace(format!("Git config error: {e}")))?;
    config
        .set_str("user.name", "Agent")
        .map_err(|e| AppError::Workspace(format!("Git config error: {e}")))?;
    config
        .set_str("user.email", "agent@local")
        .map_err(|e| AppError::Workspace(format!("Git config error: {e}")))?;
    log::warn!("git identity not configured; applied fallback identity (Agent <agent@local>)");
    Ok(())
}
