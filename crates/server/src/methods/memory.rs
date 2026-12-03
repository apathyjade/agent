//! `memory.*` 方法。

use agent_api::state::AppState;
use agent_features::memory::{CreateMemoryParams, UpdateMemoryParams};
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, optional_str, required_str, serialization_failure};

/// 反序列化 `params` 下的结构体参数；字段缺失由结构体自身默认值处理。
fn struct_param<T: serde::de::DeserializeOwned>(params: &Value) -> Result<T, RpcError> {
    params
        .get("params")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid_params("params"))
}

/// 新建记忆。
pub async fn create_memory(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let body: CreateMemoryParams = struct_param(params)?;
    let memory = agent_api::memory::create_memory(state, body)
        .await
        .map_err(internal)?;
    serde_json::to_value(memory).map_err(|error| serialization_failure(&error))
}

/// 列出全部记忆。
pub async fn list_memories(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let memories = agent_api::memory::list_memories(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(memories).map_err(|error| serialization_failure(&error))
}

/// 按 id 读取记忆。
pub async fn get_memory(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let memory = agent_api::memory::get_memory(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(memory).map_err(|error| serialization_failure(&error))
}

/// 检索记忆。
pub async fn search_memories(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let memories = agent_api::memory::search_memories(
        state,
        required_str(params, "query")?,
        optional_str(params, "memory_type")?,
        optional_str(params, "scope")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(memories).map_err(|error| serialization_failure(&error))
}

/// 更新记忆。
pub async fn update_memory(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let body: UpdateMemoryParams = struct_param(params)?;
    let memory = agent_api::memory::update_memory(state, id, body)
        .await
        .map_err(internal)?;
    serde_json::to_value(memory).map_err(|error| serialization_failure(&error))
}

/// 删除记忆。
pub async fn delete_memory(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::memory::delete_memory(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}
