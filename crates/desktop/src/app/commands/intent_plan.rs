//! 会话级计划命令的 Tauri 薄包装层。
//!
//! 实现位于 tauri 无关的 `agent-api` crate；这里仅保留 `#[tauri::command]`
//! 并转发到 `agent_api::intent_plan`。

use tauri::State;

use agent_core::error::Result;
use agent_engine::orchestrator::plan_types::ExecutionPlan;
use crate::app::state::AppState;
use agent_api::intent_plan::DecomposeMessageResult;

/// 拆解消息并落待确认计划。
#[tauri::command]
pub async fn decompose_message(
    state: State<'_, AppState>,
    session_id: String,
    content: String,
    turn_id: Option<String>,
) -> Result<DecomposeMessageResult> {
    agent_api::intent_plan::decompose_message(state.inner(), session_id, content, turn_id).await
}

/// 改写待确认步骤指令。
#[tauri::command]
pub async fn update_plan_step(
    state: State<'_, AppState>,
    plan_id: String,
    step_id: String,
    instruction: String,
) -> Result<ExecutionPlan> {
    agent_api::intent_plan::update_plan_step(state.inner(), plan_id, step_id, instruction).await
}

/// 移除待确认步骤。
#[tauri::command]
pub async fn remove_plan_step(
    state: State<'_, AppState>,
    plan_id: String,
    step_id: String,
) -> Result<ExecutionPlan> {
    agent_api::intent_plan::remove_plan_step(state.inner(), plan_id, step_id).await
}

/// 取消待确认计划。
#[tauri::command]
pub async fn cancel_plan(state: State<'_, AppState>, plan_id: String) -> Result<()> {
    agent_api::intent_plan::cancel_plan(state.inner(), plan_id).await
}
