use std::path::PathBuf;

use serde::Serialize;

use agent_core::error::AppError;
use agent_engine::agents_catalog::agent_def::{
    AgentCatalog, AgentSource, ModelSpec, PermissionRule,
};
use agent_features::agents::document::{self, AgentFields};
use agent_features::agents::store;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct AgentSummary {
    pub id: String,
    pub description: String,
    pub mode: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub hidden: bool,
    pub disabled: bool,
    pub skills: Vec<String>,
    pub mcp_servers: Vec<String>,
}

pub fn summarize(catalog: &AgentCatalog) -> Vec<AgentSummary> {
    catalog
        .entries()
        .into_iter()
        .map(|agent| {
            let def = &agent.def;
            let (source, path) = match &def.source {
                AgentSource::Builtin => ("builtin".to_string(), None),
                AgentSource::Global => ("global".to_string(), None),
                AgentSource::Project(dir) => {
                    ("project".to_string(), Some(dir.display().to_string()))
                }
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

pub fn list_agents(state: &AppState) -> Vec<AgentSummary> {
    match state.agents.read() {
        Ok(catalog) => summarize(&catalog),
        Err(_) => Vec::new(),
    }
}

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
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub editable: bool,
    pub raw: String,
}

#[derive(Debug, Clone)]
pub struct SaveAgentInput {
    pub source: String,
    pub id: String,
    pub original_id: Option<String>,
    pub mode: String,
    pub fields: Option<AgentFields>,
    pub raw: Option<String>,
}

fn invalid(error: String) -> AppError {
    AppError::InvalidInput(error)
}

fn root_for(state: &AppState, source: &str) -> Result<PathBuf, AppError> {
    match source {
        "global" => Ok(state.agents_global_root.clone()),
        "project" => Ok(state.agents_project_root.clone()),
        other => Err(invalid(format!(
            "source must be `global` or `project`, got `{other}`"
        ))),
    }
}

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

pub fn delete_agent(state: &AppState, source: &str, id: &str) -> Result<bool, AppError> {
    let root = root_for(state, source)?;
    store::agent_file_path(&root, id).map_err(invalid)?;
    let removed = store::delete_agent_file(&root, id).map_err(invalid)?;
    if removed {
        state.reload_agents();
    }
    Ok(removed)
}

pub fn render_agent(fields: &AgentFields) -> Result<String, AppError> {
    document::render_markdown(fields).map_err(invalid)
}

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
