//! `execution.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, required_str, serialization_failure};

/// 执行一份已确认的计划：只接受 `plan_id`，由统一回合执行器跑完计划内容。
pub async fn execute_plan(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let plan_id = required_str(params, "plan_id")?;
    agent_api::intent_plan::execute_plan(state, &session_id, &plan_id)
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
