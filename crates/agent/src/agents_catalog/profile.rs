use serde::{Deserialize, Serialize};

use agent_core::prompts::ids;

use crate::agents_catalog::WorkerKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConcurrencyClass {
    ReadParallel,
    WriteSerial,
    Exclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelTier {
    Fast,
    Strong,
}

#[derive(Debug, Clone, Copy)]
pub struct AgentProfile {
    pub name: &'static str,
    pub kinds: &'static [WorkerKind],
    pub prompt_id: &'static str,
    pub tools: &'static [&'static str],
    pub output_schema: &'static str,
    pub concurrency: ConcurrencyClass,
    pub review_rubric: &'static [&'static str],
    pub model_tier: ModelTier,
    pub max_rounds: u8,
}

pub const PLANNER: AgentProfile = AgentProfile {
    name: "planner",
    kinds: &[WorkerKind::Thinker],
    prompt_id: ids::ROLE_PLANNER,
    tools: &[],
    output_schema: "plan{steps,edges,rationale}",
    concurrency: ConcurrencyClass::Exclusive,
    review_rubric: &["目标是否被完整拆解", "步骤是否原子", "依赖是否成立"],
    model_tier: ModelTier::Strong,
    max_rounds: 2,
};

pub const EXPLORER: AgentProfile = AgentProfile {
    name: "explorer",
    kinds: &[WorkerKind::CodeExplorer],
    prompt_id: ids::ROLE_EXPLORER,
    tools: &["read", "search", "list"],
    output_schema: "findings[{path,line,why}]",
    concurrency: ConcurrencyClass::ReadParallel,
    review_rubric: &["证据是否带 path:line", "是否覆盖目标范围"],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

pub const EDITOR: AgentProfile = AgentProfile {
    name: "editor",
    kinds: &[WorkerKind::CodeEditor],
    prompt_id: ids::ROLE_EDITOR,
    tools: &["read", "write", "edit", "move", "delete"],
    output_schema: "files_changed[{path,kind,summary}]",
    concurrency: ConcurrencyClass::WriteSerial,
    review_rubric: &[
        "diff 是否最小",
        "是否只动计划允许的文件",
        "是否破坏既有行为",
    ],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

pub const RUNNER: AgentProfile = AgentProfile {
    name: "runner",
    kinds: &[WorkerKind::Shell],
    prompt_id: ids::ROLE_RUNNER,
    tools: &["read", "shell"],
    output_schema: "commands[{cmd,exit,summary}]",
    concurrency: ConcurrencyClass::WriteSerial,
    review_rubric: &["是否真的执行", "退出码与失败是否如实上报"],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

pub const REVIEWER: AgentProfile = AgentProfile {
    name: "reviewer",
    kinds: &[WorkerKind::Thinker],
    prompt_id: ids::ROLE_REVIEWER,
    tools: &["read", "search", "list"],
    output_schema: "verdict{decision,issues,score}",
    concurrency: ConcurrencyClass::ReadParallel,
    review_rubric: &["是否覆盖用户目标", "是否漏掉失败步骤", "风险是否说明"],
    model_tier: ModelTier::Strong,
    max_rounds: 2,
};

pub const RESEARCHER: AgentProfile = AgentProfile {
    name: "researcher",
    kinds: &[WorkerKind::Web, WorkerKind::Memory],
    prompt_id: ids::ROLE_RESEARCHER,
    tools: &["fetch"],
    output_schema: "sources[{uri,quote}]",
    concurrency: ConcurrencyClass::ReadParallel,
    review_rubric: &["来源是否可追溯", "是否与目标相关"],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

pub const BUILTIN_PROFILES: &[AgentProfile] =
    &[PLANNER, EXPLORER, EDITOR, RUNNER, REVIEWER, RESEARCHER];

pub fn effective_tools(
    profile: &AgentProfile,
    session_ceiling: Option<&[String]>,
) -> Option<Vec<String>> {
    let role: Vec<String> = profile
        .tools
        .iter()
        .map(|name| (*name).to_string())
        .collect();

    let mut effective = match session_ceiling {
        Some(list) => list.to_vec(),
        None => role.clone(),
    };
    if session_ceiling.is_some() {
        effective.retain(|name| role.iter().any(|other| other == name));
    }

    if effective.is_empty() && session_ceiling.is_some() {
        log::warn!(
            "role '{}' has no tools after intersecting the ceilings; running without tools",
            profile.name
        );
    }
    Some(effective)
}

impl AgentProfile {
    pub fn by_name(name: &str) -> Option<&'static AgentProfile> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        if let Some(exact) = BUILTIN_PROFILES
            .iter()
            .find(|profile| profile.name.eq_ignore_ascii_case(name))
        {
            return Some(exact);
        }

        let mut matches = BUILTIN_PROFILES.iter().filter(|profile| {
            profile
                .kinds
                .iter()
                .any(|kind| kind.as_str().eq_ignore_ascii_case(name))
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }
}

pub fn effective_tools_for_role(
    role: &str,
    session_ceiling: Option<&[String]>,
) -> Option<Vec<String>> {
    let Some(profile) = AgentProfile::by_name(role) else {
        log::warn!("unknown agent role '{role}'; keeping the caller's tool ceiling");
        return session_ceiling.map(|list| list.to_vec());
    };

    effective_tools(profile, session_ceiling)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn roles_have_expected_kinds_and_tools() {
        assert_eq!(PLANNER.kinds, &[WorkerKind::Thinker][..]);
        assert!(PLANNER.tools.is_empty());

        assert_eq!(EXPLORER.kinds, &[WorkerKind::CodeExplorer][..]);
        assert!(EXPLORER.tools.contains(&"read"));
        assert!(!EXPLORER.tools.contains(&"write"));

        assert_eq!(EDITOR.kinds, &[WorkerKind::CodeEditor][..]);
        assert!(EDITOR.tools.contains(&"write"));

        assert_eq!(RUNNER.kinds, &[WorkerKind::Shell][..]);
        assert!(RUNNER.tools.contains(&"read"));
        assert!(RUNNER.tools.contains(&"shell"));

        assert!(REVIEWER.tools.contains(&"read"));
        assert!(!REVIEWER.tools.contains(&"write"));

        assert_eq!(RESEARCHER.kinds, &[WorkerKind::Web, WorkerKind::Memory][..]);
    }

    #[test]
    fn effective_tools_intersects_session_ceiling_and_role() {
        let ceiling = names(&["read", "write", "shell"]);
        let tools = effective_tools(&EXPLORER, Some(&ceiling)).expect("角色总有工具集");

        assert!(tools.contains(&"read".to_string()));
        assert!(!tools.contains(&"write".to_string()));
        assert!(!tools.contains(&"shell".to_string()));
    }

    #[test]
    fn empty_intersection_is_explicit() {
        let ceiling = names(&["web"]);
        let tools = effective_tools(&RUNNER, Some(&ceiling)).expect("角色总有工具集");

        assert!(tools.is_empty());
    }

    #[test]
    fn session_ceiling_also_applies() {
        let session = names(&["read"]);
        let tools = effective_tools(&EDITOR, Some(&session)).expect("角色总有工具集");

        assert_eq!(tools, names(&["read"]));
    }

    #[test]
    fn concurrency_and_tier_match_responsibility() {
        assert_eq!(EXPLORER.concurrency, ConcurrencyClass::ReadParallel);
        assert_eq!(REVIEWER.concurrency, ConcurrencyClass::ReadParallel);
        assert_eq!(RESEARCHER.concurrency, ConcurrencyClass::ReadParallel);

        assert_eq!(EDITOR.concurrency, ConcurrencyClass::WriteSerial);
        assert_eq!(RUNNER.concurrency, ConcurrencyClass::WriteSerial);
        assert_eq!(PLANNER.concurrency, ConcurrencyClass::Exclusive);

        assert_eq!(PLANNER.model_tier, ModelTier::Strong);
        assert_eq!(REVIEWER.model_tier, ModelTier::Strong);
        assert_eq!(EDITOR.model_tier, ModelTier::Fast);
        assert_eq!(RUNNER.model_tier, ModelTier::Fast);
    }

    #[test]
    fn by_name_prefers_exact_role_and_rejects_ambiguous_kind() {
        assert_eq!(
            AgentProfile::by_name("explorer").map(|profile| profile.name),
            Some("explorer")
        );
        assert_eq!(
            AgentProfile::by_name("code_explorer").map(|profile| profile.name),
            Some("explorer")
        );
        assert!(AgentProfile::by_name("thinker").is_none());
        assert!(AgentProfile::by_name("nope").is_none());
    }

    #[test]
    fn effective_tools_for_role_applies_profile_then_ceiling() {
        let ceiling = names(&["read", "write", "shell"]);

        let tools = effective_tools_for_role("explorer", Some(&ceiling)).expect("已知角色");
        assert_eq!(tools, names(&["read"]));

        let kept = effective_tools_for_role("nope", Some(&ceiling)).expect("未知角色");
        assert_eq!(kept, names(&["read", "write", "shell"]));

        let write_only = names(&["write"]);
        let empty = effective_tools_for_role("runner", Some(&write_only)).expect("已知角色");
        assert!(empty.is_empty());
    }
}
