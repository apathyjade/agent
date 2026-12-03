//! 会话命令的 Tauri 薄包装层。
//!
//! 真正的实现在 tauri 无关的 `agent-api` crate；这里只保留 `#[tauri::command]`
//! 属性、把 `State` 解引用成 `&AppState`，再转发给 `agent_api::session`。

use tauri::State;

use agent_core::db::models::{Message as DbMessage, Session as DbSession};
use agent_core::error::Result;
use crate::app::state::AppState;

/// 新建会话。
#[tauri::command]
pub async fn create_session(
    state: State<'_, AppState>,
    title: String,
    model_id: String,
    system_prompt: Option<String>,
    persona_id: Option<String>,
    project_id: Option<String>,
) -> Result<DbSession> {
    agent_api::session::create_session(
        state.inner(),
        title,
        model_id,
        system_prompt,
        persona_id,
        project_id,
    )
    .await
}

/// 列出会话。
#[tauri::command]
pub async fn list_sessions(
    state: State<'_, AppState>,
    include_archived: Option<bool>,
    project_id: Option<String>,
) -> Result<Vec<DbSession>> {
    agent_api::session::list_sessions(state.inner(), include_archived, project_id).await
}

/// 归档会话。
#[tauri::command]
pub async fn archive_session(state: State<'_, AppState>, id: String) -> Result<()> {
    agent_api::session::archive_session(state.inner(), id).await
}

/// 取消归档。
#[tauri::command]
pub async fn unarchive_session(state: State<'_, AppState>, id: String) -> Result<()> {
    agent_api::session::unarchive_session(state.inner(), id).await
}

/// 列出已归档会话。
#[tauri::command]
pub async fn list_archived_sessions(state: State<'_, AppState>) -> Result<Vec<DbSession>> {
    agent_api::session::list_archived_sessions(state.inner()).await
}

/// 读取单个会话。
#[tauri::command]
pub async fn get_session(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<DbSession>> {
    agent_api::session::get_session(state.inner(), id).await
}

/// 删除会话。
#[tauri::command]
pub async fn delete_session(state: State<'_, AppState>, id: String) -> Result<()> {
    agent_api::session::delete_session(state.inner(), id).await
}

/// 修改会话标题。
#[tauri::command]
pub async fn update_session_title(
    state: State<'_, AppState>,
    id: String,
    title: String,
) -> Result<()> {
    agent_api::session::update_session_title(state.inner(), id, title).await
}

/// 修改会话模型。
#[tauri::command]
pub async fn update_session_model(
    state: State<'_, AppState>,
    id: String,
    model_id: String,
) -> Result<()> {
    agent_api::session::update_session_model(state.inner(), id, model_id).await
}

/// 修改会话系统提示词。
#[tauri::command]
pub async fn update_session_system_prompt(
    state: State<'_, AppState>,
    id: String,
    system_prompt: String,
) -> Result<()> {
    agent_api::session::update_session_system_prompt(state.inner(), id, system_prompt).await
}

/// 修改会话配置。
#[tauri::command]
pub async fn update_session_config(
    state: State<'_, AppState>,
    id: String,
    config: String,
) -> Result<()> {
    agent_api::session::update_session_config(state.inner(), id, config).await
}

/// 清空会话消息。
#[tauri::command]
pub async fn clear_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<()> {
    agent_api::session::clear_session(state.inner(), session_id).await
}

/// 非流式发送消息。
#[tauri::command]
pub async fn send_message(
    state: State<'_, AppState>,
    session_id: String,
    content: String,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
) -> Result<DbMessage> {
    agent_api::session::send_message(
        state.inner(),
        session_id,
        content,
        tools_enabled,
        active_persona_id,
    )
    .await
}

/// 流式发送消息。
#[tauri::command]
pub async fn send_message_stream(
    state: State<'_, AppState>,
    session_id: String,
    content: String,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    plan_id: Option<String>,
    turn_id: Option<String>,
) -> Result<String> {
    agent_api::session::send_message_stream(
        state.inner(),
        session_id,
        content,
        tools_enabled,
        active_persona_id,
        plan_id,
        turn_id,
    )
    .await
}

/// 读取会话消息。
#[tauri::command]
pub async fn get_messages(state: State<'_, AppState>, session_id: String) -> Result<Vec<DbMessage>> {
    agent_api::session::get_messages(state.inner(), session_id).await
}

/// 读取会话回合日志摘要。
#[tauri::command]
pub async fn get_session_turn_logs(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<agent_core::db::models::TurnLogSummary>> {
    agent_api::session::get_session_turn_logs(state.inner(), session_id).await
}

/// 读取单个回合日志。
#[tauri::command]
pub async fn get_session_turn_log(
    state: State<'_, AppState>,
    turn_id: String,
) -> Result<Option<agent_core::db::models::TurnLogRecord>> {
    agent_api::session::get_session_turn_log(state.inner(), turn_id).await
}

/// 保存请求上下文。
#[tauri::command]
pub async fn save_request_context(
    state: State<'_, AppState>,
    session_id: String,
    messages_json: String,
) -> Result<()> {
    agent_api::session::save_request_context(state.inner(), session_id, messages_json).await
}

/// 读取请求上下文。
#[tauri::command]
pub async fn get_request_context(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<String>> {
    agent_api::session::get_request_context(state.inner(), session_id).await
}
