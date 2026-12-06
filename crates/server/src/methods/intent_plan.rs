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
        optional_str(params, "existing_user_message_id")?,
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

/// 跳过失败步骤；返回更新后的计划详情。
pub async fn skip_plan_step(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let plan_id = required_str(params, "plan_id")?;
    agent_api::intent_plan::skip_plan_step(
        state,
        &required_str(params, "session_id")?,
        &plan_id,
        &required_str(params, "step_id")?,
    )
    .await
    .map_err(internal)?;
    plan_detail(state, &plan_id).await
}

/// 重试失败步骤；返回更新后的计划详情。
pub async fn retry_plan_step(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let plan_id = required_str(params, "plan_id")?;
    agent_api::intent_plan::retry_plan_step(
        state,
        &required_str(params, "session_id")?,
        &plan_id,
        &required_str(params, "step_id")?,
    )
    .await
    .map_err(internal)?;
    plan_detail(state, &plan_id).await
}

/// 复用 `get_plan_detail` 的序列化形状。
async fn plan_detail(state: &AppState, plan_id: &str) -> Result<Value, RpcError> {
    let detail = agent_api::execution::get_plan_detail(state, plan_id.to_string())
        .await
        .map_err(internal)?;
    serde_json::to_value(detail).map_err(|error| serialization_failure(&error))
}
