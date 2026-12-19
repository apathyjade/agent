//! `clarification.*` 方法。

use agent_api::state::AppState;
use agent_core::clarify::ClarificationOutcome;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, required_str, serialization_failure};

/// 列出某会话尚未回答的澄清请求，供前端刷新后重放。
pub async fn list_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let pending = agent_api::clarification::list_pending(&state.clarification, &session_id);
    serde_json::to_value(pending).map_err(|error| serialization_failure(&error))
}

/// 读取会话最近一条仍在澄清中的记录；没有时返回 `null`。
///
/// 返回形状沿用旧的待答澄清 RPC：`{ question, round, max_rounds }`，
/// 其中 `question` 取最近一条问答的提问。
pub async fn get_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let pending = agent_api::clarification::get_pending(state, &session_id)
        .await
        .map_err(internal)?;
    match pending {
        Some(pending) => {
            serde_json::to_value(pending).map_err(|error| serialization_failure(&error))
        }
        None => Ok(Value::Null),
    }
}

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
