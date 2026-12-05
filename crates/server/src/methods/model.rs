//! `model.*` 方法。
//!
//! 模型清单来自 provider 缓存，这里不再提供新增/删除/更新模型的入口；
//! 只保留列出与默认模型读写。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, optional_str, required_str, serialization_failure};

/// 列出可用模型。
pub async fn get_models(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let models = agent_api::model::get_models(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(models).map_err(|error| serialization_failure(&error))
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

/// 读取当前默认模型引用。
pub async fn get_default_model(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let model = agent_api::model::get_default_model(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(model).map_err(|error| serialization_failure(&error))
}
