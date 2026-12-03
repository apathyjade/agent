//! `workflow.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, required_str, serialization_failure};

/// 列出工作流定义。
pub async fn list_workflows(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let workflows = agent_api::workflow::list_workflows(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(workflows).map_err(|error| serialization_failure(&error))
}

/// 运行一个工作流。
pub async fn run_workflow(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let summary = agent_api::workflow::run_workflow(state, required_str(params, "name")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(summary).map_err(|error| serialization_failure(&error))
}

/// 列出工作流执行记录。
pub async fn list_workflow_runs(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let runs = agent_api::workflow::list_workflow_runs(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(runs).map_err(|error| serialization_failure(&error))
}

/// 暂停工作流调度。
pub async fn pause_workflow_schedule(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::workflow::pause_workflow_schedule(state, required_str(params, "name")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 恢复工作流调度。
pub async fn resume_workflow_schedule(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::workflow::resume_workflow_schedule(state, required_str(params, "name")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取工作流执行详情。
pub async fn get_workflow_run_detail(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let record = agent_api::workflow::get_workflow_run_detail(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(record).map_err(|error| serialization_failure(&error))
}

/// 设置工作流变量。
pub async fn set_workflow_var(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::workflow::set_workflow_var(
        state,
        required_str(params, "key")?,
        required_str(params, "value")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 删除工作流变量。
pub async fn delete_workflow_var(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::workflow::delete_workflow_var(state, required_str(params, "key")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 列出工作流变量。
pub async fn list_workflow_vars(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let vars = agent_api::workflow::list_workflow_vars(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(vars).map_err(|error| serialization_failure(&error))
}

/// 设置工作流密钥（不回传值）。
pub async fn set_workflow_secret(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::workflow::set_workflow_secret(
        state,
        required_str(params, "key")?,
        required_str(params, "value")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 删除工作流密钥。
pub async fn delete_workflow_secret(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::workflow::delete_workflow_secret(state, required_str(params, "key")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 列出工作流密钥 key。
pub async fn list_workflow_secrets(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let keys = agent_api::workflow::list_workflow_secrets(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(keys).map_err(|error| serialization_failure(&error))
}

/// AI 生成工作流。
pub async fn generate_workflow(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let result =
        agent_api::workflow::generate_workflow(state, required_str(params, "description")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}
