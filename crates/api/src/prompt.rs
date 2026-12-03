//! 系统提示词库的纯 Rust 实现。
//!
//! 与「会话自己的系统提示词」不同：这里是可复用的提示词模板，其中最多
//! 一条被标记为默认值，新建会话时使用。`desktop` 与 `agent-server` 都只做
//! 参数转发，不复制这里的逻辑。

use chrono::Utc;
use uuid::Uuid;

use agent_core::db::models::SystemPrompt;
use agent_core::error::Result;

use crate::state::AppState;

/// 新建提示词模板。新模板**不会**自动成为默认值。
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

/// 列出全部提示词模板。
pub async fn list_system_prompts(state: &AppState) -> Result<Vec<SystemPrompt>> {
    let db = state.db.lock().await;
    db.list_system_prompts()
}

/// 删除提示词模板；删除默认模板后「默认」为空，而不是自动转移给别的模板。
pub async fn delete_system_prompt(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.delete_system_prompt(&id)
}

/// 把指定模板设为唯一默认值（其余模板的 `is_default` 会被清空）。
pub async fn set_default_system_prompt(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.set_default_system_prompt(&id)
}

/// 读取默认提示词模板；未设置时返回 `Ok(None)`。
pub async fn get_default_system_prompt(state: &AppState) -> Result<Option<SystemPrompt>> {
    let db = state.db.lock().await;
    db.get_default_system_prompt()
}
