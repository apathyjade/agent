//! `agents.*` 方法：agent 目录的查询与管理。

use agent_api::agents::SaveAgentInput;
use agent_api::state::AppState;
use agent_core::error::AppError;
use agent_features::agents::document::AgentFields;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde_json::Value;

use super::params::{
    internal, invalid_params, optional_str, required_str, serialization_failure,
};

fn map_error(error: AppError) -> RpcError {
    match error {
        AppError::InvalidInput(_) | AppError::NotFound(_) => {
            RpcError::new(codes::INVALID_PARAMS, error.to_string())
        }
        other => internal(other),
    }
}

fn serialize<T: serde::Serialize>(value: &T) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|error| serialization_failure(&error))
}

fn fields_param(params: &Value, key: &str) -> Result<Option<AgentFields>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => serde_json::from_value::<AgentFields>(value.clone())
            .map(Some)
            .map_err(|_| invalid_params(key)),
    }
}

/// 列出当前生效的 agent 定义（内置 + 全局 + 项目）。
pub async fn list_agents(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let agents = agent_api::agents::list_agents(state);
    serialize(&agents)
}

/// 读取单个 agent 定义的完整信息与磁盘原文。
pub async fn get_agent(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let detail = agent_api::agents::get_agent(state, &id).map_err(map_error)?;
    serialize(&detail)
}

/// 保存 agent 定义（表单字段或源码原文）。
pub async fn save_agent(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let source = required_str(params, "source")?;
    let id = required_str(params, "id")?;
    let original_id = optional_str(params, "original_id")?;
    let mode = required_str(params, "mode")?;
    let fields = fields_param(params, "fields")?;
    let raw = optional_str(params, "raw")?;
    let input = SaveAgentInput {
        source,
        id,
        original_id,
        mode,
        fields,
        raw,
    };
    let detail = agent_api::agents::save_agent(state, input).map_err(map_error)?;
    serialize(&detail)
}

/// 删除指定来源的 agent 定义。
pub async fn delete_agent(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let source = required_str(params, "source")?;
    let id = required_str(params, "id")?;
    let removed = agent_api::agents::delete_agent(state, &source, &id).map_err(map_error)?;
    Ok(serde_json::json!({ "removed": removed }))
}

/// 把表单字段渲染为 Markdown 原文（无副作用）。
pub async fn render_agent(_state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let fields = fields_param(params, "fields")?.ok_or_else(|| invalid_params("fields"))?;
    let raw = agent_api::agents::render_agent(&fields).map_err(map_error)?;
    Ok(serde_json::json!({ "raw": raw }))
}

/// 把 Markdown 原文解析为表单字段（无副作用）。
pub async fn parse_agent(_state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let raw = required_str(params, "raw")?;
    let fields = agent_api::agents::parse_agent_fields(&raw).map_err(map_error)?;
    serialize(&serde_json::json!({ "fields": fields }))
}
