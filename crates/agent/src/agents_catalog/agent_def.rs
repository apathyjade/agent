//! 运行时可配置的 agent 定义与目录。
//!
//! 内置 [`AgentProfile`](crate::agents_catalog::profile::AgentProfile) 只作为种子；
//! 运行时以本模块的 owned 类型与 [`AgentCatalog`] 为唯一查询入口，支持从
//! Markdown 文件加载并覆盖内置项。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agents_catalog::profile::BUILTIN_PROFILES;

/// agent 的接入方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    /// 只能作为会话主 agent。
    Primary,
    /// 只能被子代理工具启动。
    Subagent,
    /// 两者皆可。
    All,
}

/// 权限规则的效果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

impl AgentMode {
    /// 稳定的对外字符串（与 frontmatter 的取值一致）。
    pub fn as_str(self) -> &'static str {
        match self {
            AgentMode::Primary => "primary",
            AgentMode::Subagent => "subagent",
            AgentMode::All => "all",
        }
    }
}

/// agent 定义的来源。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AgentSource {
    #[default]
    Builtin,
    Global,
    Project(PathBuf),
}

/// 模型覆盖。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSpec {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub variant: Option<String>,
}

/// agent 声明的默认执行策略（frontmatter `execution:`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AgentExecutionSpec {
    /// 合成意图 id；缺省为 `subagent.<agent_id>`。
    #[serde(default)]
    pub intent_id: Option<String>,
    /// 合成意图名称；缺省为 `agent_id`。
    #[serde(default)]
    pub name: Option<String>,
    /// 注入意图上下文的执行指令（缺省为 `def.description`）。
    #[serde(default)]
    pub instruction: Option<String>,
    /// 意图侧额外工具收窄（只与 `def.tools` 取交集，不能放宽）。
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    /// 轮次上限覆盖；缺省用 `def.steps`，再缺省用 harness 预算。
    #[serde(default)]
    pub max_iterations: Option<usize>,
}

/// 一条权限规则；`action`/`resource` 支持 `*` 与简单 glob。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub action: String,
    pub resource: String,
    pub effect: Effect,
}

/// 一个 agent 的完整定义。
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
    /// 子代理执行策略声明；`None` 表示走缺省策略。
    #[serde(default)]
    pub execution: Option<AgentExecutionSpec>,
}

/// 执行期使用的已解析 agent。
#[derive(Debug, Clone)]
pub struct ResolvedAgent {
    pub def: AgentDef,
}

/// agent 目录：id → 已解析定义。
#[derive(Debug, Default, Clone)]
pub struct AgentCatalog {
    agents: BTreeMap<String, ResolvedAgent>,
}

impl AgentCatalog {
    /// 按顺序合并定义；同一 id 后到覆盖先到。
    pub fn from_defs(defs: Vec<AgentDef>) -> Self {
        let mut agents = BTreeMap::new();
        for def in defs {
            agents.insert(def.id.clone(), ResolvedAgent { def });
        }
        Self { agents }
    }

    /// 按 id 查找；大小写不敏感。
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

    /// 可被模型启动的子代理：排除 `primary`、`hidden`、`disabled`。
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

    /// 全部已解析定义，按 id 升序（`BTreeMap` 天然有序）。
    pub fn entries(&self) -> Vec<&ResolvedAgent> {
        self.agents.values().collect()
    }

    /// 内置角色转成的种子定义；文件定义可按同 id 覆盖。
    pub fn builtin_seeds() -> Vec<AgentDef> {
        let catalog = agent_core::prompts::builtin_catalog();
        BUILTIN_PROFILES
            .iter()
            .map(|profile| {
                let tools = if profile.tools.is_empty() {
                    None
                } else {
                    Some(profile.tools.iter().map(|name| (*name).to_string()).collect())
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
                    permissions: Vec::new(),
                    steps: None,
                    hidden: false,
                    color: None,
                    source: AgentSource::Builtin,
                    disabled: false,
                    execution: None,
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
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Builtin,
            disabled: false,
            execution: None,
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
    fn execution_spec_defaults_to_empty() {
        let spec = AgentExecutionSpec::default();
        assert!(spec.intent_id.is_none());
        assert!(spec.name.is_none());
        assert!(spec.instruction.is_none());
        assert!(spec.tools.is_none());
        assert!(spec.max_iterations.is_none());
    }

    #[test]
    fn execution_spec_parses_from_yaml() {
        let spec: AgentExecutionSpec = serde_yaml::from_str(
            "intent_id: custom.review\nname: 代码审查\ninstruction: 只读审查\ntools: [read, grep]\nmax_iterations: 4",
        )
        .expect("parse execution spec");
        assert_eq!(spec.intent_id.as_deref(), Some("custom.review"));
        assert_eq!(spec.name.as_deref(), Some("代码审查"));
        assert_eq!(spec.instruction.as_deref(), Some("只读审查"));
        assert_eq!(
            spec.tools,
            Some(vec!["read".to_string(), "grep".to_string()])
        );
        assert_eq!(spec.max_iterations, Some(4));
    }

    #[test]
    fn builtin_seeds_have_no_execution_override() {
        for def in AgentCatalog::builtin_seeds() {
            assert!(
                def.execution.is_none(),
                "builtin {} should not declare execution",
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
