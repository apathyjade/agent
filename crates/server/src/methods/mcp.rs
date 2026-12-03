//! `mcp.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, optional_bool, optional_i64, optional_str, optional_u32, required_bool, required_str,
    required_string_array, serialization_failure,
};

/// 列出所有 MCP 连接。
pub async fn list_mcp_connections(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let connections = agent_api::mcp::list_mcp_connections(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(connections).map_err(|error| serialization_failure(&error))
}

/// 新增 MCP server。
pub async fn add_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let info = agent_api::mcp::add_mcp_server(
        state,
        required_str(params, "name")?,
        required_str(params, "command")?,
        required_string_array(params, "args")?,
        optional_str(params, "runtime")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(info).map_err(|error| serialization_failure(&error))
}

/// 移除 MCP server。
pub async fn remove_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::remove_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 连接 MCP server。
pub async fn connect_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::connect_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 断开 MCP server 连接。
pub async fn disconnect_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::disconnect_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 重启 MCP server。
pub async fn restart_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::restart_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取 MCP server 日志。
pub async fn get_mcp_server_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let logs = agent_api::mcp::get_mcp_server_logs(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(logs).map_err(|error| serialization_failure(&error))
}

/// 更新 MCP 工具配置。
pub async fn update_mcp_tool_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::update_mcp_tool_config(
        state,
        required_str(params, "connection_id")?,
        required_str(params, "tool_name")?,
        required_bool(params, "enabled")?,
        required_str(params, "confirmation")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 更新 MCP 启动策略。
pub async fn update_mcp_startup_policy(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let priority = optional_i64(params, "priority")?
        .map(|value| i32::try_from(value).map_err(|_| super::params::invalid_params("priority")))
        .transpose()?;
    let health_check_interval_ms = optional_i64(params, "health_check_interval_ms")?
        .map(|value| {
            u64::try_from(value)
                .map_err(|_| super::params::invalid_params("health_check_interval_ms"))
        })
        .transpose()?;

    agent_api::mcp::update_mcp_startup_policy(
        state,
        required_str(params, "id")?,
        optional_bool(params, "launch_on_startup")?,
        optional_bool(params, "launch_on_demand")?,
        priority,
        optional_u32(params, "max_retries")?,
        health_check_interval_ms,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取 MCP 连接统计。
pub async fn get_mcp_connection_stats(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let stats = agent_api::mcp::get_mcp_connection_stats(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(stats).map_err(|error| serialization_failure(&error))
}
