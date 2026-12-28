use agent_api::state::AppState;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde_json::Value;

use super::params::{internal, invalid_params, required_str, serialization_failure};

pub async fn create_system_prompt(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let prompt = agent_api::prompt::create_system_prompt(
        state,
        required_str(params, "name")?,
        required_str(params, "content")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(prompt).map_err(|error| serialization_failure(&error))
}

pub async fn list_system_prompts(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let prompts = agent_api::prompt::list_system_prompts(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(prompts).map_err(|error| serialization_failure(&error))
}

pub async fn delete_system_prompt(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::prompt::delete_system_prompt(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn set_default_system_prompt(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    agent_api::prompt::set_default_system_prompt(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn get_default_system_prompt(
    state: &AppState,
    _params: &Value,
) -> Result<Value, RpcError> {
    let prompt = agent_api::prompt::get_default_system_prompt(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(prompt).map_err(|error| serialization_failure(&error))
}

pub async fn list_prompt_catalog(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let items = agent_api::prompt_registry::list_catalog(state);
    serde_json::to_value(items).map_err(|error| serialization_failure(&error))
}

pub async fn save_prompt_override(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let scope = parse_scope(params)?;
    let path = agent_api::prompt_registry::save_override(
        state,
        &required_str(params, "id")?,
        &required_str(params, "body")?,
        scope,
    )
    .map_err(prompt_failure)?;
    Ok(serde_json::json!({ "path": path.display().to_string() }))
}

pub async fn reset_prompt_override(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let scope = parse_scope(params)?;
    let removed =
        agent_api::prompt_registry::reset_override(state, &required_str(params, "id")?, scope)
            .map_err(prompt_failure)?;
    Ok(serde_json::json!({ "removed": removed }))
}

pub async fn reset_all_prompt_overrides(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let scope = parse_scope(params)?;
    let removed =
        agent_api::prompt_registry::reset_all_overrides(state, scope).map_err(prompt_failure)?;
    Ok(serde_json::json!({ "removed": removed }))
}

fn parse_scope(params: &Value) -> Result<agent_core::prompts::OverrideScope, RpcError> {
    agent_core::prompts::OverrideScope::parse(&required_str(params, "scope")?)
        .ok_or_else(|| invalid_params("scope"))
}

fn prompt_failure(error: agent_core::prompts::PromptError) -> RpcError {
    RpcError::new(codes::INVALID_PARAMS, error.to_string())
}
