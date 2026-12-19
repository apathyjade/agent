//! 三态权限：规则求值、运行级策略与按运行包装的审批闸门。
//!
//! 规则求值（通配匹配、最后匹配生效、规则+勾选折算）唯一实现在
//! `agent_llm::tool_policy`，本模块只做类型适配与 agent 运行级策略。

use std::sync::Arc;

use agent_core::tool_names;
use agent_llm::provider::{ApprovalDecision, ApprovalGate, ToolPolicy};
use agent_llm::tool_policy::{evaluate_rules, policy_for_decision, RuleEffect};
use async_trait::async_trait;
use serde_json::Value;

use crate::agents_catalog::agent_def::{Effect, PermissionRule, ResolvedAgent};

/// 一次运行的权限策略。
#[derive(Debug, Clone, Default)]
pub struct RunPolicy {
    /// 角色工具上限；`None` 表示不额外限制。
    pub tools: Option<Vec<String>>,
    /// 工具类规则（不含 `subagent`）。
    pub rules: Vec<PermissionRule>,
    /// `subagent` 门控规则。
    pub subagent_rules: Vec<PermissionRule>,
}

/// 简单通配匹配：复用 `agent_llm::tool_policy::wildcard_match`。
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    agent_llm::tool_policy::wildcard_match(pattern, text)
}

/// 角色规则 → llm 规则结论。
fn to_rule_effect(effect: Effect) -> RuleEffect {
    match effect {
        Effect::Allow => RuleEffect::Allow,
        Effect::Ask => RuleEffect::Ask,
        Effect::Deny => RuleEffect::Deny,
    }
}

/// 规则结论 → 角色规则三态。
fn to_effect(effect: RuleEffect) -> Effect {
    match effect {
        RuleEffect::Allow => Effect::Allow,
        RuleEffect::Ask => Effect::Ask,
        RuleEffect::Deny => Effect::Deny,
    }
}

/// 按「最后匹配生效」求值；无匹配返回 `None`。
pub fn effect_for(rules: &[PermissionRule], action: &str, resource: &str) -> Option<Effect> {
    evaluate_rules(
        rules.iter().map(|rule| {
            (
                rule.action.as_str(),
                rule.resource.as_str(),
                to_rule_effect(rule.effect),
            )
        }),
        action,
        resource,
    )
    .map(to_effect)
}

/// 规则 + 勾选状态 → 审批结论（与 llm 的 `decide` 同一套判定源）。
pub fn decide_for_rules(
    rules: &[PermissionRule],
    tool_name: &str,
    selected: bool,
) -> ApprovalDecision {
    let decision = evaluate_rules(
        rules.iter().map(|rule| {
            (
                rule.action.as_str(),
                rule.resource.as_str(),
                to_rule_effect(rule.effect),
            )
        }),
        tool_name,
        "*",
    );
    policy_for_decision(decision, selected)
}

/// 从 agent 定义编译运行策略：`subagent` 规则单独存放。
pub fn compile_policy(def: &ResolvedAgent) -> RunPolicy {
    let mut rules = Vec::new();
    let mut subagent_rules = Vec::new();
    for rule in &def.def.permissions {
        if rule.action.eq_ignore_ascii_case(tool_names::SUBAGENT) {
            subagent_rules.push(rule.clone());
        } else {
            rules.push(rule.clone());
        }
    }
    RunPolicy {
        tools: def.def.tools.clone(),
        rules,
        subagent_rules,
    }
}

/// 用运行策略覆盖审批名单；底层仍委托给原网关。
pub struct ScopedGate {
    inner: Option<Arc<dyn ApprovalGate>>,
    policy: ToolPolicy,
}

impl ScopedGate {
    pub fn new(inner: Option<Arc<dyn ApprovalGate>>, policy: ToolPolicy) -> Self {
        Self { inner, policy }
    }
}

#[async_trait]
impl ApprovalGate for ScopedGate {
    fn policy(&self) -> &ToolPolicy {
        &self.policy
    }

    async fn request(
        &self,
        call_id: &str,
        tool_name: &str,
        arguments: &Value,
        reason: &str,
    ) -> bool {
        match &self.inner {
            Some(inner) => inner.request(call_id, tool_name, arguments, reason).await,
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents_catalog::agent_def::AgentSource;
    use crate::tools::registry::ToolRegistry;

    fn rule(action: &str, resource: &str, effect: Effect) -> PermissionRule {
        PermissionRule {
            action: action.to_string(),
            resource: resource.to_string(),
            effect,
        }
    }

    fn resolved(permissions: Vec<PermissionRule>) -> ResolvedAgent {
        ResolvedAgent {
            def: crate::agents_catalog::agent_def::AgentDef {
                id: "reviewer".into(),
                description: String::new(),
                mode: crate::agents_catalog::agent_def::AgentMode::Subagent,
                model: None,
                system: String::new(),
                tools: None,
                skills: None,
                mcp_servers: None,
                permissions,
                steps: None,
                hidden: false,
                color: None,
                source: AgentSource::Builtin,
                disabled: false,
            },
        }
    }

    #[test]
    fn last_matching_rule_wins() {
        let rules = vec![
            rule("*", "*", Effect::Allow),
            rule("edit", "*", Effect::Deny),
        ];
        assert_eq!(effect_for(&rules, "edit", "*"), Some(Effect::Deny));
        assert_eq!(effect_for(&rules, "read", "a.rs"), Some(Effect::Allow));
    }

    #[test]
    fn glob_matches_subagent_resource() {
        let rules = vec![rule("subagent", "team/*", Effect::Deny)];
        assert_eq!(effect_for(&rules, "subagent", "team/x"), Some(Effect::Deny));
        assert_eq!(effect_for(&rules, "subagent", "solo"), None);
    }

    #[test]
    fn compile_policy_separates_subagent_rules() {
        let policy = compile_policy(&resolved(vec![
            rule("edit", "*", Effect::Deny),
            rule("subagent", "*", Effect::Allow),
        ]));
        assert_eq!(policy.rules.len(), 1);
        assert_eq!(policy.subagent_rules.len(), 1);
    }

    #[test]
    fn rule_classification_matches_llm_decide() {
        use agent_llm::provider::decide;
        use rig::completion::ToolAnnotations;
        let rules = vec![
            rule("*", "*", Effect::Allow),
            rule("shell", "*", Effect::Deny),
            rule("fetch", "*", Effect::Ask),
        ];
        for (name, selected) in [
            ("read", true),
            ("read", false),
            ("shell", true),
            ("fetch", false),
            ("edit", false),
        ] {
            let decision = decide_for_rules(&rules, name, selected);
            let mut policy = ToolPolicy::default();
            match decision {
                ApprovalDecision::Allow => policy.allow_list.push(name.to_string()),
                ApprovalDecision::Confirm => policy.confirm_list.push(name.to_string()),
            }
            assert_eq!(
                decide(&policy, name, &ToolAnnotations::default(), None),
                decision,
                "两层策略对 {name}（selected={selected}）判定应一致"
            );
        }
    }

    #[test]
    fn runtime_keeps_denied_and_marks_ask() {
        let registry = ToolRegistry::new();
        let policy = RunPolicy {
            tools: None,
            rules: vec![
                rule("*", "*", Effect::Allow),
                rule("shell", "*", Effect::Deny),
                rule("fetch", "*", Effect::Ask),
            ],
            subagent_rules: Vec::new(),
        };
        let runtime = registry.tool_runtime_with_policy(None, None, &policy, None, None);
        assert!(runtime.meta.contains_key("shell"), "Deny 不得移除工具");
        let gate = runtime.approval.expect("scoped gate");
        assert!(gate
            .policy()
            .confirm_list
            .iter()
            .any(|name| name == "shell"));
        assert!(gate
            .policy()
            .confirm_list
            .iter()
            .any(|name| name == "fetch"));
        assert!(!gate.policy().allow_list.iter().any(|name| name == "shell"));
    }

    #[test]
    fn runtime_marks_unchecked_tools_for_confirm() {
        let registry = ToolRegistry::new();
        let runtime = registry.tool_runtime_with_policy(
            Some(&["read".to_string()]),
            None,
            &RunPolicy::default(),
            None,
            None,
        );
        assert!(runtime.meta.contains_key("shell"), "未勾选工具仍须可用");
        let gate = runtime.approval.expect("scoped gate");
        assert!(gate.policy().allow_list.iter().any(|name| name == "read"));
        assert!(gate
            .policy()
            .confirm_list
            .iter()
            .any(|name| name == "shell"));
    }
}
