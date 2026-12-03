//! `prompt.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, required_str, serialization_failure};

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
