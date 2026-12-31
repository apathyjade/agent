use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, required_str, serialization_failure};

pub async fn scan_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let result = agent_api::project_env::scan_project(state, required_str(params, "path")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}

pub async fn add_bound_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let bound = agent_api::project_env::add_bound_project(state, required_str(params, "path")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(bound).map_err(|error| serialization_failure(&error))
}

pub async fn list_bound_projects(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let bound = agent_api::project_env::list_bound_projects(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(bound).map_err(|error| serialization_failure(&error))
}

pub async fn remove_bound_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::project_env::remove_bound_project(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn sync_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let result = agent_api::project_env::sync_project(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}

pub async fn write_runtime_version_file(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let result =
        agent_api::project_env::write_runtime_version_file(state, required_str(params, "path")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}
