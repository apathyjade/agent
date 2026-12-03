//! `lifecycle.*` 方法。

use agent_api::lifecycle::LifecycleConfig;
use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, required_str, serialization_failure};

/// 取指定 key 下的结构体参数。
fn struct_field<T: serde::de::DeserializeOwned>(params: &Value, key: &str) -> Result<T, RpcError> {
    params
        .get(key)
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid_params(key))
}

/// 列出会话摘要。
pub async fn get_session_summaries(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let summaries =
        agent_api::lifecycle::get_session_summaries(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(summaries).map_err(|error| serialization_failure(&error))
}

/// 强制生成会话摘要。
pub async fn force_generate_summary(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::lifecycle::force_generate_summary(state, required_str(params, "session_id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取生命周期配置。
pub async fn get_lifecycle_config(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let config = agent_api::lifecycle::get_lifecycle_config(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(config).map_err(|error| serialization_failure(&error))
}

/// 更新生命周期配置。
pub async fn update_lifecycle_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let config: LifecycleConfig = struct_field(params, "config")?;
    agent_api::lifecycle::update_lifecycle_config(state, config)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}
