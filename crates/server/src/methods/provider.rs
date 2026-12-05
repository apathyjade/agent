//! `provider.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, optional_str, optional_string_array, required_str, required_string_array,
    serialization_failure,
};

/// 列出所有内置 provider 的配置状态。
pub async fn list_providers(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let providers = agent_api::provider::list_providers(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(providers).map_err(|error| serialization_failure(&error))
}

/// 完整配置一个 provider。
pub async fn setup_provider(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::provider::setup_provider(
        state,
        required_str(params, "provider")?,
        required_str(params, "api_key")?,
        optional_str(params, "base_url")?,
        required_string_array(params, "enabled_models")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 增量更新 provider 配置。
pub async fn update_provider_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::provider::update_provider_config(
        state,
        required_str(params, "provider")?,
        optional_str(params, "api_key")?,
        optional_str(params, "base_url")?,
        optional_string_array(params, "enabled_models")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 移除一个 provider。
pub async fn remove_provider(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::provider::remove_provider(state, required_str(params, "provider")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 列出某 provider 在配置中登记的全部模型。
pub async fn get_provider_models(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let models = agent_api::provider::get_provider_models(state, required_str(params, "provider")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(models).map_err(|error| serialization_failure(&error))
}

/// 从 provider 的 `/models` 拉取并缓存模型清单。
pub async fn fetch_models(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let models =
        agent_api::provider::fetch_provider_models(state, &required_str(params, "provider")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(models).map_err(|error| serialization_failure(&error))
}

/// 按 provider 分组返回配置中的全部模型。
pub async fn get_available_models(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let models = agent_api::provider::get_available_models(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(models).map_err(|error| serialization_failure(&error))
}
