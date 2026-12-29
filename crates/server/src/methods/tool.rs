use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use agent_protocol::params::RespondToolApprovalParams;
use serde_json::Value;

use super::params::{
    internal, parse, required_bool, required_str, serialization_failure,
};

pub async fn list_tools(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let tools = agent_api::tool::list_tools(state).await.map_err(internal)?;
    serde_json::to_value(tools).map_err(|error| serialization_failure(&error))
}

pub async fn toggle_tool(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::tool::toggle_tool(
        state,
        required_str(params, "name")?,
        required_bool(params, "enabled")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn reset_tools(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let tools = agent_api::tool::reset_tools(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(tools).map_err(|error| serialization_failure(&error))
}

pub async fn list_shell_processes(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let processes = agent_api::tool::list_shell_processes(state).map_err(internal)?;
    serde_json::to_value(processes).map_err(|error| serialization_failure(&error))
}

pub async fn kill_shell_process(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let killed = agent_api::tool::kill_shell_process(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(serde_json::json!({ "killed": killed }))
}

pub async fn respond_tool_approval(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: RespondToolApprovalParams = parse(params)?;
    agent_api::tool::respond_tool_approval(state, params.id, params.approved)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}
