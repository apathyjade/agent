//! agent 目录的查询与管理：列表展示来源与状态，支持按来源新建、更新、改名与删除定义。

use std::path::PathBuf;

use serde::Serialize;

use agent_core::error::AppError;
use agent_engine::agents_catalog::agent_def::{
    AgentCatalog, AgentSource, ModelSpec, PermissionRule,
};
use agent_features::agents::document::{self, AgentFields};
use agent_features::agents::store;

use crate::state::AppState;

/// 单个 agent 的展示信息。
#[derive(Debug, Clone, Serialize)]
pub struct AgentSummary {
    /// 稳定 id（子路径形态，如 `team/reviewer`）。
    pub id: String,
    /// 面向模型与用户的一句话说明。
    pub description: String,
    /// 运行模式：`primary` / `subagent` / `all`。
    pub mode: String,
    /// 定义来源：`builtin` / `global` / `project`。
    pub source: String,
    /// 项目定义的绝对路径；仅 `source = project` 时有值。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// 模型覆盖（`provider/model`）；未覆盖时为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// 是否隐藏（隐藏项不进入子代理可见列表）。
    pub hidden: bool,
    /// 是否被显式禁用。
    pub disabled: bool,
    /// 绑定的技能 id 列表（始终序列化为数组）。
    pub skills: Vec<String>,
    /// 绑定的 MCP server 列表（始终序列化为数组）。
    pub mcp_servers: Vec<String>,
}

/// 把目录投影成按 id 升序的展示列表。
pub fn summarize(catalog: &AgentCatalog) -> Vec<AgentSummary> {
    catalog
        .entries()
        .into_iter()
        .map(|agent| {
            let def = &agent.def;
            let (source, path) = match &def.source {
                AgentSource::Builtin => ("builtin".to_string(), None),
                AgentSource::Global => ("global".to_string(), None),
                AgentSource::Project(dir) => (
                    "project".to_string(),
                    Some(dir.display().to_string()),
                ),
            };
            AgentSummary {
                id: def.id.clone(),
                description: def.description.clone(),
                mode: def.mode.as_str().to_string(),
                source,
                path,
                model: def
                    .model
                    .as_ref()
                    .map(|spec| format!("{}/{}", spec.provider, spec.model)),
                hidden: def.hidden,
                disabled: def.disabled,
                skills: def.skills.clone().unwrap_or_default(),
                mcp_servers: def.mcp_servers.clone().unwrap_or_default(),
            }
        })
        .collect()
}

/// 列出当前生效的全部 agent 定义。
pub fn list_agents(state: &AppState) -> Vec<AgentSummary> {
    match state.agents.read() {
        Ok(catalog) => summarize(&catalog),
        Err(_) => Vec::new(),
    }
}

/// 管理抽屉的完整信息：结构化字段 + 来源 + 原始 Markdown。
#[derive(Debug, Clone, Serialize)]
pub struct AgentDetail {
    pub id: String,
    pub description: String,
    pub mode: String,
    pub model: Option<ModelSpec>,
    pub tools: Vec<String>,
    pub skills: Vec<String>,
    pub mcp_servers: Vec<String>,
    pub permissions: Vec<PermissionRule>,
    pub steps: Option<usize>,
    pub hidden: bool,
    pub color: Option<String>,
    pub disabled: bool,
    pub system: String,
    /// 定义来源：`builtin` / `global` / `project`。
    pub source: String,
    /// 可写来源定义文件的绝对路径；内置项为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// 是否可编辑（内置项只读）。
    pub editable: bool,
    /// 当前磁盘原文；内置项为字段渲染结果。
    pub raw: String,
}

/// 保存 agent 定义的输入。
#[derive(Debug, Clone)]
pub struct SaveAgentInput {
    /// 目标来源：`global` 或 `project`。
    pub source: String,
    /// 目标 id（相对路径，不含 `.md`）。
    pub id: String,
    /// 原名：`None` 表示新建；与 `id` 相同为更新；不同为同来源改名。
    pub original_id: Option<String>,
    /// 保存模式：`fields` 或 `raw`。
    pub mode: String,
    pub fields: Option<AgentFields>,
    pub raw: Option<String>,
}

fn invalid(error: String) -> AppError {
    AppError::InvalidInput(error)
}

/// 可写来源对应的目录根。
fn root_for(state: &AppState, source: &str) -> Result<PathBuf, AppError> {
    match source {
        "global" => Ok(state.agents_global_root.clone()),
        "project" => Ok(state.agents_project_root.clone()),
        other => Err(invalid(format!(
            "source must be `global` or `project`, got `{other}`"
        ))),
    }
}

/// 读取单个 agent 的完整信息（当前生效目录中的那一条）。
pub fn get_agent(state: &AppState, id: &str) -> Result<AgentDetail, AppError> {
    let def = {
        let guard = state
            .agents
            .read()
            .map_err(|_| AppError::Execution("agent catalog lock is poisoned".to_string()))?;
        guard.get(id).map(|agent| agent.def.clone())
    };
    let def = def.ok_or_else(|| AppError::NotFound(format!("agent not found: {id}")))?;

    let (source, root) = match &def.source {
        AgentSource::Builtin => ("builtin", None),
        AgentSource::Global => ("global", Some(state.agents_global_root.as_path())),
        AgentSource::Project(_) => ("project", Some(state.agents_project_root.as_path())),
    };
    let editable = root.is_some();
    let fields = document::fields_from_def(&def);
    let path = match root {
        Some(root) => Some(
            store::agent_file_path(root, &def.id)
                .map_err(invalid)?
                .display()
                .to_string(),
        ),
        None => None,
    };
    let raw = match root {
        Some(root) => store::read_agent_file(root, &def.id).map_err(invalid)?,
        None => document::render_markdown(&fields).map_err(invalid)?,
    };

    Ok(AgentDetail {
        id: def.id,
        description: fields.description,
        mode: fields.mode.as_str().to_string(),
        model: fields.model,
        tools: fields.tools,
        skills: fields.skills,
        mcp_servers: fields.mcp_servers,
        permissions: fields.permissions,
        steps: fields.steps,
        hidden: fields.hidden,
        color: fields.color,
        disabled: fields.disabled,
        system: fields.system,
        source: source.to_string(),
        path,
        editable,
        raw,
    })
}

/// 保存 agent 定义：按模式渲染或校验原文，写盘后重载目录并返回最新详情。
pub fn save_agent(state: &AppState, input: SaveAgentInput) -> Result<AgentDetail, AppError> {
    let root = root_for(state, &input.source)?;
    let target_path = store::agent_file_path(&root, &input.id).map_err(invalid)?;

    let raw_to_write = match input.mode.as_str() {
        "fields" => {
            let fields = input
                .fields
                .as_ref()
                .ok_or_else(|| invalid("fields is required when mode is `fields`".to_string()))?;
            let raw = document::render_markdown(fields).map_err(invalid)?;
            // 往返自检：渲染结果必须能被解析，避免写出不可读的定义。
            document::parse_markdown(&raw).map_err(invalid)?;
            raw
        }
        "raw" => {
            let raw = input
                .raw
                .as_ref()
                .ok_or_else(|| invalid("raw is required when mode is `raw`".to_string()))?;
            document::validate_raw_for_id(raw, &input.id).map_err(invalid)?;
            raw.clone()
        }
        other => {
            return Err(invalid(format!(
                "mode must be `fields` or `raw`, got `{other}`"
            )));
        }
    };

    match input.original_id.as_deref() {
        None => {
            if target_path.exists() {
                return Err(invalid(format!("agent already exists: {}", input.id)));
            }
            store::write_agent_file(&root, &input.id, &raw_to_write).map_err(invalid)?;
        }
        Some(original_id) if original_id == input.id => {
            let original_path = store::agent_file_path(&root, original_id).map_err(invalid)?;
            if !original_path.exists() {
                return Err(invalid(format!("agent does not exist: {original_id}")));
            }
            store::write_agent_file(&root, original_id, &raw_to_write).map_err(invalid)?;
        }
        Some(original_id) => {
            let original_path = store::agent_file_path(&root, original_id).map_err(invalid)?;
            if !original_path.exists() {
                return Err(invalid(format!("agent does not exist: {original_id}")));
            }
            if target_path.exists() {
                return Err(invalid(format!("agent already exists: {}", input.id)));
            }
            store::write_agent_file(&root, &input.id, &raw_to_write).map_err(invalid)?;
            if let Err(error) = store::delete_agent_file(&root, original_id) {
                // 新文件已写入但旧文件删除失败：回滚新文件，保持目录一致。
                let _ = store::delete_agent_file(&root, &input.id);
                return Err(invalid(format!(
                    "cannot remove old agent `{original_id}`: {error}"
                )));
            }
        }
    }

    state.reload_agents();
    get_agent(state, &input.id)
}

/// 删除指定来源的 agent 定义文件；存在并被删除返回 `true`。
pub fn delete_agent(state: &AppState, source: &str, id: &str) -> Result<bool, AppError> {
    let root = root_for(state, source)?;
    store::agent_file_path(&root, id).map_err(invalid)?;
    let removed = store::delete_agent_file(&root, id).map_err(invalid)?;
    if removed {
        state.reload_agents();
    }
    Ok(removed)
}

/// 将表单字段渲染为 Markdown 原文（无副作用）。
pub fn render_agent(fields: &AgentFields) -> Result<String, AppError> {
    document::render_markdown(fields).map_err(invalid)
}

/// 解析 Markdown 原文为表单字段（无副作用）。
pub fn parse_agent_fields(raw: &str) -> Result<AgentFields, AppError> {
    document::parse_markdown(raw).map_err(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_engine::agents_catalog::agent_def::AgentDef;

    fn def(id: &str, skills: Option<Vec<String>>, mcp: Option<Vec<String>>) -> AgentDef {
        AgentDef {
            id: id.to_string(),
            description: "desc".to_string(),
            mode: agent_engine::agents_catalog::agent_def::AgentMode::Subagent,
            model: None,
            system: String::new(),
            tools: None,
            skills,
            mcp_servers: mcp,
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Builtin,
            disabled: false,
        }
    }

    #[test]
    fn summarize_always_serializes_skill_and_mcp_arrays() {
        let catalog = AgentCatalog::from_defs(vec![
            def("empty", None, None),
            def(
                "bound",
                Some(vec!["review".to_string()]),
                Some(vec!["fs".to_string()]),
            ),
        ]);
        let list = summarize(&catalog);
        let empty = list.iter().find(|a| a.id == "empty").unwrap();
        assert!(empty.skills.is_empty());
        assert!(empty.mcp_servers.is_empty());

        let bound = list.iter().find(|a| a.id == "bound").unwrap();
        assert_eq!(bound.skills, vec!["review".to_string()]);
        assert_eq!(bound.mcp_servers, vec!["fs".to_string()]);

        let json = serde_json::to_value(empty).unwrap();
        assert!(json["skills"].is_array());
        assert!(json["mcp_servers"].is_array());
    }
}
