use std::collections::HashMap;
use std::sync::Arc;

use crate::tools::base::{category_of, ToolInfo};
use crate::tools::convert::{into_dynamic, ToolEntry};
use crate::tools::rig_tools;
use agent_core::error::{AppError, Result};
use agent_core::tool_names;
use agent_llm::provider::ApprovalGate;

mod aliases;
mod dispatch;
mod gates;
mod runtime;

pub use aliases::ToolResolver;

use aliases::tool_aliases;
#[cfg(test)]
use gates::bypasses_approval;

#[derive(Clone)]
pub struct ToolRegistry {
    tools: HashMap<String, ToolEntry>,
    enabled: HashMap<String, bool>,
    sources: HashMap<String, String>,
    defaults: HashMap<String, bool>,
    aliases: HashMap<String, String>,
    gate: Option<Arc<dyn ApprovalGate>>,
    approval_service: Option<Arc<crate::tools::approval::ToolApprovalService>>,
    root: Option<std::path::PathBuf>,
    subagent_runner: Option<Arc<dyn crate::tools::subagent::SubagentRunner>>,
    shell_processes: Option<Arc<crate::tools::shell_process::ShellProcesses>>,
    project_overview: Option<Arc<dyn crate::overview::ProjectOverviewProvider>>,
    memory_writer: Option<Arc<dyn crate::tools::remember::MemoryWriter>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        let mut aliases = HashMap::new();
        for (alias, target) in tool_aliases() {
            aliases.insert(alias.to_string(), target.to_string());
        }

        let mut registry = Self {
            tools: HashMap::new(),
            enabled: HashMap::new(),
            sources: HashMap::new(),
            defaults: HashMap::new(),
            aliases,
            gate: None,
            approval_service: None,
            root: None,
            subagent_runner: None,
            shell_processes: None,
            project_overview: None,
            memory_writer: None,
        };

        for entry in rig_tools::tool_entries() {
            let name = entry.name();
            registry.register(&name, entry, true);
        }

        registry.register(
            tool_names::SHELL,
            into_dynamic(crate::tools::shell::Shell::default()),
            true,
        );
        registry.register(
            tool_names::SHELL_OUTPUT,
            into_dynamic(crate::tools::shell_control::ShellOutput::default()),
            true,
        );
        registry.register(
            tool_names::SHELL_KILL,
            into_dynamic(crate::tools::shell_control::ShellKill::default()),
            true,
        );
        registry.register(
            tool_names::FETCH,
            into_dynamic(crate::tools::fetch::Fetch),
            true,
        );
        registry.register(tool_names::NOW, into_dynamic(crate::tools::now::Now), true);
        registry.register(
            tool_names::TOOLCHAIN_STATUS,
            into_dynamic(crate::tools::toolchain_status::ToolchainStatus),
            true,
        );
        registry.register(
            tool_names::PROJECT_OVERVIEW,
            into_dynamic(crate::tools::project_overview::ProjectOverview::unbound()),
            true,
        );
        registry.register(
            tool_names::REMEMBER,
            into_dynamic(crate::tools::remember::Remember::unbound()),
            true,
        );

        registry
    }

    pub fn register(&mut self, name: &str, entry: ToolEntry, enabled: bool) {
        self.insert_with_source(name, entry, enabled, "builtin");
    }

    pub fn register_mcp(&mut self, server: &str, name: &str, entry: ToolEntry, enabled: bool) {
        let source = format!("mcp:{}", server);
        self.insert_with_source(name, entry, enabled, &source);
    }

    fn insert_with_source(&mut self, name: &str, entry: ToolEntry, enabled: bool, source: &str) {
        self.tools.insert(name.to_string(), entry);
        self.enabled.insert(name.to_string(), enabled);
        self.sources.insert(name.to_string(), source.to_string());
        self.defaults.insert(name.to_string(), enabled);
    }

    pub fn apply_builtin_enabled(&mut self, enabled_names: &[String]) {
        for (name, source) in &self.sources {
            if source == "builtin" {
                let enabled = enabled_names.iter().any(|item| item == name);
                self.enabled.insert(name.clone(), enabled);
            }
        }
    }

    pub fn is_enabled(&self, name: &str) -> bool {
        self.enabled.get(name).copied().unwrap_or(false)
    }

    pub fn is_builtin(&self, name: &str) -> bool {
        self.sources
            .get(name)
            .map(|s| s == "builtin")
            .unwrap_or(false)
    }

    pub fn default_enabled(&self, name: &str) -> bool {
        self.defaults.get(name).copied().unwrap_or(false)
    }

    pub fn reset_builtin_enabled(&mut self) -> Vec<String> {
        let mut enabled = Vec::new();
        for (name, source) in &self.sources {
            if source != "builtin" {
                continue;
            }
            let value = self.defaults.get(name).copied().unwrap_or(false);
            self.enabled.insert(name.clone(), value);
            if value {
                enabled.push(name.clone());
            }
        }
        enabled.sort();
        enabled
    }

    pub fn set_root(&mut self, root: Option<std::path::PathBuf>) {
        self.root = root;
    }

    pub fn set_shell_processes(&mut self, procs: Arc<crate::tools::shell_process::ShellProcesses>) {
        self.shell_processes = Some(procs);
    }

    pub fn set_project_overview_provider(
        &mut self,
        provider: Arc<dyn crate::overview::ProjectOverviewProvider>,
    ) {
        self.project_overview = Some(provider);
    }

    pub fn set_memory_writer(&mut self, writer: Arc<dyn crate::tools::remember::MemoryWriter>) {
        self.memory_writer = Some(writer);
    }

    pub fn set_subagent_runner(&mut self, runner: Arc<dyn crate::tools::subagent::SubagentRunner>) {
        self.subagent_runner = Some(runner);
    }

    pub fn has_subagent_runner(&self) -> bool {
        self.subagent_runner.is_some()
    }

    pub fn subagent_entry(
        &self,
        parent_session_id: &str,
        agents: Vec<(String, String)>,
    ) -> Option<crate::tools::convert::ToolEntry> {
        self.subagent_runner.as_ref().map(|runner| {
            into_dynamic(crate::tools::subagent::Subagent::new(
                runner.clone(),
                parent_session_id,
                agents,
            ))
        })
    }

    pub fn catalog(&self) -> Vec<ToolInfo> {
        self.tools
            .iter()
            .map(|(name, entry)| {
                let definition = entry.tool.definition();
                let annotations = definition.annotations;
                ToolInfo {
                    name: definition.name.as_str().to_string(),
                    description: definition.description,
                    parameters: definition.parameters,
                    enabled: self.enabled.get(name.as_str()).copied().unwrap_or(false),
                    read_only: annotations.read_only(),
                    destructive: annotations.destructive(),
                    open_world: annotations.open_world(),
                    source: self
                        .sources
                        .get(name.as_str())
                        .cloned()
                        .unwrap_or_else(|| "builtin".to_string()),
                    category: category_of(name.as_str()).to_string(),
                    default_enabled: self.defaults.get(name.as_str()).copied().unwrap_or(false),
                }
            })
            .collect()
    }

    pub fn list(&self) -> Vec<ToolInfo> {
        self.catalog()
    }

    pub fn unregister(&mut self, name: &str) {
        self.tools.remove(name);
        self.enabled.remove(name);
        self.sources.remove(name);
        self.defaults.remove(name);
    }

    pub fn is_registered(&self, name: &str) -> bool {
        self.tools.contains_key(name)
    }

    pub fn toggle(&mut self, name: &str, enabled: bool) -> Result<()> {
        if self.tools.contains_key(name) {
            self.enabled.insert(name.to_string(), enabled);
            Ok(())
        } else {
            Err(AppError::Tool(format!("未找到工具 '{}'", name)))
        }
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_llm::provider::ToolPolicy;
    use rig::message::ToolName;
    use rig::tool::{DynamicTool, ToolExecutionError, ToolOutput};
    use serde_json::{json, Value};
    use std::path::Path;

    fn echo_entry(name: &str) -> ToolEntry {
        let dynamic = DynamicTool::new(
            ToolName::new(name).expect("工具名合法"),
            "测试工具",
            json!({ "type": "object", "properties": {} }),
            move |_args: Value| {
                Box::pin(
                    async move { Ok::<ToolOutput, ToolExecutionError>(ToolOutput::text("ok")) },
                )
            },
        );
        ToolEntry::from_dynamic(dynamic)
    }

    fn fake_registry(tools: &[&str]) -> ToolRegistry {
        let mut registry = ToolRegistry {
            tools: HashMap::new(),
            enabled: HashMap::new(),
            sources: HashMap::new(),
            defaults: HashMap::new(),
            aliases: tool_aliases()
                .into_iter()
                .map(|(alias, target)| (alias.to_string(), target.to_string()))
                .collect(),
            gate: None,
            approval_service: None,
            root: None,
            subagent_runner: None,
            shell_processes: None,
            project_overview: None,
            memory_writer: None,
        };
        for name in tools {
            registry.register(name, echo_entry(name), true);
        }
        registry
    }

    #[test]
    fn catalog_carries_category_and_default_enabled() {
        let registry = fake_registry(&["read", "shell", "now"]);
        let catalog = registry.catalog();
        let category = |name: &str| {
            catalog
                .iter()
                .find(|t| t.name == name)
                .expect("工具已注册")
                .category
                .clone()
        };
        assert_eq!(category("read"), "file");
        assert_eq!(category("shell"), "exec");
        assert_eq!(category("now"), "time");
        assert!(catalog.iter().all(|t| t.default_enabled));
    }

    #[test]
    fn reset_turns_builtin_tools_back_on_but_leaves_mcp_alone() {
        let mut registry = fake_registry(&["read", "now"]);
        registry.register_mcp("srv", "srv__foo", echo_entry("srv__foo"), true);
        registry.toggle("now", false).expect("工具已注册");

        let enabled = registry.reset_builtin_enabled();

        assert!(enabled.contains(&"read".to_string()));
        assert!(enabled.contains(&"now".to_string()));
        assert!(!enabled.contains(&"srv__foo".to_string()));
        assert!(registry.is_enabled("now"));
        assert!(registry.default_enabled("srv__foo"));
        assert!(registry.is_builtin("read"));
        assert!(!registry.is_builtin("srv__foo"));
    }

    #[test]
    fn linked_mcp_filter_keeps_selected_servers_and_builtin_tools() {
        let mut registry = fake_registry(&["read"]);
        registry.register_mcp("alpha", "alpha__search", echo_entry("alpha__search"), true);
        registry.register_mcp("beta", "beta__search", echo_entry("beta__search"), true);

        let names = |linked: Option<&[String]>| {
            let mut found: Vec<String> = registry
                .active_for_linked_mcp(linked)
                .into_iter()
                .map(|entry| entry.name())
                .collect();
            found.sort();
            found
        };

        let all = names(None);
        assert!(all.contains(&"read".to_string()));
        assert!(all.contains(&"alpha__search".to_string()));
        assert!(all.contains(&"beta__search".to_string()));
        let empty = names(Some(&[]));
        assert_eq!(all, empty);

        let alpha_only = names(Some(&["alpha".to_string()]));
        assert!(alpha_only.contains(&"read".to_string()));
        assert!(alpha_only.contains(&"alpha__search".to_string()));
        assert!(!alpha_only.contains(&"beta__search".to_string()));

        let none = names(Some(&["missing".to_string()]));
        assert!(none.contains(&"read".to_string()));
        assert!(!none.contains(&"alpha__search".to_string()));
        assert!(!none.contains(&"beta__search".to_string()));
    }

    #[test]
    fn unknown_tool_names_fall_back_to_other() {
        assert_eq!(category_of("no_such_tool"), "other");
        assert_eq!(category_of("srv__foo"), "mcp");
        assert_eq!(category_of("project_overview"), "other");
    }

    struct RecordingProvider {
        seen: std::sync::Mutex<Option<(std::path::PathBuf, Option<String>)>>,
    }

    #[async_trait::async_trait]
    impl crate::overview::ProjectOverviewProvider for RecordingProvider {
        async fn overview(
            &self,
            workspace_root: std::path::PathBuf,
            trigger_session_id: Option<String>,
            _gate: Option<Arc<dyn ApprovalGate>>,
            _request: crate::overview::OverviewRequest,
        ) -> std::result::Result<crate::overview::OverviewResponse, String> {
            *self.seen.lock().expect("lock") = Some((workspace_root, trigger_session_id));
            Ok(crate::overview::OverviewResponse {
                stale: false,
                sections: std::collections::BTreeMap::new(),
                facts: json!({}),
                generated_at: None,
                generated_from_branch: None,
                generated_from_commit: None,
                notice: None,
            })
        }
    }

    #[test]
    fn project_overview_registered_in_runtime() {
        let registry = fake_registry(&["project_overview"]);
        let runtime = registry.tool_runtime_in(Some(&[]), Some(Path::new("C:/workspace")));
        assert!(runtime.meta.contains_key("project_overview"));
    }

    #[tokio::test]
    async fn project_overview_binds_workspace_and_session() {
        let mut registry = fake_registry(&["project_overview"]);
        let provider = Arc::new(RecordingProvider {
            seen: std::sync::Mutex::new(None),
        });
        registry.set_project_overview_provider(provider.clone());
        let base = std::env::temp_dir();
        registry
            .execute_in_workspace_with_session(
                "project_overview",
                json!({}),
                None,
                Some(&base),
                Some("sess-1"),
            )
            .await
            .expect("call ok");
        let seen = provider.seen.lock().expect("lock").clone();
        let (root, session_id) = seen.expect("provider called");
        assert_eq!(root, base);
        assert_eq!(session_id.as_deref(), Some("sess-1"));
    }

    #[tokio::test]
    async fn unscoped_call_runs_the_tool() {
        let registry = fake_registry(&["read"]);

        let value = registry
            .execute("read", json!({}))
            .await
            .expect("不限制时必须执行");

        assert_eq!(value, Value::String("ok".to_string()));
    }

    #[tokio::test]
    async fn scope_allows_listed_tool() {
        let registry = fake_registry(&["read", "write"]);

        let value = registry
            .execute_with_policy("read", json!({}), Some(&["read".to_string()]))
            .await
            .expect("白名单内的工具必须执行");

        assert_eq!(value, Value::String("ok".to_string()));
    }

    #[tokio::test]
    async fn scope_without_gate_fails_when_confirmation_is_unavailable() {
        let registry = fake_registry(&["read", "write"]);

        let error = registry
            .execute_with_policy("write", json!({}), Some(&["read".to_string()]))
            .await
            .expect_err("没有确认通道时无法执行未勾选工具");

        let message = error.to_string();
        assert!(message.contains("需要人工确认"), "{message}");
        assert!(message.contains("write"), "{message}");
    }

    #[tokio::test]
    async fn out_of_scope_non_shell_asks_the_user() {
        let mut registry = fake_registry(&["read", "write"]);
        registry.set_gate(std::sync::Arc::new(FixedGate {
            approved: true,
            policy: ToolPolicy::default(),
        }));
        let value = registry
            .execute_with_policy("write", json!({}), Some(&["read".to_string()]))
            .await
            .expect("用户允许后未勾选工具必须执行");
        assert_eq!(value, Value::String("ok".to_string()));
    }

    #[tokio::test]
    async fn out_of_scope_non_shell_fails_after_user_rejects() {
        let mut registry = fake_registry(&["read", "write"]);
        registry.set_gate(std::sync::Arc::new(FixedGate {
            approved: false,
            policy: ToolPolicy::default(),
        }));
        let error = registry
            .execute_with_policy("write", json!({}), Some(&["read".to_string()]))
            .await
            .expect_err("用户拒绝后必须失败");
        assert!(
            error.to_string().contains("用户拒绝了这次工具调用"),
            "{error}"
        );
    }

    #[test]
    fn ask_user_bypasses_approval() {
        assert!(bypasses_approval("ask_user"));
        assert!(!bypasses_approval("shell"));
    }

    #[test]
    fn ask_user_extra_lands_in_allow_list_even_when_unselected() {
        let registry = fake_registry(&["read"]);
        let extras = vec![echo_entry("ask_user")];
        let runtime = registry.tool_runtime_with_policy_extras(
            Some(&[]),
            None,
            &crate::tools::policy::RunPolicy::default(),
            extras,
            None,
        );
        let gate = runtime.approval.expect("scoped gate");
        assert!(gate
            .policy()
            .allow_list
            .iter()
            .any(|name| name == tool_names::ASK_USER));
        assert!(!gate
            .policy()
            .confirm_list
            .iter()
            .any(|name| name == tool_names::ASK_USER));
    }

    #[test]
    fn runtime_with_allowed_marks_unchecked_for_confirm() {
        let registry = fake_registry(&["read", "shell"]);
        let runtime =
            registry.tool_runtime_with_extras(Some(&["read".to_string()]), None, Vec::new(), None);
        assert!(runtime.meta.contains_key("shell"), "未勾选工具仍须暴露");
        let gate = runtime.approval.expect("scoped gate");
        assert!(gate.policy().allow_list.iter().any(|name| name == "read"));
        assert!(gate
            .policy()
            .confirm_list
            .iter()
            .any(|name| name == "shell"));
    }

    struct FixedGate {
        approved: bool,
        policy: ToolPolicy,
    }

    #[async_trait::async_trait]
    impl ApprovalGate for FixedGate {
        fn policy(&self) -> &ToolPolicy {
            &self.policy
        }

        async fn request(
            &self,
            _call_id: &str,
            _tool_name: &str,
            _arguments: &Value,
            _reason: &str,
        ) -> bool {
            self.approved
        }
    }

    fn shell_registry_with_gate(approved: bool) -> ToolRegistry {
        let mut registry = fake_registry(&["shell"]);
        registry.set_gate(std::sync::Arc::new(FixedGate {
            approved,
            policy: ToolPolicy::default(),
        }));
        registry
    }

    #[tokio::test]
    async fn out_of_scope_shell_asks_the_user_instead_of_refusing() {
        let registry = shell_registry_with_gate(true);

        let value = registry
            .execute_with_policy(
                "shell",
                json!({ "command": "echo hi" }),
                Some(&["read".to_string()]),
            )
            .await
            .expect("用户允许后必须执行");

        assert_eq!(value, Value::String("ok".to_string()));
    }

    #[tokio::test]
    async fn out_of_scope_shell_alias_also_asks() {
        let registry = shell_registry_with_gate(true);

        assert!(registry
            .execute_with_policy(
                "bash",
                json!({ "command": "echo hi" }),
                Some(&["read".to_string()]),
            )
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn out_of_scope_shell_fails_only_after_user_rejects() {
        let registry = shell_registry_with_gate(false);

        let error = registry
            .execute_with_policy("shell", json!({}), Some(&["read".to_string()]))
            .await
            .expect_err("用户拒绝后必须失败");

        assert!(
            error.to_string().contains("用户拒绝了这次工具调用"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn empty_scope_without_gate_fails() {
        let registry = fake_registry(&["read"]);

        assert!(registry
            .execute_with_policy("read", json!({}), Some(&[]))
            .await
            .is_err());
    }

    #[tokio::test]
    async fn empty_scope_with_gate_asks_instead_of_refusing() {
        let mut registry = fake_registry(&["read"]);
        registry.set_gate(std::sync::Arc::new(FixedGate {
            approved: true,
            policy: ToolPolicy::default(),
        }));

        assert!(registry
            .execute_with_policy("read", json!({}), Some(&[]))
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn scope_matches_aliases_on_both_sides() {
        let registry = fake_registry(&["read"]);

        assert!(registry
            .execute_with_policy("read", json!({}), Some(&["read_file".to_string()]))
            .await
            .is_ok());
        assert!(registry
            .execute_with_policy("read_file", json!({}), Some(&["read".to_string()]))
            .await
            .is_ok());
    }

    #[test]
    fn category_of_puts_shell_controls_in_exec() {
        assert_eq!(category_of("shell_output"), "exec");
        assert_eq!(category_of("shell_kill"), "exec");
    }

    #[tokio::test]
    async fn background_shell_without_process_table_errors() {
        let mut registry = fake_registry(&[]);
        registry.register(
            tool_names::SHELL,
            crate::tools::convert::into_dynamic(crate::tools::shell::Shell::default()),
            true,
        );
        let error = registry
            .execute("shell", json!({ "command": "echo hi", "background": true }))
            .await
            .expect_err("未注入进程表时后台运行必须报错");
        assert!(error.to_string().contains("后台运行未启用"), "{error}");
    }

    #[tokio::test]
    async fn registry_binds_session_into_shell() {
        let dir = std::env::temp_dir().join(format!(
            "agent-registry-session-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        let procs = Arc::new(crate::tools::shell_process::ShellProcesses::new(
            dir.clone(),
        ));
        let mut registry = fake_registry(&[]);
        registry.register(
            tool_names::SHELL,
            crate::tools::convert::into_dynamic(crate::tools::shell::Shell::default()),
            true,
        );
        registry.set_shell_processes(procs.clone());
        #[cfg(windows)]
        let command = "Write-Output hi";
        #[cfg(unix)]
        let command = "printf 'hi\\n'";

        let _ = registry
            .execute_in_workspace_with_session(
                "shell",
                json!({ "command": command, "background": true }),
                None,
                Some(dir.as_path()),
                Some("s-9"),
            )
            .await
            .expect("后台启动");
        let list = procs.list();
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(list[0].session_id.as_deref(), Some("s-9"));
        procs.kill_all().await;
    }

    #[tokio::test]
    async fn scope_rejects_unregistered_names() {
        let registry = fake_registry(&["read"]);

        assert!(!registry.allowed_in_scope("no_such_tool", &["read".to_string()]));
        assert!(registry
            .execute_with_policy("no_such_tool", json!({}), Some(&["read".to_string()]))
            .await
            .is_err());
    }
}
