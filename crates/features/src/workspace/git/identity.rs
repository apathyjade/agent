use agent_core::error::{AppError, Result};

pub(crate) fn ensure_identity(repo: &git2::Repository) -> Result<()> {
    if repo.signature().is_ok() {
        return Ok(());
    }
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
