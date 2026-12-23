//! `memory.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, optional_str, required_str, serialization_failure};

/// 读取记忆配置。
pub async fn get_memory_config(
    state: &AppState,
    _params: &Value,
) -> Result<Value, RpcError> {
    let config = agent_api::memory::get_memory_config(state).await;
    serde_json::to_value(config).map_err(|error| serialization_failure(&error))
}

/// 更新记忆配置；配置不完整或校验失败映射为参数错误。
pub async fn update_memory_config(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let config: agent_features::memory::MemoryConfig = params
        .get("config")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid_params("config"))?;
    let updated = agent_api::memory::update_memory_config(state, config)
        .await
        .map_err(|error| match error {
            agent_core::error::AppError::InvalidInput(_) => invalid_params("config"),
            other => internal(other),
        })?;
    serde_json::to_value(updated).map_err(|error| serialization_failure(&error))
}

/// 读取全局与工作区记忆文件。
pub async fn read_memory_file(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let workspace = optional_str(params, "workspace")?;
    let view = agent_api::memory::read_memory_files(state, workspace)
        .await
        .map_err(internal)?;
    serde_json::to_value(view).map_err(|error| serialization_failure(&error))
}

/// 覆盖写指定作用域的记忆文件。
pub async fn write_memory_file(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let scope_text = required_str(params, "scope")?;
    let scope: agent_api::memory::MemoryFileScope =
        serde_json::from_value(Value::String(scope_text))
            .map_err(|_| invalid_params("scope"))?;
    let workspace = optional_str(params, "workspace")?;
    let content = required_str(params, "content")?;
    let path = agent_api::memory::write_memory_file_for_scope(state, scope, workspace, content)
        .await
        .map_err(|error| match error {
            agent_core::error::AppError::InvalidInput(_) => invalid_params("workspace"),
            other => internal(other),
        })?;
    Ok(serde_json::json!({ "path": path }))
}
