use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agents_catalog::profile::BUILTIN_PROFILES;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    Primary,
    Subagent,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

impl AgentMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentMode::Primary => "primary",
            AgentMode::Subagent => "subagent",
            AgentMode::All => "all",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AgentSource {
    #[default]
    Builtin,
    Global,
    Project(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSpec {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub variant: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub action: String,
    pub resource: String,
    pub effect: Effect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDef {
    pub id: String,
    pub description: String,
    pub mode: AgentMode,
    #[serde(default)]
    pub model: Option<ModelSpec>,
    pub system: String,
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    #[serde(default)]
    pub skills: Option<Vec<String>>,
    #[serde(default)]
    pub mcp_servers: Option<Vec<String>>,
    #[serde(default)]
    pub permissions: Vec<PermissionRule>,
    #[serde(default)]
    pub steps: Option<usize>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(skip)]
    pub source: AgentSource,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedAgent {
    pub def: AgentDef,
}

#[derive(Debug, Default, Clone)]
pub struct AgentCatalog {
    agents: BTreeMap<String, ResolvedAgent>,
}

impl AgentCatalog {
    pub fn from_defs(defs: Vec<AgentDef>) -> Self {
        let mut agents = BTreeMap::new();
        for def in defs {
            agents.insert(def.id.clone(), ResolvedAgent { def });
        }
        Self { agents }
    }

    pub fn get(&self, id: &str) -> Option<&ResolvedAgent> {
        let id = id.trim();
        if id.is_empty() {
            return None;
        }
        self.agents
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(id))
            .map(|(_, agent)| agent)
    }

    pub fn visible_subagents(&self) -> Vec<(&str, &str)> {
        self.agents
            .values()
            .filter(|agent| {
                !agent.def.hidden
                    && !agent.def.disabled
                    && !matches!(agent.def.mode, AgentMode::Primary)
            })
            .map(|agent| (agent.def.id.as_str(), agent.def.description.as_str()))
            .collect()
    }

    pub fn entries(&self) -> Vec<&ResolvedAgent> {
        self.agents.values().collect()
    }

    pub fn builtin_seeds() -> Vec<AgentDef> {
        let catalog = agent_core::prompts::builtin_catalog();
        BUILTIN_PROFILES
            .iter()
            .map(|profile| {
                let tools = if profile.tools.is_empty() {
                    None
                } else {
                    Some(
                        profile
                            .tools
                            .iter()
                            .map(|name| (*name).to_string())
                            .collect(),
                    )
                };
                AgentDef {
                    id: profile.name.to_string(),
                    description: catalog.get(profile.prompt_id).to_string(),
                    mode: if profile.name == "planner" {
                        AgentMode::Primary
                    } else {
                        AgentMode::Subagent
                    },
                    model: None,
                    system: catalog.get(profile.prompt_id).to_string(),
                    tools,
                    skills: None,
                    mcp_servers: None,
                    permissions: Vec::new(),
                    steps: None,
                    hidden: false,
                    color: None,
                    source: AgentSource::Builtin,
                    disabled: false,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: &str, mode: AgentMode) -> AgentDef {
        AgentDef {
            id: id.to_string(),
            description: format!("{id} description"),
            mode,
            model: None,
            system: String::new(),
            tools: None,
            skills: None,
            mcp_servers: None,
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Builtin,
            disabled: false,
        }
    }

    #[test]
    fn mode_and_effect_use_snake_case() {
        let mode: AgentMode = serde_yaml::from_str("subagent").unwrap();
        assert_eq!(mode, AgentMode::Subagent);
        let effect: Effect = serde_yaml::from_str("ask").unwrap();
        assert_eq!(effect, Effect::Ask);
    }

    #[test]
    fn later_def_overrides_same_id() {
        let catalog = AgentCatalog::from_defs(vec![
            def("reviewer", AgentMode::Primary),
            def("reviewer", AgentMode::Subagent),
        ]);
        assert_eq!(
            catalog.get("reviewer").map(|agent| agent.def.mode),
            Some(AgentMode::Subagent)
        );
    }

    #[test]
    fn visible_subagents_excludes_primary_hidden_disabled() {
        let mut hidden = def("hidden", AgentMode::Subagent);
        hidden.hidden = true;
        let mut disabled = def("off", AgentMode::Subagent);
        disabled.disabled = true;
        let catalog = AgentCatalog::from_defs(vec![
            def("primary", AgentMode::Primary),
            def("worker", AgentMode::Subagent),
            def("both", AgentMode::All),
            hidden,
            disabled,
        ]);
        let ids: Vec<&str> = catalog
            .visible_subagents()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, vec!["both", "worker"]);
    }

    #[test]
    fn builtin_seeds_have_no_skills_or_mcp() {
        for def in AgentCatalog::builtin_seeds() {
            assert!(
                def.skills.is_none(),
                "builtin {} should not declare skills",
                def.id
            );
            assert!(
                def.mcp_servers.is_none(),
                "builtin {} should not declare mcp servers",
                def.id
            );
        }
    }

    #[test]
    fn builtin_seeds_do_not_cap_tool_iterations() {
        for def in AgentCatalog::builtin_seeds() {
            assert!(
                def.steps.is_none(),
                "builtin {} should not cap iterations via steps",
                def.id
            );
        }
    }

    #[test]
    fn builtin_seeds_cover_six_roles() {
        let ids: Vec<String> = AgentCatalog::builtin_seeds()
            .into_iter()
            .map(|def| def.id)
            .collect();
        for role in [
            "planner",
            "explorer",
            "editor",
            "runner",
            "reviewer",
            "researcher",
        ] {
            assert!(ids.iter().any(|id| id == role), "missing builtin {role}");
        }
    }
}
