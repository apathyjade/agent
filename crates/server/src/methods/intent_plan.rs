//! `intent_plan.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, optional_str, required_str, serialization_failure};

/// 拆解一条消息并生成待确认计划。
pub async fn decompose_message(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let result = agent_api::intent_plan::decompose_message(
        state,
        required_str(params, "session_id")?,
        required_str(params, "content")?,
        optional_str(params, "turn_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}

/// 改写待确认步骤的指令。
pub async fn update_plan_step(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let plan = agent_api::intent_plan::update_plan_step(
        state,
        required_str(params, "plan_id")?,
        required_str(params, "step_id")?,
        required_str(params, "instruction")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(plan).map_err(|error| serialization_failure(&error))
}

/// 移除待确认步骤。
pub async fn remove_plan_step(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let plan = agent_api::intent_plan::remove_plan_step(
        state,
        required_str(params, "plan_id")?,
        required_str(params, "step_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(plan).map_err(|error| serialization_failure(&error))
}

/// 取消待确认计划。
pub async fn cancel_plan(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::intent_plan::cancel_plan(state, required_str(params, "plan_id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}
