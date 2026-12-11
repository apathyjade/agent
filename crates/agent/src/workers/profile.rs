//! 角色配置：按职责定义子 agent 的工具、产出、并发与评审契约。
//!
//! 角色是配置而不是新类型：`AgentProfile` 复用现有 [`WorkerKind`]，把
//! 「谁来做、能用什么工具、产出什么、能不能并行」集中到一张静态表里。
//! 工具交集由 [`effective_tools`] 统一计算，避免每条路径各写一份。

use serde::{Deserialize, Serialize};

use crate::workers::WorkerKind;

/// 并发类别：决定调度器能否把节点放进同一批并行执行。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConcurrencyClass {
    /// 只读角色，可与其他只读节点并发。
    ReadParallel,
    /// 有副作用的角色，必须串行执行。
    WriteSerial,
    /// 独占角色（如规划），执行期间不允许其他节点并行。
    Exclusive,
}

/// 模型档位：规划与评审用强模型，执行可用快模型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelTier {
    Fast,
    Strong,
}

/// 一个角色的静态配置。
#[derive(Debug, Clone, Copy)]
pub struct AgentProfile {
    /// 稳定的角色名，用于日志与配置引用。
    pub name: &'static str,
    /// 可承接的 worker 类型；主角色在首位。
    pub kinds: &'static [WorkerKind],
    /// 角色身份提示词；不包含具体任务指令。
    pub system_prompt: &'static str,
    /// 角色能力边界；实际可用工具还要与意图/会话上限取交集。
    pub tools: &'static [&'static str],
    /// 结构化产出的 schema 名。
    pub output_schema: &'static str,
    /// 并发类别。
    pub concurrency: ConcurrencyClass,
    /// 评审维度；Critic 按角色 rubric 评审。
    pub review_rubric: &'static [&'static str],
    /// 默认模型档位。
    pub model_tier: ModelTier,
    /// 单节点最大评审/重试轮数。
    pub max_rounds: u8,
}

/// 规划角色：拆解目标、选角色、建 DAG、汇总；不直接操作文件。
pub const PLANNER: AgentProfile = AgentProfile {
    name: "planner",
    kinds: &[WorkerKind::Thinker],
    system_prompt: "You are a planning agent. Decompose the goal into atomic steps, \
                    choose the responsible role for each step, and define dependencies. \
                    Do not modify files.",
    tools: &[],
    output_schema: "plan{steps,edges,rationale}",
    concurrency: ConcurrencyClass::Exclusive,
    review_rubric: &["目标是否被完整拆解", "步骤是否原子", "依赖是否成立"],
    model_tier: ModelTier::Strong,
    max_rounds: 2,
};

/// 探索角色：定位代码、读取证据；只读。
pub const EXPLORER: AgentProfile = AgentProfile {
    name: "explorer",
    kinds: &[WorkerKind::CodeExplorer],
    system_prompt: "You are a code exploration agent. Locate relevant code and report \
                    evidence with file paths and line numbers. Never modify files.",
    tools: &["read", "search", "list"],
    output_schema: "findings[{path,line,why}]",
    concurrency: ConcurrencyClass::ReadParallel,
    review_rubric: &["证据是否带 path:line", "是否覆盖目标范围"],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

/// 编辑角色：按计划改文件；有副作用，必须串行并审批。
pub const EDITOR: AgentProfile = AgentProfile {
    name: "editor",
    kinds: &[WorkerKind::CodeEditor],
    system_prompt: "You are a code editing agent. Apply the smallest change that satisfies \
                    the plan. Stay within the allowed workspace.",
    tools: &["read", "write", "edit", "move", "delete"],
    output_schema: "files_changed[{path,kind,summary}]",
    concurrency: ConcurrencyClass::WriteSerial,
    review_rubric: &["diff 是否最小", "是否只动计划允许的文件", "是否破坏既有行为"],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

/// 执行角色：跑测试/构建/git；有副作用，必须串行并审批。
pub const RUNNER: AgentProfile = AgentProfile {
    name: "runner",
    kinds: &[WorkerKind::Shell],
    system_prompt: "You are a command runner. Read project config files (Makefile.toml, \
                    Cargo.toml, package.json, README) when you must confirm the project's \
                    expected command; otherwise execute only the requested commands and \
                    report exit codes and output faithfully.",
    tools: &["read", "shell"],
    output_schema: "commands[{cmd,exit,summary}]",
    concurrency: ConcurrencyClass::WriteSerial,
    review_rubric: &["是否真的执行", "退出码与失败是否如实上报"],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

/// 评审角色：对照目标审查改动；只读。
pub const REVIEWER: AgentProfile = AgentProfile {
    name: "reviewer",
    kinds: &[WorkerKind::Thinker],
    system_prompt: "You are a critical reviewer. Judge whether the change satisfies the \
                    user's goal and the plan; do not modify files.",
    tools: &["read", "search", "list"],
    output_schema: "verdict{decision,issues,score}",
    concurrency: ConcurrencyClass::ReadParallel,
    review_rubric: &["是否覆盖用户目标", "是否漏掉失败步骤", "风险是否说明"],
    model_tier: ModelTier::Strong,
    max_rounds: 2,
};

/// 研究角色：外部资料与记忆召回；只读。
pub const RESEARCHER: AgentProfile = AgentProfile {
    name: "researcher",
    kinds: &[WorkerKind::Web, WorkerKind::Memory],
    system_prompt: "You are a research agent. Retrieve external references or stored memory \
                    and report sources with quotes.",
    tools: &["fetch"],
    output_schema: "sources[{uri,quote}]",
    concurrency: ConcurrencyClass::ReadParallel,
    review_rubric: &["来源是否可追溯", "是否与目标相关"],
    model_tier: ModelTier::Fast,
    max_rounds: 2,
};

/// 全部内置角色。
pub const BUILTIN_PROFILES: &[AgentProfile] = &[
    PLANNER, EXPLORER, EDITOR, RUNNER, REVIEWER, RESEARCHER,
];

/// 计算节点真正可用的工具：意图上限、角色边界、会话上限的交集。
///
/// 语义：
/// - `None` 表示该层不限制，不参与收窄；
/// - 角色恒有工具集，因此返回值恒为 `Some`；
/// - 交集为空时返回 `Some(vec![])`，调用方按「无工具」执行并记录告警，
///   不得静默放行。
pub fn effective_tools(
    profile: &AgentProfile,
    intent_ceiling: Option<&[String]>,
    session_ceiling: Option<&[String]>,
) -> Option<Vec<String>> {
    let role: Vec<String> = profile.tools.iter().map(|name| (*name).to_string()).collect();

    // 逐层收窄：先意图上限，再会话上限，最后角色边界。
    let mut scopes: Vec<Vec<String>> = Vec::new();
    if let Some(list) = intent_ceiling {
        scopes.push(list.to_vec());
    }
    if let Some(list) = session_ceiling {
        scopes.push(list.to_vec());
    }
    scopes.push(role);

    let mut iter = scopes.into_iter();
    let mut effective = iter.next().unwrap_or_default();
    for next in iter {
        effective.retain(|name| next.iter().any(|other| other == name));
    }

    // FR-7.2：上限存在但交集为空时必须告警，调用方按「无工具」执行。
    if effective.is_empty() && (intent_ceiling.is_some() || session_ceiling.is_some()) {
        log::warn!(
            "role '{}' has no tools after intersecting the ceilings; running without tools",
            profile.name
        );
    }
    Some(effective)
}

impl AgentProfile {
    /// 按角色名或 worker 类型名查找内置角色。
    ///
    /// 角色名优先；worker 类型名（如 "code_explorer"）只在唯一对应一个角色时
    /// 生效——`thinker` 同时对应 Planner 与 Reviewer，属于歧义，返回 `None`，
    /// 由调用方记录告警并保留原上限。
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

/// 两层工具上限取交集；`None` 表示该层不限制。
fn converge(a: Option<&[String]>, b: Option<&[String]>) -> Option<Vec<String>> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.iter().filter(|tool| b.contains(tool)).cloned().collect()),
        (Some(a), None) => Some(a.to_vec()),
        (None, Some(b)) => Some(b.to_vec()),
        (None, None) => None,
    }
}

/// 解析角色名并计算该角色可用的工具。
///
/// 未知或歧义角色不静默放行：记录告警后保留传入的上限。交集为空同样记录
/// 告警，并按「无任何工具」返回——不得静默扩权。
pub fn effective_tools_for_role(
    role: &str,
    intent_ceiling: Option<&[String]>,
    session_ceiling: Option<&[String]>,
) -> Option<Vec<String>> {
    let Some(profile) = AgentProfile::by_name(role) else {
        log::warn!("unknown agent role '{role}'; keeping the caller's tool ceiling");
        return converge(intent_ceiling, session_ceiling);
    };

    // 空交集的告警在 `effective_tools` 内统一记录，这里不再重复。
    effective_tools(profile, intent_ceiling, session_ceiling)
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
        // 确认启动/构建约定需要读配置文件，shell 角色不只给 shell。
        assert!(RUNNER.tools.contains(&"read"));
        assert!(RUNNER.tools.contains(&"shell"));

        assert!(REVIEWER.tools.contains(&"read"));
        assert!(!REVIEWER.tools.contains(&"write"));

        assert_eq!(
            RESEARCHER.kinds,
            &[WorkerKind::Web, WorkerKind::Memory][..]
        );
    }

    #[test]
    fn effective_tools_intersects_intent_and_role() {
        let ceiling = names(&["read", "write", "shell"]);
        let tools = effective_tools(&EXPLORER, Some(&ceiling), None).expect("角色总有工具集");

        assert!(tools.contains(&"read".to_string()));
        assert!(!tools.contains(&"write".to_string()));
        assert!(!tools.contains(&"shell".to_string()));
    }

    #[test]
    fn empty_intersection_is_explicit() {
        let ceiling = names(&["web"]);
        let tools = effective_tools(&RUNNER, Some(&ceiling), None).expect("角色总有工具集");

        assert!(tools.is_empty());
    }

    #[test]
    fn session_ceiling_also_applies() {
        let session = names(&["read"]);
        let tools = effective_tools(&EDITOR, None, Some(&session)).expect("角色总有工具集");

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
        // thinker 同时是 Planner 与 Reviewer 的 worker 类型，无法判定。
        assert!(AgentProfile::by_name("thinker").is_none());
        assert!(AgentProfile::by_name("nope").is_none());
    }

    #[test]
    fn effective_tools_for_role_applies_profile_then_ceiling() {
        let ceiling = names(&["read", "write", "shell"]);

        let tools = effective_tools_for_role("explorer", Some(&ceiling), None).expect("已知角色");
        assert_eq!(tools, names(&["read"]));

        // 未知角色保留调用方上限，既不静默放行也不清空。
        let kept = effective_tools_for_role("nope", Some(&ceiling), None).expect("未知角色");
        assert_eq!(kept, names(&["read", "write", "shell"]));

        // 空交集显式返回空列表，不静默放宽。
        let write_only = names(&["write"]);
        let empty =
            effective_tools_for_role("runner", Some(&write_only), None).expect("已知角色");
        assert!(empty.is_empty());
    }
}
