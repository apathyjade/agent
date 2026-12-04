//! `execution.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, optional_str, required_str, serialization_failure};

/// 执行一份计划：优先按 `plan_id` 走「已确认计划的回合」入口，
/// 缺省时退回旧的 `plan_json` 自主执行路径（保留一个版本周期）。
pub async fn execute_plan(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    if let Some(plan_id) = optional_str(params, "plan_id")? {
        agent_api::intent_plan::execute_plan(state, &session_id, &plan_id)
            .await
            .map_err(internal)?;
        return Ok(Value::Null);
    }
    agent_api::execution::execute_plan(
        state,
        session_id,
        required_str(params, "plan_json")?,
        optional_str(params, "turn_id")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 暂停计划执行。
pub async fn pause_execution(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::execution::pause_execution(state, required_str(params, "session_id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 恢复计划执行。
pub async fn resume_execution(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::execution::resume_execution(state, required_str(params, "session_id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 取消计划执行。
pub async fn cancel_execution(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::execution::cancel_execution(state, required_str(params, "session_id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取会话执行状态。
pub async fn get_execution_status(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let status =
        agent_api::execution::get_execution_status(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(status).map_err(|error| serialization_failure(&error))
}

/// 读取计划详情。
pub async fn get_plan_detail(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let detail = agent_api::execution::get_plan_detail(state, required_str(params, "plan_id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(detail).map_err(|error| serialization_failure(&error))
}
