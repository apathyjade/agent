//! `session.*` 方法。
//!
//! 参数校验集中在这里：缺失或类型不符统一返回 `-32602`；业务错误经
//! [`internal`] 映射，`Busy` 单独保留 `1001` 以便客户端区分「稍后重试」。

use agent_api::state::AppState;
use agent_core::error::AppError;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde_json::Value;

/// 新建会话。
pub async fn create_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session = agent_api::session::create_session(
        state,
        required_str(params, "title")?,
        required_str(params, "model_id")?,
        optional_str(params, "system_prompt")?,
        optional_str(params, "persona_id")?,
        optional_str(params, "project_id")?,
    )
    .await
    .map_err(internal)?;

    serde_json::to_value(session).map_err(|error| serialization_failure(&error))
}

/// 列出会话。
pub async fn list_sessions(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let sessions = agent_api::session::list_sessions(
        state,
        optional_bool(params, "include_archived")?,
        optional_str(params, "project_id")?,
    )
    .await
    .map_err(internal)?;

    serde_json::to_value(sessions).map_err(|error| serialization_failure(&error))
}

/// 发送消息并流式接收回合。
///
/// 事件通过 `EventSink` 主动推送；本方法的返回值是回合结束时的最终文本，
/// 与桌面端 `invoke("send_message_stream")` 的语义一致。
pub async fn send_message_stream(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let text = agent_api::session::send_message_stream(
        state,
        required_str(params, "session_id")?,
        required_str(params, "content")?,
        optional_bool(params, "tools_enabled")?,
        optional_str(params, "active_persona_id")?,
        optional_str(params, "plan_id")?,
        optional_str(params, "turn_id")?,
    )
    .await
    .map_err(internal)?;

    Ok(Value::String(text))
}

/// 取必需字符串参数。
fn required_str(params: &Value, key: &str) -> Result<String, RpcError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid_params(key))
}

/// 取可选字符串参数；缺省与 `null` 都视为未提供。
fn optional_str(params: &Value, key: &str) -> Result<Option<String>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid_params(key)),
    }
}

/// 取可选布尔参数；缺省与 `null` 都视为未提供。
fn optional_bool(params: &Value, key: &str) -> Result<Option<bool>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(invalid_params(key)),
    }
}

/// 构造参数错误。
fn invalid_params(key: &str) -> RpcError {
    RpcError::new(
        codes::INVALID_PARAMS,
        format!("invalid or missing parameter `{key}`"),
    )
}

/// 业务错误 → 协议错误：忙额外保留 `1001`，其余一律内部错误。
fn internal(error: AppError) -> RpcError {
    let code = match error {
        AppError::Busy(_) => codes::BUSY,
        _ => codes::INTERNAL,
    };
    RpcError::new(code, error.to_string())
}

/// 结果序列化失败只可能是内部缺陷。
fn serialization_failure(error: &serde_json::Error) -> RpcError {
    RpcError::new(
        codes::INTERNAL,
        format!("failed to serialize response: {error}"),
    )
}
