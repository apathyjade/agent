//! `provider.*` 方法。

use std::collections::BTreeMap;

use agent_api::provider::{ClientKind, ProviderModelInput};
use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, invalid_params, optional_str, optional_string_array, required_str,
    serialization_failure,
};

/// 取可选参数并按 serde 反序列化为目标类型；缺省与 `null` 视为未提供。
fn optional_serde<T: serde::de::DeserializeOwned>(
    params: &Value,
    key: &str,
) -> Result<Option<T>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => serde_json::from_value(value.clone())
            .map(Some)
            .map_err(|_| invalid_params(key)),
    }
}

/// 解析可选的协议族参数。
fn optional_client(params: &Value) -> Result<Option<ClientKind>, RpcError> {
    optional_serde(params, "client")
}

/// 解析可选的附加请求头。
fn optional_headers(params: &Value) -> Result<Option<BTreeMap<String, String>>, RpcError> {
    optional_serde(params, "headers")
}

/// 解析可选的手填模型清单。
fn optional_models(params: &Value) -> Result<Option<Vec<ProviderModelInput>>, RpcError> {
    optional_serde(params, "models")
}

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
        optional_string_array(params, "enabled_models")?.unwrap_or_default(),
        optional_str(params, "name")?,
        optional_client(params)?,
        optional_headers(params)?,
        optional_models(params)?,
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
        optional_str(params, "name")?,
        optional_client(params)?,
        optional_headers(params)?,
        optional_models(params)?,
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
