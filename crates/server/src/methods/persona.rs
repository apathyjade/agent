use agent_api::state::AppState;
use agent_features::persona::{CreatePersonaParams, UpdatePersonaParams};
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, invalid_params, optional_bool, optional_str, required_str, serialization_failure,
};

fn struct_param<T: serde::de::DeserializeOwned>(params: &Value) -> Result<T, RpcError> {
    params
        .get("params")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid_params("params"))
}

pub async fn create_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let body: CreatePersonaParams = struct_param(params)?;
    let persona = agent_api::persona::create_persona(state, body)
        .await
        .map_err(internal)?;
    serde_json::to_value(persona).map_err(|error| serialization_failure(&error))
}

pub async fn list_personas(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let personas = agent_api::persona::list_personas(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(personas).map_err(|error| serialization_failure(&error))
}

pub async fn get_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let persona = agent_api::persona::get_persona(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(persona).map_err(|error| serialization_failure(&error))
}

pub async fn update_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let body: UpdatePersonaParams = struct_param(params)?;
    let persona = agent_api::persona::update_persona(state, id, body)
        .await
        .map_err(internal)?;
    serde_json::to_value(persona).map_err(|error| serialization_failure(&error))
}

pub async fn delete_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::persona::delete_persona(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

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

pub async fn list_persona_projects(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let bindings = agent_api::persona::list_persona_project_bindings(
        state,
        required_str(params, "persona_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(bindings).map_err(|error| serialization_failure(&error))
}
