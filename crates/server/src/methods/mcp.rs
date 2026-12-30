use agent_api::state::AppState;
use agent_core::db::models::McpAuditLogFilter;
use agent_features::mcp::config::EnvValue;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, invalid_params, optional_bool, optional_i64, optional_str, optional_string_array,
    optional_u32, required_bool, required_str, required_string_array, serialization_failure,
};

fn audit_filter(params: &Value) -> Result<McpAuditLogFilter, RpcError> {
    Ok(McpAuditLogFilter {
        server_id: optional_str(params, "server_id")?,
        tool_name: optional_str(params, "tool_name")?,
        conversation_id: optional_str(params, "conversation_id")?,
        since: optional_str(params, "since")?,
        until: optional_str(params, "until")?,
        limit: optional_i64(params, "limit")?,
        offset: optional_i64(params, "offset")?,
    })
}

fn env_entries(params: &Value) -> Result<Vec<EnvValue>, RpcError> {
    match params.get("env") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| invalid_params("env")),
    }
}

fn headers_entries(params: &Value) -> Result<Vec<EnvValue>, RpcError> {
    match params.get("headers") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| invalid_params("headers")),
    }
}

pub async fn list_mcp_connections(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let connections = agent_api::mcp::list_mcp_connections(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(connections).map_err(|error| serialization_failure(&error))
}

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

pub async fn remove_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::remove_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn connect_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::connect_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn disconnect_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::disconnect_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn restart_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::restart_mcp_server(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn get_mcp_server_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let logs = agent_api::mcp::get_mcp_server_logs(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(logs).map_err(|error| serialization_failure(&error))
}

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

pub async fn get_mcp_connection_stats(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let stats = agent_api::mcp::get_mcp_connection_stats(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(stats).map_err(|error| serialization_failure(&error))
}

pub async fn get_mcp_audit_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let filter = audit_filter(params)?;
    let logs = agent_api::mcp::get_mcp_audit_logs(state, filter)
        .await
        .map_err(internal)?;
    serde_json::to_value(logs).map_err(|error| serialization_failure(&error))
}

pub async fn export_mcp_audit_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let filter = audit_filter(params)?;
    let format = optional_str(params, "format")?.unwrap_or_else(|| "json".to_string());
    let content = agent_api::mcp::export_mcp_audit_logs(state, filter, &format)
        .await
        .map_err(internal)?;
    Ok(Value::String(content))
}

pub async fn clear_mcp_audit_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let cleared =
        agent_api::mcp::clear_mcp_audit_logs(state, optional_u32(params, "older_than_days")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(cleared).map_err(|error| serialization_failure(&error))
}

pub async fn update_mcp_env(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let masked = agent_api::mcp::update_mcp_env(
        state,
        required_str(params, "id")?,
        env_entries(params)?,
        optional_string_array(params, "remove")?.unwrap_or_default(),
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(masked).map_err(|error| serialization_failure(&error))
}

pub async fn get_mcp_trust_info(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let info = agent_api::mcp::get_mcp_trust_info(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(info).map_err(|error| serialization_failure(&error))
}

pub async fn trust_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let view = agent_api::mcp::trust_mcp_server(
        state,
        required_str(params, "id")?,
        optional_i64(params, "trust_level")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(view).map_err(|error| serialization_failure(&error))
}

pub async fn revoke_mcp_trust(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::mcp::revoke_mcp_trust(state, required_str(params, "server_hash")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn list_mcp_trusted_servers(
    state: &AppState,
    _params: &Value,
) -> Result<Value, RpcError> {
    let servers = agent_api::mcp::list_mcp_trusted_servers(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(servers).map_err(|error| serialization_failure(&error))
}

pub async fn list_mcp_templates(_state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let templates = agent_api::mcp::list_mcp_templates();
    serde_json::to_value(templates).map_err(|error| serialization_failure(&error))
}

pub async fn parse_mcp_command(_state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let parsed =
        agent_api::mcp::parse_mcp_command(&required_str(params, "input")?).map_err(internal)?;
    serde_json::to_value(parsed).map_err(|error| serialization_failure(&error))
}

pub async fn install_mcp_template(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let view = agent_api::mcp::install_mcp_template(
        state,
        required_str(params, "template_id")?,
        optional_str(params, "name")?,
        env_entries(params)?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(view).map_err(|error| serialization_failure(&error))
}

pub async fn add_mcp_server_from_command(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let view = agent_api::mcp::add_mcp_server_from_command(
        state,
        required_str(params, "input")?,
        optional_str(params, "name")?,
        env_entries(params)?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(view).map_err(|error| serialization_failure(&error))
}

pub async fn search_mcp_market(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let query = optional_str(params, "query")?.unwrap_or_default();
    let source = optional_str(params, "source")?;
    let page = optional_u32(params, "page")?.unwrap_or(1);
    let page_size = optional_u32(params, "page_size")?.unwrap_or(20);
    let result = agent_api::mcp::search_mcp_market(state, query, source, page, page_size)
        .await
        .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}

pub async fn get_mcp_market_detail(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let detail = agent_api::mcp::get_mcp_market_detail(
        state,
        optional_str(params, "source")?.unwrap_or_default(),
        required_str(params, "server_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(detail).map_err(|error| serialization_failure(&error))
}

pub async fn install_mcp_from_market(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let view = agent_api::mcp::install_mcp_from_market(
        state,
        required_str(params, "server_id")?,
        optional_str(params, "name")?,
        env_entries(params)?,
        headers_entries(params)?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(view).map_err(|error| serialization_failure(&error))
}

pub async fn update_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let request: agent_api::mcp::UpdateMcpServerRequest =
        serde_json::from_value(params.clone()).map_err(|_| invalid_params("params"))?;
    let view = agent_api::mcp::update_mcp_server(state, required_str(params, "id")?, request)
        .await
        .map_err(internal)?;
    serde_json::to_value(view).map_err(|error| serialization_failure(&error))
}

pub async fn test_mcp_connection(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let result = agent_api::mcp::test_mcp_connection(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}

pub async fn update_conversation_mcp(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = match optional_str(params, "session_id")? {
        Some(value) if !value.trim().is_empty() => value,
        _ => required_str(params, "conversation_id")?,
    };
    let linked = optional_string_array(params, "linked_mcp_servers")?.unwrap_or_default();
    let result = agent_api::mcp::update_conversation_mcp(state, session_id, linked)
        .await
        .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}
