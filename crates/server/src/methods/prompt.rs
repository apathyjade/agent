//! `prompt.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde_json::Value;

use super::params::{internal, invalid_params, required_str, serialization_failure};

/// 新建提示词模板。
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

/// 列出提示词模板。
pub async fn list_system_prompts(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let prompts = agent_api::prompt::list_system_prompts(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(prompts).map_err(|error| serialization_failure(&error))
}

/// 删除提示词模板。
pub async fn delete_system_prompt(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::prompt::delete_system_prompt(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 设为唯一默认提示词模板。
pub async fn set_default_system_prompt(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    agent_api::prompt::set_default_system_prompt(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取默认提示词模板。
pub async fn get_default_system_prompt(
    state: &AppState,
    _params: &Value,
) -> Result<Value, RpcError> {
    let prompt = agent_api::prompt::get_default_system_prompt(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(prompt).map_err(|error| serialization_failure(&error))
}

/// 列出全部提示词及生效正文。
pub async fn list_prompt_catalog(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let items = agent_api::prompt_registry::list_catalog(state);
    serde_json::to_value(items).map_err(|error| serialization_failure(&error))
}

/// 写入一层提示词覆盖。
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

/// 删除单条提示词覆盖。
pub async fn reset_prompt_override(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let scope = parse_scope(params)?;
    let removed =
        agent_api::prompt_registry::reset_override(state, &required_str(params, "id")?, scope)
            .map_err(prompt_failure)?;
    Ok(serde_json::json!({ "removed": removed }))
}

/// 清空一层的全部提示词覆盖。
pub async fn reset_all_prompt_overrides(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let scope = parse_scope(params)?;
    let removed =
        agent_api::prompt_registry::reset_all_overrides(state, scope).map_err(prompt_failure)?;
    Ok(serde_json::json!({ "removed": removed }))
}

/// 解析 `scope` 参数（`global` / `project`）。
fn parse_scope(params: &Value) -> Result<agent_core::prompts::OverrideScope, RpcError> {
    agent_core::prompts::OverrideScope::parse(&required_str(params, "scope")?)
        .ok_or_else(|| invalid_params("scope"))
}

/// 提示词错误一律按参数错误返回：调用方给错 id 或空正文。
fn prompt_failure(error: agent_core::prompts::PromptError) -> RpcError {
    RpcError::new(codes::INVALID_PARAMS, error.to_string())
}
