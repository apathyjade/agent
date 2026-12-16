//! `project.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, optional_u32, required_str, serialization_failure};

/// 列出全部项目。
pub async fn list_projects(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let projects = agent_api::project::list_projects(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(projects).map_err(|error| serialization_failure(&error))
}

/// 新建项目。
pub async fn create_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project = agent_api::project::create_project(
        state,
        required_str(params, "name")?,
        required_str(params, "path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(project).map_err(|error| serialization_failure(&error))
}

/// 列出项目目录文件。
pub async fn list_project_files(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let files = agent_api::project::list_project_files(state, required_str(params, "project_id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(files).map_err(|error| serialization_failure(&error))
}

/// 删除项目。
pub async fn delete_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::project::delete_project(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 列出某项目下的会话。
pub async fn get_project_sessions(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let sessions =
        agent_api::project::get_project_sessions(state, required_str(params, "project_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(sessions).map_err(|error| serialization_failure(&error))
}

/// 列出项目相对 HEAD 的改动文件。
pub async fn get_project_changes(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let changes =
        agent_api::project::get_project_changes(state, required_str(params, "project_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(changes).map_err(|error| serialization_failure(&error))
}

/// 输出项目单文件 diff。
pub async fn get_project_diff(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let diff = agent_api::project::get_project_diff(
        state,
        required_str(params, "project_id")?,
        required_str(params, "path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(diff).map_err(|error| serialization_failure(&error))
}

/// 项目文件树。
pub async fn get_project_tree(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let tree = agent_api::project::get_project_tree(
        state,
        required_str(params, "project_id")?,
        optional_u32(params, "max_depth")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(tree).map_err(|error| serialization_failure(&error))
}

/// 按子串搜索项目文件。
pub async fn search_project_files(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let limit = optional_u32(params, "limit")?.map(|value| value as usize);
    let matches = agent_api::project::search_project_files(
        state,
        required_str(params, "project_id")?,
        required_str(params, "query")?,
        limit,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(matches).map_err(|error| serialization_failure(&error))
}

/// 读取项目单文件内容。
pub async fn read_project_file(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let content = agent_api::project::read_project_file(
        state,
        required_str(params, "project_id")?,
        required_str(params, "path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(content).map_err(|error| serialization_failure(&error))
}

/// 读取项目单文件旧/新全文对。
pub async fn get_project_file_pair(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let pair = agent_api::project::get_project_file_pair(
        state,
        required_str(params, "project_id")?,
        required_str(params, "path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(pair).map_err(|error| serialization_failure(&error))
}

/// 查询项目 Git 概览。
pub async fn project_git_status(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let status = agent_api::project::project_git_status(state, &project_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(status).map_err(|error| serialization_failure(&error))
}

/// 初始化项目 Git 仓库。
pub async fn project_git_init(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let status = agent_api::project::init_project_git(state, &project_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(status).map_err(|error| serialization_failure(&error))
}

/// 列出项目分支。
pub async fn project_git_branches(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let branches = agent_api::project::project_git_branches(state, &project_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(branches).map_err(|error| serialization_failure(&error))
}

/// 读取项目提交历史。
pub async fn project_git_log(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let limit = optional_u32(params, "limit")?.map(|value| value as usize);
    let commits = agent_api::project::project_git_log(state, &project_id, limit)
        .await
        .map_err(internal)?;
    serde_json::to_value(commits).map_err(|error| serialization_failure(&error))
}

/// 提交项目工作区改动。
pub async fn project_git_commit(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let message = required_str(params, "message")?;
    let sha = agent_api::project::project_git_commit(state, &project_id, message)
        .await
        .map_err(internal)?;
    serde_json::to_value(sha).map_err(|error| serialization_failure(&error))
}

/// 创建项目分支。
pub async fn project_git_branch_create(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let name = required_str(params, "name")?;
    agent_api::project::project_git_create_branch(state, &project_id, name)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 切换项目分支。
pub async fn project_git_branch_switch(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let name = required_str(params, "name")?;
    agent_api::project::project_git_switch_branch(state, &project_id, name)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 删除项目分支。
pub async fn project_git_branch_delete(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let name = required_str(params, "name")?;
    agent_api::project::project_git_delete_branch(state, &project_id, name)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 拉取项目远端更新。
pub async fn project_git_pull(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let output = agent_api::project::project_git_pull(state, &project_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(output).map_err(|error| serialization_failure(&error))
}

/// 推送项目本地提交到远端。
pub async fn project_git_push(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let project_id = required_str(params, "project_id")?;
    let output = agent_api::project::project_git_push(state, &project_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(output).map_err(|error| serialization_failure(&error))
}
