//! 统一意图能力解析：把意图记录与 `resource_scopes` 绑定合成一份可执行能力包。
//!
//! 三条执行路径（会话发送、子代理、工作流）都应通过本模块解析意图，避免各自
//! 读取数据库字段导致语义漂移。

use std::collections::BTreeMap;

use agent_core::db::models::{IntentRecord, ToolPermission};
use agent_core::db::repository::Database;
use agent_core::db::scope_repo::OWNER_INTENT;
use agent_engine::agents_catalog::agent_def::{Effect, PermissionRule};
use agent_engine::agents_catalog::profile::AgentProfile;
use agent_engine::tools::policy::RunPolicy;
use agent_llm::intent::scope::IntentScopeV1;

/// 解析后的意图能力包。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedIntent {
    pub intent_id: String,
    pub name: String,
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    pub skills: Vec<String>,
    pub mcp_servers: Vec<String>,
    pub prompt_appendix: Option<String>,
    pub default_subagent: Option<String>,
    pub model_override: Option<String>,
    pub max_turns: Option<usize>,
    pub warnings: Vec<String>,
}

impl ResolvedIntent {
    /// 渲染注入提示词的附录：能力补充文本 + 绑定的技能名。
    pub fn prompt_fragment(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(appendix) = self.prompt_appendix.as_deref().map(str::trim) {
            if !appendix.is_empty() {
                parts.push(appendix.to_string());
            }
        }
        let skills: Vec<&str> = self
            .skills
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|skill| !skill.is_empty())
            .collect();
        if !skills.is_empty() {
            parts.push(format!("[意图技能]\n{}", skills.join("\n")));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n\n"))
        }
    }

    /// 写入任务状态 / turn log 的解析快照。
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "intent_id": self.intent_id,
            "name": self.name,
            "tool_permissions": self.tool_permissions,
            "skills": self.skills,
            "mcp_servers": self.mcp_servers,
            "prompt_appendix": self.prompt_appendix,
            "default_subagent": self.default_subagent,
            "model_override": self.model_override,
            "max_turns": self.max_turns,
            "warnings": self.warnings,
        })
    }
}

/// 把意图三态权限并入运行策略。
///
/// 既有规则已拒绝的工具视为系统硬拒绝，不可被意图放宽；其余按
/// [`effective_tool_permission`] 计算后追加为最后匹配生效的规则。
pub fn apply_intent_permissions(
    policy: &mut RunPolicy,
    permissions: &BTreeMap<String, ToolPermission>,
) {
    for (tool, intended) in permissions {
        let existing = agent_engine::tools::policy::effect_for(&policy.rules, tool, "*");
        let system = match existing {
            Some(Effect::Deny) => ToolPermission::Deny,
            Some(Effect::Ask) => ToolPermission::Ask,
            Some(Effect::Allow) | None => ToolPermission::Allow,
        };
        let effective =
            effective_tool_permission(system, Some(*intended), existing == Some(Effect::Deny));
        let effect = match effective {
            ToolPermission::Allow => Effect::Allow,
            ToolPermission::Ask => Effect::Ask,
            ToolPermission::Deny => Effect::Deny,
        };
        policy.rules.push(PermissionRule {
            action: tool.clone(),
            resource: "*".to_string(),
            effect,
        });
    }
}

/// 读取意图及其绑定；意图不存在或未启用时返回 `None`。
///
/// 技能与 MCP 服务器的安装态由异步目录持有，本函数只做格式校验并对异常
/// 引用记录 warning；子代理按内置 `AgentProfile` 目录判断存在性。所有引用
/// 问题都只记入 `warnings`，不阻断执行。
pub fn resolve_intent(db: &Database, intent_id: &str) -> Option<ResolvedIntent> {
    let record = db.get_intent(intent_id).ok().flatten()?;
    if !record.enabled {
        return None;
    }
    Some(build_resolved(db, record))
}

fn build_resolved(db: &Database, record: IntentRecord) -> ResolvedIntent {
    let (skills, mcp_servers) = read_bindings(db, &record.id);
    let mut warnings = Vec::new();

    for skill in &skills {
        if skill.trim().is_empty() {
            warnings.push("skill reference is empty".to_string());
        }
    }
    for server in &mcp_servers {
        if server.trim().is_empty() {
            warnings.push("mcp server reference is empty".to_string());
        }
    }
    if let Some(subagent) = record.default_subagent.as_deref() {
        let trimmed = subagent.trim();
        if trimmed.is_empty() {
            warnings.push("default subagent reference is empty".to_string());
        } else if AgentProfile::by_name(trimmed).is_none() {
            warnings.push(format!(
                "default subagent '{trimmed}' is not a builtin agent profile"
            ));
        }
    }

    ResolvedIntent {
        intent_id: record.id,
        name: record.name,
        tool_permissions: record.tool_permissions,
        skills,
        mcp_servers,
        prompt_appendix: record.prompt_appendix,
        default_subagent: record.default_subagent,
        model_override: record.model_override,
        max_turns: record.max_turns,
        warnings,
    }
}

/// 读取 `resource_scopes(owner=intent)` 中的技能与 MCP 绑定；缺失或损坏视为空。
fn read_bindings(db: &Database, intent_id: &str) -> (Vec<String>, Vec<String>) {
    let Some(raw) = db.get_scope(OWNER_INTENT, intent_id).ok().flatten() else {
        return (Vec::new(), Vec::new());
    };
    let Ok(scope) = serde_json::from_str::<IntentScopeV1>(&raw) else {
        log::warn!("intent scope of '{intent_id}' is unreadable; ignoring bindings");
        return (Vec::new(), Vec::new());
    };
    let skills = scope.skills.map(|axis| axis.selectors).unwrap_or_default();
    (skills, scope.tools.mcp_servers)
}

/// 叠加系统默认权限与意图权限，得到最终生效的三态权限。
///
/// 优先级：`system_hard_deny` 一票否决；意图 `Deny` > 意图 `Allow` > 意图 `Ask`；
/// 意图未指定时跟随系统默认。
pub fn effective_tool_permission(
    system: ToolPermission,
    intent: Option<ToolPermission>,
    system_hard_deny: bool,
) -> ToolPermission {
    if system_hard_deny {
        return ToolPermission::Deny;
    }
    match intent {
        Some(ToolPermission::Deny) => ToolPermission::Deny,
        Some(ToolPermission::Allow) => ToolPermission::Allow,
        Some(ToolPermission::Ask) => ToolPermission::Ask,
        None => system,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::db::models::IntentDomainRecord;
    use agent_core::db::scope_repo::OWNER_INTENT;
    use agent_llm::intent::scope::{ScopeMode, SkillScope};
    use std::collections::BTreeSet;

    const NOW: &str = "2026-12-19T00:00:00Z";

    fn mk_domain(id: &str) -> IntentDomainRecord {
        IntentDomainRecord {
            id: id.to_string(),
            name: id.to_string(),
            description: String::new(),
            is_active: false,
            source: "user".to_string(),
            version: 1,
            created_at: NOW.to_string(),
            updated_at: NOW.to_string(),
        }
    }

    fn mk_intent(id: &str, domain_id: &str, enabled: bool) -> IntentRecord {
        IntentRecord {
            id: id.to_string(),
            domain_id: domain_id.to_string(),
            name: id.to_string(),
            description: String::new(),
            examples: Vec::new(),
            enabled,
            version: 1,
            prompt_appendix: Some("补充".to_string()),
            model_override: None,
            max_turns: Some(4),
            tool_permissions: BTreeMap::from([(
                "shell".to_string(),
                ToolPermission::Ask,
            )]),
            default_subagent: None,
            sort_order: 0,
            created_at: NOW.to_string(),
            updated_at: NOW.to_string(),
        }
    }

    fn seed(db: &Database, intent: &IntentRecord) {
        db.insert_intent_domain(&mk_domain(&intent.domain_id)).unwrap();
        db.insert_intent(intent).unwrap();
    }

    #[test]
    fn hard_deny_overrides_intent_allow() {
        assert_eq!(
            effective_tool_permission(ToolPermission::Allow, Some(ToolPermission::Allow), true),
            ToolPermission::Deny
        );
    }

    #[test]
    fn intent_allow_overrides_system_ask() {
        assert_eq!(
            effective_tool_permission(ToolPermission::Ask, Some(ToolPermission::Allow), false),
            ToolPermission::Allow
        );
    }

    #[test]
    fn intent_deny_overrides_system_allow() {
        assert_eq!(
            effective_tool_permission(ToolPermission::Allow, Some(ToolPermission::Deny), false),
            ToolPermission::Deny
        );
    }

    #[test]
    fn intent_ask_overrides_system_allow() {
        assert_eq!(
            effective_tool_permission(ToolPermission::Allow, Some(ToolPermission::Ask), false),
            ToolPermission::Ask
        );
    }

    #[test]
    fn none_follows_system_default() {
        assert_eq!(
            effective_tool_permission(ToolPermission::Ask, None, false),
            ToolPermission::Ask
        );
        assert_eq!(
            effective_tool_permission(ToolPermission::Allow, None, false),
            ToolPermission::Allow
        );
    }

    #[test]
    fn missing_or_disabled_intent_resolves_to_none() {
        let db = Database::new_test().unwrap();
        assert!(resolve_intent(&db, "ghost").is_none());

        let disabled = mk_intent("disabled-intent", "domain-a", false);
        seed(&db, &disabled);
        assert!(resolve_intent(&db, "disabled-intent").is_none());
    }

    #[test]
    fn dangling_references_only_add_warnings() {
        let db = Database::new_test().unwrap();
        let mut intent = mk_intent("warn-intent", "domain-b", true);
        intent.default_subagent = Some("ghost_agent".to_string());
        seed(&db, &intent);

        let mut scope = IntentScopeV1::default();
        scope.skills = Some(SkillScope {
            mode: ScopeMode::Allow,
            selectors: vec!["installed-skill".to_string(), "  ".to_string()],
        });
        scope.tools.mode = ScopeMode::Allow;
        scope.tools.selectors = vec!["shell".to_string()];
        scope.tools.mcp_servers = vec!["linear".to_string(), String::new()];
        db.set_scope(
            OWNER_INTENT,
            &intent.id,
            &serde_json::to_string(&scope).unwrap(),
            NOW,
        )
        .unwrap();

        let resolved = resolve_intent(&db, &intent.id).expect("should resolve");
        assert_eq!(resolved.tool_permissions, intent.tool_permissions);
        assert_eq!(
            resolved.skills,
            vec!["installed-skill".to_string(), "  ".to_string()]
        );
        assert_eq!(
            resolved.mcp_servers,
            vec!["linear".to_string(), String::new()]
        );
        assert_eq!(resolved.prompt_appendix.as_deref(), Some("补充"));
        assert_eq!(resolved.max_turns, Some(4));

        let warnings: BTreeSet<&str> = resolved.warnings.iter().map(String::as_str).collect();
        assert!(warnings.iter().any(|w| w.contains("ghost_agent")));
        assert!(warnings.iter().any(|w| w.contains("skill")));
        assert!(warnings.iter().any(|w| w.contains("mcp server")));
    }

    #[test]
    fn enabled_intent_resolves_bindings() {
        let db = Database::new_test().unwrap();
        let intent = mk_intent("ok-intent", "domain-c", true);
        seed(&db, &intent);
        db.set_scope(
            OWNER_INTENT,
            &intent.id,
            &serde_json::to_string(&IntentScopeV1::default()).unwrap(),
            NOW,
        )
        .unwrap();

        let resolved = resolve_intent(&db, &intent.id).expect("should resolve");
        assert_eq!(resolved.intent_id, "ok-intent");
        assert_eq!(resolved.name, "ok-intent");
        assert!(resolved.warnings.is_empty());
    }
}
