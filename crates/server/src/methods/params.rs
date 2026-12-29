use agent_core::error::AppError;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde::de::DeserializeOwned;
use serde_json::Value;

pub fn parse<T: DeserializeOwned>(params: &Value) -> Result<T, RpcError> {
    serde_json::from_value(params.clone())
        .map_err(|error| RpcError::new(codes::INVALID_PARAMS, format!("invalid params: {error}")))
}

pub fn required_str(params: &Value, key: &str) -> Result<String, RpcError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid_params(key))
}

pub fn optional_str(params: &Value, key: &str) -> Result<Option<String>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid_params(key)),
    }
}

pub fn optional_bool(params: &Value, key: &str) -> Result<Option<bool>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(invalid_params(key)),
    }
}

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

pub fn required_string_array(params: &Value, key: &str) -> Result<Vec<String>, RpcError> {
    optional_string_array(params, key).and_then(|value| value.ok_or_else(|| invalid_params(key)))
}

pub fn optional_i64(params: &Value, key: &str) -> Result<Option<i64>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_i64().map(Some).ok_or_else(|| invalid_params(key)),
    }
}

pub fn required_bool(params: &Value, key: &str) -> Result<bool, RpcError> {
    params
        .get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| invalid_params(key))
}

pub fn invalid_params(key: &str) -> RpcError {
    RpcError::new(
        codes::INVALID_PARAMS,
        format!("invalid or missing parameter `{key}`"),
    )
}

pub fn internal(error: AppError) -> RpcError {
    let code = match error {
        AppError::Busy(_) => codes::BUSY,
        AppError::NotFound(_) => codes::NOT_FOUND,
        AppError::Workspace(_) => codes::WORKSPACE_NOT_READY,
        AppError::ModelNotConfigured(_) => codes::MODEL_NOT_CONFIGURED,
        AppError::InvalidInput(_) => codes::INVALID_PARAMS,
        _ => codes::INTERNAL,
    };
    RpcError::new(code, error.to_string())
}

pub fn serialization_failure(error: &serde_json::Error) -> RpcError {
    RpcError::new(
        codes::INTERNAL,
        format!("failed to serialize response: {error}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_error_maps_to_stable_rpc_codes() {
        assert_eq!(internal(AppError::Busy("b".into())).code, codes::BUSY);
        assert_eq!(
            internal(AppError::NotFound("n".into())).code,
            codes::NOT_FOUND
        );
        assert_eq!(
            internal(AppError::Workspace("w".into())).code,
            codes::WORKSPACE_NOT_READY
        );
        assert_eq!(
            internal(AppError::ModelNotConfigured("m".into())).code,
            codes::MODEL_NOT_CONFIGURED
        );
        assert_eq!(
            internal(AppError::InvalidInput("i".into())).code,
            codes::INVALID_PARAMS
        );
        assert_eq!(
            internal(AppError::Tool("t".into())).code,
            codes::INTERNAL
        );
    }
}
