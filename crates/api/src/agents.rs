//! agent 目录的只读查询：给设置页展示内置/全局/项目定义的来源与状态。

use serde::Serialize;

use agent_engine::agents_catalog::agent_def::{AgentCatalog, AgentSource};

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
