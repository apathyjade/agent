//! `model.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, optional_str, optional_u32, required_str, serialization_failure};

/// 列出可用模型。
pub async fn get_models(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let models = agent_api::model::get_models(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(models).map_err(|error| serialization_failure(&error))
}

/// 直接向配置追加一个模型。
pub async fn add_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::model::add_model(
        state,
        required_str(params, "id")?,
        required_str(params, "name")?,
        required_str(params, "display_name")?,
        required_str(params, "provider")?,
        required_str(params, "api_key")?,
        optional_str(params, "base_url")?,
        optional_u32(params, "context_window")?,
        optional_u32(params, "max_tokens")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 从配置中移除一个模型。
pub async fn remove_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::model::remove_model(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 部分更新一个模型。
pub async fn update_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::model::update_model(
        state,
        required_str(params, "id")?,
        optional_str(params, "name")?,
        optional_str(params, "display_name")?,
        optional_str(params, "provider")?,
        optional_str(params, "api_key")?,
        optional_str(params, "base_url")?,
        super::params::optional_bool(params, "is_default")?,
        super::params::optional_bool(params, "enabled")?,
        optional_u32(params, "context_window")?,
        optional_u32(params, "max_tokens")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 把指定 `(provider, 模型)` 设为默认模型。
pub async fn set_default_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::model::set_default_model(
        state,
        optional_str(params, "provider")?.unwrap_or_default(),
        required_str(params, "id")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取当前默认模型。
pub async fn get_default_model(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let model = agent_api::model::get_default_model(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(model).map_err(|error| serialization_failure(&error))
}
