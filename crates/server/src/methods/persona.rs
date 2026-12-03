//! `persona.*` 方法。

use agent_api::state::AppState;
use agent_features::persona::{CreatePersonaParams, UpdatePersonaParams};
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, invalid_params, optional_bool, optional_str, required_str, serialization_failure,
};

/// 反序列化 `params` 下的结构体参数；字段缺失由结构体自身默认值处理。
fn struct_param<T: serde::de::DeserializeOwned>(params: &Value) -> Result<T, RpcError> {
    params
        .get("params")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid_params("params"))
}

/// 新建人设。
pub async fn create_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let body: CreatePersonaParams = struct_param(params)?;
    let persona = agent_api::persona::create_persona(state, body)
        .await
        .map_err(internal)?;
    serde_json::to_value(persona).map_err(|error| serialization_failure(&error))
}

/// 列出全部人设。
pub async fn list_personas(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let personas = agent_api::persona::list_personas(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(personas).map_err(|error| serialization_failure(&error))
}

/// 按 id 读取人设。
pub async fn get_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let persona = agent_api::persona::get_persona(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(persona).map_err(|error| serialization_failure(&error))
}

/// 更新人设。
pub async fn update_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let body: UpdatePersonaParams = struct_param(params)?;
    let persona = agent_api::persona::update_persona(state, id, body)
        .await
        .map_err(internal)?;
    serde_json::to_value(persona).map_err(|error| serialization_failure(&error))
}

/// 删除人设。
pub async fn delete_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::persona::delete_persona(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 解析应对消息使用的人设。
pub async fn resolve_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let resolved = agent_api::persona::resolve_persona(
        state,
        required_str(params, "message")?,
        optional_str(params, "project_path")?,
        optional_str(params, "active_persona_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(resolved).map_err(|error| serialization_failure(&error))
}

/// 关联记忆到人设。
pub async fn link_memory_to_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::persona::link_memory_to_persona(
        state,
        required_str(params, "persona_id")?,
        required_str(params, "memory_id")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 解除记忆与人设的关联。
pub async fn unlink_memory_from_persona(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    agent_api::persona::unlink_memory_from_persona(
        state,
        required_str(params, "persona_id")?,
        required_str(params, "memory_id")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 列出人设关联的记忆。
pub async fn get_persona_memories(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let memories =
        agent_api::persona::get_persona_memories(state, required_str(params, "persona_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(memories).map_err(|error| serialization_failure(&error))
}

/// 绑定人设到项目。
pub async fn bind_persona_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::persona::bind_persona_project(
        state,
        required_str(params, "persona_id")?,
        required_str(params, "project_path")?,
        optional_bool(params, "auto_select")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 解除人设与项目的绑定。
pub async fn unbind_persona_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::persona::unbind_persona_project(
        state,
        required_str(params, "persona_id")?,
        required_str(params, "project_path")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}
