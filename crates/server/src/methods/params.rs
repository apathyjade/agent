//! JSON-RPC 参数校验的共享辅助。
//!
//! 参数缺失或类型不符统一返回 `-32602`；业务错误经 [`internal`] 映射，
//! `Busy` 单独保留 `1001` 以便客户端区分「稍后重试」。

use agent_core::error::AppError;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde_json::Value;

/// 取必需字符串参数。
pub fn required_str(params: &Value, key: &str) -> Result<String, RpcError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid_params(key))
}

/// 取可选字符串参数；缺省与 `null` 都视为未提供。
pub fn optional_str(params: &Value, key: &str) -> Result<Option<String>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid_params(key)),
    }
}

/// 取可选布尔参数；缺省与 `null` 都视为未提供。
pub fn optional_bool(params: &Value, key: &str) -> Result<Option<bool>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(invalid_params(key)),
    }
}

/// 取可选 u32 参数；缺省与 `null` 都视为未提供。
pub fn optional_u32(params: &Value, key: &str) -> Result<Option<u32>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| invalid_params(key)),
    }
}

/// 取可选字符串数组参数；缺省与 `null` 都视为未提供。
pub fn optional_string_array(params: &Value, key: &str) -> Result<Option<Vec<String>>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .map(Some)
            .ok_or_else(|| invalid_params(key)),
        Some(_) => Err(invalid_params(key)),
    }
}

/// 取必需字符串数组参数。
pub fn required_string_array(params: &Value, key: &str) -> Result<Vec<String>, RpcError> {
    optional_string_array(params, key).and_then(|value| value.ok_or_else(|| invalid_params(key)))
}

/// 取可选 i64 参数；缺省与 `null` 都视为未提供。
pub fn optional_i64(params: &Value, key: &str) -> Result<Option<i64>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_i64().map(Some).ok_or_else(|| invalid_params(key)),
    }
}

/// 取必需布尔参数。
pub fn required_bool(params: &Value, key: &str) -> Result<bool, RpcError> {
    params
        .get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| invalid_params(key))
}

/// 构造参数错误。
pub fn invalid_params(key: &str) -> RpcError {
    RpcError::new(
        codes::INVALID_PARAMS,
        format!("invalid or missing parameter `{key}`"),
    )
}

/// 业务错误 → 协议错误：忙额外保留 `1001`，其余一律内部错误。
pub fn internal(error: AppError) -> RpcError {
    let code = match error {
        AppError::Busy(_) => codes::BUSY,
        _ => codes::INTERNAL,
    };
    RpcError::new(code, error.to_string())
}

/// 结果序列化失败只可能是内部缺陷。
pub fn serialization_failure(error: &serde_json::Error) -> RpcError {
    RpcError::new(
        codes::INTERNAL,
        format!("failed to serialize response: {error}"),
    )
}
