//! `tool.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, required_bool, required_str, serialization_failure};

/// 列出所有已注册工具。
pub async fn list_tools(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let tools = agent_api::tool::list_tools(state).await.map_err(internal)?;
    serde_json::to_value(tools).map_err(|error| serialization_failure(&error))
}

/// 启用或禁用某个工具。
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

/// 把内置工具恢复到出厂启用状态。
pub async fn reset_tools(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let tools = agent_api::tool::reset_tools(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(tools).map_err(|error| serialization_failure(&error))
}

/// 列出后台 shell 进程。
pub async fn list_shell_processes(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let processes = agent_api::tool::list_shell_processes(state).map_err(internal)?;
    serde_json::to_value(processes).map_err(|error| serialization_failure(&error))
}

/// 结束一个后台 shell 进程。
pub async fn kill_shell_process(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let killed = agent_api::tool::kill_shell_process(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(serde_json::json!({ "killed": killed }))
}

/// 回复一次工具审批请求。
pub async fn respond_tool_approval(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::tool::respond_tool_approval(
        state,
        required_str(params, "id")?,
        required_bool(params, "approved")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}
