//! 计划执行状态查询。
//!
//! 旧的计划执行器已移除：已确认计划由统一回合执行器（turn harness）执行，
//! 本模块只保留状态与计划详情的只读查询。

use agent_core::error::{AppError, Result};

use crate::state::AppState;

pub use agent_engine::orchestrator::plan_types::ExecutionPlan;

/// 读取会话持久化的执行状态 JSON（`{"type":"idle"}` 等）；会话不存在时返回 `Ok(None)`。
pub async fn get_execution_status(state: &AppState, session_id: String) -> Result<Option<String>> {
    let db = state.db.lock().await;
    let sess = db.get_session(&session_id)?;
    Ok(sess.map(|s| s.execution_status))
}

/// 读取计划详情：`{ "plan": ExecutionPlan, "step_records": [...] }`。
///
/// 计划不存在时返回 `Ok(None)`；`step_records` 是该计划每一步的落库记录
/// （状态、结果），与 `plan` 的静态定义配合展示。
pub async fn get_plan_detail(
    state: &AppState,
    plan_id: String,
) -> Result<Option<serde_json::Value>> {
    let db = state.db.lock().await;

    let plan_record = db.get_execution_plan(&plan_id)?;

    let plan_record = match plan_record {
        Some(p) => p,
        None => return Ok(None),
    };

    let plan: ExecutionPlan = serde_json::from_str(&plan_record.plan_json)
        .map_err(|e| AppError::InvalidInput(format!("Failed to parse plan: {}", e)))?;

    let steps = db.get_plan_steps(&plan_id)?;

    Ok(Some(serde_json::json!({
        "plan": plan,
        "step_records": steps,
    })))
}
