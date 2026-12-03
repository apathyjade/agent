//! `settings.*` 方法。

use std::collections::HashMap;

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, serialization_failure};

/// 批量写入键值设置。
pub async fn update_settings(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let settings: HashMap<String, String> = params
        .get("settings")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid_params("settings"))?;
    agent_api::settings::update_settings(state, settings)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取全部设置。
pub async fn get_settings(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let settings = agent_api::settings::get_settings(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(settings).map_err(|error| serialization_failure(&error))
}
