use chrono::Utc;
use uuid::Uuid;

use agent_core::db::models::SystemPrompt;
use agent_core::error::Result;

use crate::state::AppState;

pub async fn create_system_prompt(
    state: &AppState,
    name: String,
    content: String,
) -> Result<SystemPrompt> {
    let prompt = SystemPrompt {
        id: Uuid::new_v4().to_string(),
        name,
        content,
        is_default: false,
        created_at: Utc::now().to_rfc3339(),
    };

    let db = state.db.lock().await;
    db.create_system_prompt(&prompt)?;
    Ok(prompt)
}

pub async fn list_system_prompts(state: &AppState) -> Result<Vec<SystemPrompt>> {
    let db = state.db.lock().await;
    db.list_system_prompts()
}

pub async fn delete_system_prompt(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.delete_system_prompt(&id)
}

pub async fn set_default_system_prompt(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.set_default_system_prompt(&id)
}

pub async fn get_default_system_prompt(state: &AppState) -> Result<Option<SystemPrompt>> {
    let db = state.db.lock().await;
    db.get_default_system_prompt()
}
