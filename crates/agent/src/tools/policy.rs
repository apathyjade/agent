//! 三态权限：规则求值、运行级策略与按运行包装的审批闸门。

use std::sync::Arc;

use agent_llm::provider::{ApprovalGate, ToolPolicy};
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

/// 简单通配匹配：`*` 匹配任意串，`?` 匹配单字符。
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern = pattern.as_bytes();
    let text = text.as_bytes();
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);

    while t < text.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

/// 按「最后匹配生效」求值；无匹配返回 `None`。
pub fn effect_for(rules: &[PermissionRule], action: &str, resource: &str) -> Option<Effect> {
    rules
        .iter()
        .rev()
        .find(|rule| {
            wildcard_match(&rule.action, action) && wildcard_match(&rule.resource, resource)
        })
        .map(|rule| rule.effect)
}

/// 从 agent 定义编译运行策略：`subagent` 规则单独存放。
pub fn compile_policy(def: &ResolvedAgent) -> RunPolicy {
    let mut rules = Vec::new();
    let mut subagent_rules = Vec::new();
    for rule in &def.def.permissions {
        if rule.action.eq_ignore_ascii_case("subagent") {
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
