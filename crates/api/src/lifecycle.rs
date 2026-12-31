use agent_core::error::{AppError, Result};

use crate::state::AppState;

pub use agent_core::db::models::SessionSummary;
pub use agent_features::session::lifecycle::config::LifecycleConfig;

pub async fn get_session_summaries(
    state: &AppState,
    session_id: String,
) -> Result<Vec<SessionSummary>> {
    let db = state.db.lock().await;
    db.get_session_summaries(&session_id)
}

pub async fn force_generate_summary(
    state: &AppState,
    session_id: String,
) -> Result<SessionSummary> {
    let db = state.db.lock().await;
    let session = db
        .get_session(&session_id)?
        .ok_or_else(|| AppError::NotFound("Session not found".to_string()))?;
    drop(db);

    agent_features::session::lifecycle::summarizer::force_generate_summary(
        &state.lifecycle,
        &session_id,
        &session.model_id,
    )
    .await
}

pub async fn get_lifecycle_config(state: &AppState) -> Result<LifecycleConfig> {
    Ok(state.lifecycle.config.lock().await.clone())
}

pub async fn update_lifecycle_config(state: &AppState, config: LifecycleConfig) -> Result<()> {
    *state.lifecycle.config.lock().await = config;
    state.lifecycle.save_config().await
}
