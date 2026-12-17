//! `clarification.*` 方法。

use agent_api::state::AppState;
use agent_core::clarify::ClarificationOutcome;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, required_str};

/// 回复一次澄清请求。
///
/// `outcome` 缺失或无法解析为 [`ClarificationOutcome`] 时返回参数错误；
/// 未知请求 id 的 `NotFound` 由 [`internal`] 映射为内部错误。
pub async fn respond(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let outcome = params
        .get("outcome")
        .cloned()
        .ok_or_else(|| invalid_params("outcome"))
        .and_then(|value| {
            serde_json::from_value::<ClarificationOutcome>(value)
                .map_err(|_| invalid_params("outcome"))
        })?;
    agent_api::clarification::respond(&state.clarification, id, outcome).map_err(internal)?;
    Ok(Value::Null)
}
