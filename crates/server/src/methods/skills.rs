//! `skills.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, optional_i64, optional_str, required_bool, required_str, required_string_array,
    serialization_failure,
};

/// 检测 skills 运行环境。
pub async fn get_skills_env(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let status = agent_api::skills::get_skills_env(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(status).map_err(|error| serialization_failure(&error))
}

/// 列出可安装 skills 的目标 agent。
pub async fn list_skill_agents(_state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let agents = agent_api::skills::list_skill_agents();
    serde_json::to_value(agents).map_err(|error| serialization_failure(&error))
}

/// 列出已安装的 skills。
pub async fn list_installed_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let skills = agent_api::skills::list_installed_skills(
        state,
        optional_str(params, "scope")?,
        optional_str(params, "project_path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(skills).map_err(|error| serialization_failure(&error))
}

/// 读取某个 skill 的 SKILL.md 全文。
pub async fn get_skill_content(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let content = agent_api::skills::get_skill_content(
        state,
        required_str(params, "name")?,
        required_str(params, "scope")?,
        optional_str(params, "project_path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(content).map_err(|error| serialization_failure(&error))
}

/// 预览安装来源里可安装的 skills。
pub async fn preview_skill_source(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let preview = agent_api::skills::preview_skill_source(state, required_str(params, "source")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(preview).map_err(|error| serialization_failure(&error))
}

/// 扫描旧版 skills。
pub async fn detect_legacy_skills(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let skills = agent_api::skills::detect_legacy_skills(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(skills).map_err(|error| serialization_failure(&error))
}

/// 迁移旧版 skills。
pub async fn import_legacy_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let result = agent_api::skills::import_legacy_skills(
        state,
        required_string_array(params, "paths")?,
        required_string_array(params, "agents")?,
        required_bool(params, "copy")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}

/// 安装 skills。
pub async fn install_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let summary = agent_api::skills::install_skills(
        state,
        required_str(params, "source")?,
        required_string_array(params, "skills")?,
        required_string_array(params, "agents")?,
        required_str(params, "scope")?,
        optional_str(params, "project_path")?,
        required_bool(params, "copy")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(summary).map_err(|error| serialization_failure(&error))
}

/// 卸载 skill。
pub async fn remove_skill(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let summary = agent_api::skills::remove_skill(
        state,
        required_str(params, "name")?,
        required_str(params, "scope")?,
        optional_str(params, "project_path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(summary).map_err(|error| serialization_failure(&error))
}

/// 检查 skills 更新。
pub async fn check_skill_updates(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let check = agent_api::skills::check_skill_updates(
        state,
        required_str(params, "scope")?,
        optional_str(params, "project_path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(check).map_err(|error| serialization_failure(&error))
}

/// 应用 skills 更新。
pub async fn update_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let summary = agent_api::skills::update_skills(
        state,
        required_str(params, "scope")?,
        optional_str(params, "project_path")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(summary).map_err(|error| serialization_failure(&error))
}

/// 列出市场热门 skills。
pub async fn list_market_top_skills(_state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let skills = agent_api::skills::list_market_top_skills(optional_i64(params, "limit")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(skills).map_err(|error| serialization_failure(&error))
}

/// 搜索市场 skills。
pub async fn search_market_skills(_state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let skills = agent_api::skills::search_market_skills(
        required_str(params, "query")?,
        optional_i64(params, "limit")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(skills).map_err(|error| serialization_failure(&error))
}
