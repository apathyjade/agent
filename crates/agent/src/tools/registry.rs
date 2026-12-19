//! 工具注册表：注册、启用开关、别名解析与调用。
//!
//! 注册表只做**策略**：保存已构造好的 [`ToolEntry`]（动态工具 + footprint
//! 解析器）、维护启用状态与别名。工具的定义、参数校验与错误语义全部来自
//! Rig，注册表不重复实现。
//!
//! 约束：别名只做「名字 → 已注册工具名」的映射，不会隐式注册新工具。

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use crate::tools::base::{category_of, ToolInfo};
use crate::tools::convert::{into_dynamic, ToolEntry};
use crate::tools::rig_tools;
use agent_core::error::{AppError, Result};
use agent_llm::provider::{
    apply_workspace_trust, decide, ApprovalDecision, ApprovalGate, ToolPolicy, ToolPolicyMeta,
    ToolRuntime,
};

/// 工具别名表：把常见替代写法映射到已注册的工具名。
fn tool_aliases() -> HashMap<&'static str, &'static str> {
    let mut m = HashMap::new();
    // 文件类：旧名字拆到 rig-tools 的具体工具上。
    m.insert("read_file", "read");
    m.insert("read_text", "read");
    m.insert("write_file", "write");
    m.insert("edit_file", "edit");
    m.insert("read_directory", "list");
    m.insert("list_files", "list");
    m.insert("list_dir", "list");
    m.insert("delete_file", "delete");
    m.insert("move_file", "move");
    m.insert("rename", "move");
    m.insert("grep", "search");
    m.insert("rg", "search");
    // 执行类：旧 code_executor 统一落到 shell。
    m.insert("execute", "shell");
    m.insert("run", "shell");
    m.insert("bash", "shell");
    m.insert("sh", "shell");
    m.insert("python", "shell");
    m.insert("code_executor", "shell");
    m
}

/// 工具按需解析钩子（例如 MCP 按需连接）。
///
/// 注册表本身不发起连接：解析必须在**未持有注册表锁**时进行，否则连接流程
/// 里的工具注册会与调用方互锁。因此调用方先查注册表、放开锁，再调用本钩子。
#[async_trait::async_trait]
pub trait ToolResolver: Send + Sync {
    /// 尝试让 `name` 变得可用；返回 `true` 表示可以重新尝试调用。
    async fn resolve(&self, name: &str) -> bool;
}

/// 工具注册表，维护工具条目、启用状态、来源与别名。
///
/// 派生 `Clone` 用于在锁内取只读快照，放锁后再异步执行工具。
#[derive(Clone)]
pub struct ToolRegistry {
    tools: HashMap<String, ToolEntry>,
    enabled: HashMap<String, bool>,
    /// 来源标注：`builtin` 或 `mcp:<server>`。
    sources: HashMap<String, String>,
    /// 出厂默认启用状态，用于「恢复默认」。
    defaults: HashMap<String, bool>,
    aliases: HashMap<String, String>,
    /// 人工确认通道；`None` 表示不启用。
    gate: Option<Arc<dyn ApprovalGate>>,
    /// 具体审批服务（可包一层补会话归属）；`None` 表示没有可包装的实现。
    approval_service: Option<Arc<crate::tools::approval::ToolApprovalService>>,
    /// 默认工作区根目录：内置工具（文件类与 shell）始终绑定到它，
    /// 从不回退到进程 CWD（开发模式下那是 crates/desktop）。
    root: Option<std::path::PathBuf>,
    /// 子代理运行器；`None` 时不暴露 `subagent` 工具。
    subagent_runner: Option<Arc<dyn crate::tools::subagent::SubagentRunner>>,
    /// 后台 shell 进程表；注入后 shell 后台运行与两个控制工具才可用。
    shell_processes: Option<Arc<crate::tools::shell_process::ShellProcesses>>,
    /// 项目概况提供者；`None` 时工具返回未绑定错误。
    project_overview: Option<Arc<dyn crate::overview::ProjectOverviewProvider>>,
}

impl ToolRegistry {
    /// 创建注册表并注册全部内置工具（默认启用）。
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
        };

        for entry in rig_tools::tool_entries() {
            let name = entry.name();
            registry.register(&name, entry, true);
        }

        // 本地跨平台/网络/时间工具。
        registry.register(
            "shell",
            into_dynamic(crate::tools::shell::Shell::default()),
            true,
        );
        registry.register(
            "shell_output",
            into_dynamic(crate::tools::shell_control::ShellOutput::default()),
            true,
        );
        registry.register(
            "shell_kill",
            into_dynamic(crate::tools::shell_control::ShellKill::default()),
            true,
        );
        registry.register("fetch", into_dynamic(crate::tools::fetch::Fetch), true);
        registry.register("now", into_dynamic(crate::tools::now::Now), true);
        registry.register(
            "toolchain_status",
            into_dynamic(crate::tools::toolchain_status::ToolchainStatus),
            true,
        );
        registry.register(
            "project_overview",
            into_dynamic(crate::tools::project_overview::ProjectOverview::unbound()),
            true,
        );

        registry
    }

    /// 注册（或覆盖）一个内置工具，并设置其启用状态。
    pub fn register(&mut self, name: &str, entry: ToolEntry, enabled: bool) {
        self.insert_with_source(name, entry, enabled, "builtin");
    }

    /// 注册一个 MCP 工具，来源标为 `mcp:<server>`。
    pub fn register_mcp(&mut self, server: &str, name: &str, entry: ToolEntry, enabled: bool) {
        let source = format!("mcp:{}", server);
        self.insert_with_source(name, entry, enabled, &source);
    }

    /// 内部注册入口。
    fn insert_with_source(&mut self, name: &str, entry: ToolEntry, enabled: bool, source: &str) {
        self.tools.insert(name.to_string(), entry);
        self.enabled.insert(name.to_string(), enabled);
        self.sources.insert(name.to_string(), source.to_string());
        self.defaults.insert(name.to_string(), enabled);
    }

    /// 按配置刷新**内置**工具的启用状态。
    ///
    /// MCP 工具的启用状态由各自服务器配置决定，不能被这份列表覆盖。
    pub fn apply_builtin_enabled(&mut self, enabled_names: &[String]) {
        for (name, source) in &self.sources {
            if source == "builtin" {
                let enabled = enabled_names.iter().any(|item| item == name);
                self.enabled.insert(name.clone(), enabled);
            }
        }
    }

    /// 某个已注册工具当前是否启用（不解析别名）。
    pub fn is_enabled(&self, name: &str) -> bool {
        self.enabled.get(name).copied().unwrap_or(false)
    }

    /// 是否为内置工具（来源标记为 `builtin`）。
    pub fn is_builtin(&self, name: &str) -> bool {
        self.sources
            .get(name)
            .map(|s| s == "builtin")
            .unwrap_or(false)
    }

    /// 出厂是否默认启用；MCP 工具在注册时记为 true，重置不覆盖。
    pub fn default_enabled(&self, name: &str) -> bool {
        self.defaults.get(name).copied().unwrap_or(false)
    }

    /// 把内置工具恢复到出厂启用状态，返回重置后的内置启用名单。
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

    /// 注入人工确认通道。
    /// 设置默认工作区根目录（`None` 表示不绑定，仅供测试）。
    pub fn set_root(&mut self, root: Option<std::path::PathBuf>) {
        self.root = root;
    }

    /// 注入后台 shell 进程表；shell 后台分支与 `shell_output` / `shell_kill` 依赖它。
    pub fn set_shell_processes(&mut self, procs: Arc<crate::tools::shell_process::ShellProcesses>) {
        self.shell_processes = Some(procs);
    }

    pub fn set_gate(&mut self, gate: Arc<dyn ApprovalGate>) {
        self.gate = Some(gate);
    }

    /// 注入具体审批服务；设置后每次工具运行会包一层补上会话归属。
    pub fn set_approval_service(
        &mut self,
        service: Arc<crate::tools::approval::ToolApprovalService>,
    ) {
        self.approval_service = Some(service);
    }

    /// 本次运行使用的审批网关：能拿到会话时包一层，让事件带 `session_id`。
    fn session_gate(&self, session_id: Option<&str>) -> Option<Arc<dyn ApprovalGate>> {
        match (session_id, &self.approval_service) {
            (Some(session_id), Some(service)) => Some(Arc::new(
                crate::tools::approval::SessionApprovalGate::new(service.clone(), session_id),
            )),
            _ => self.gate.clone(),
        }
    }

    /// 注入项目概况提供者；注入后 `project_overview` 工具才可用。
    pub fn set_project_overview_provider(
        &mut self,
        provider: Arc<dyn crate::overview::ProjectOverviewProvider>,
    ) {
        self.project_overview = Some(provider);
    }

    /// 注入子代理运行器；注入后运行期可按会话构造 `subagent` 工具。
    pub fn set_subagent_runner(&mut self, runner: Arc<dyn crate::tools::subagent::SubagentRunner>) {
        self.subagent_runner = Some(runner);
    }

    /// 是否存在子代理运行器。
    pub fn has_subagent_runner(&self) -> bool {
        self.subagent_runner.is_some()
    }

    /// 为某个父会话构造 `subagent` 工具条目；未装配运行器时返回 `None`。
    ///
    /// `agents` 必须是**已按权限收窄**的 `(id, description)` 列表：
    /// 工具只会在这些 id 中选择，越权请求在工具层失败关闭。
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

    /// 组装交给 Rig 的工具集合与策略元数据。
    pub fn tool_runtime(&self, allowed: Option<&[String]>) -> ToolRuntime {
        self.tool_runtime_in(allowed, self.root.as_deref())
    }

    /// 同 [`Self::tool_runtime`]，但内置文件类工具与 shell 绑定到工作区 `base`。
    ///
    /// `base` 为 `None` 时与 `tool_runtime` 完全一致（相对路径走进程 CWD）。
    pub fn tool_runtime_in(&self, allowed: Option<&[String]>, base: Option<&Path>) -> ToolRuntime {
        let entries: Vec<ToolEntry> = self
            .active(None)
            .into_iter()
            .map(|entry| self.bind_entry(entry, base, None))
            .collect();
        let mut runtime = self.runtime_from(entries.clone(), base);
        if let Some(selection) = allowed {
            let policy = self.selection_policy(&entries, selection);
            runtime.approval = Some(Arc::new(crate::tools::policy::ScopedGate::new(
                self.gate.clone(),
                policy,
            )));
        }
        runtime
    }

    /// 同 [`Self::tool_runtime_in`]，但附带一个运行期临时工具（如 `subagent`）。
    ///
    /// 临时工具不经过启用开关与角色工具上限，可见性由构造它的一方收窄。
    pub fn tool_runtime_with_extra(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        extra: Option<ToolEntry>,
        session_id: Option<&str>,
    ) -> ToolRuntime {
        self.tool_runtime_with_extras(allowed, base, extra.into_iter().collect(), session_id)
    }

    /// 同 [`Self::tool_runtime_with_extra`]，但允许附带多个运行期临时工具。
    pub fn tool_runtime_with_extras(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        extras: Vec<ToolEntry>,
        session_id: Option<&str>,
    ) -> ToolRuntime {
        let entries: Vec<ToolEntry> = self
            .active(None)
            .into_iter()
            .map(|entry| self.bind_entry(entry, base, session_id))
            .chain(extras)
            .collect();
        let mut runtime = self.runtime_from(entries.clone(), base);
        let gate = self.session_gate(session_id);
        runtime.approval = match allowed {
            Some(selection) => {
                let policy = self.selection_policy(&entries, selection);
                Some(Arc::new(crate::tools::policy::ScopedGate::new(
                    gate, policy,
                )))
            }
            None => gate,
        };
        runtime
    }

    /// 同 [`Self::tool_runtime_in`]，但按运行级 [`RunPolicy`] 覆盖审批名单。
    ///
    /// 工具不再因 `Deny` 或未勾选而被移除：`Deny` 与 `Ask` 进入确认名单，
    /// 勾选且规则为 `Allow` 的工具进入放行名单；未命中规则按放行处理。
    pub fn tool_runtime_with_policy(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        policy: &crate::tools::policy::RunPolicy,
        extra: Option<ToolEntry>,
        session_id: Option<&str>,
    ) -> ToolRuntime {
        self.tool_runtime_with_policy_extras(
            allowed,
            base,
            policy,
            extra.into_iter().collect(),
            session_id,
        )
    }

    /// 同 [`Self::tool_runtime_with_policy`]，但允许附带多个运行期临时工具。
    ///
    /// `ask_user` 自身就是向用户提问的通道，不得再触发工具审批。
    pub fn tool_runtime_with_policy_extras(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        policy: &crate::tools::policy::RunPolicy,
        extras: Vec<ToolEntry>,
        session_id: Option<&str>,
    ) -> ToolRuntime {
        let mut entries = Vec::new();
        let mut allow_list = Vec::new();
        let mut confirm_list = Vec::new();

        for entry in self.active(None) {
            let name = entry.name();
            let selected = self.selected_for_policy(&name, allowed, policy.tools.as_deref());
            let effect = crate::tools::policy::effect_for(&policy.rules, &name, "*")
                .unwrap_or(crate::agents_catalog::agent_def::Effect::Allow);
            match effect {
                crate::agents_catalog::agent_def::Effect::Deny => confirm_list.push(name),
                crate::agents_catalog::agent_def::Effect::Ask => confirm_list.push(name),
                crate::agents_catalog::agent_def::Effect::Allow => {
                    if selected {
                        allow_list.push(name);
                    } else {
                        confirm_list.push(name);
                    }
                }
            }
            entries.push(self.bind_entry(entry, base, session_id));
        }

        // 运行期临时工具（如绑定父会话的 `subagent`）：可见性已由调用方收窄，
        // 这里只按勾选与工具级规则决定放行/确认，不参与角色工具上限。
        for entry in extras {
            let name = entry.name();
            let selected = match allowed {
                Some(selection) => self.matches_selection(&name, selection),
                None => true,
            };
            // `ask_user` 是向用户提问的通道，始终放行，不再叠加工具审批。
            if bypasses_approval(&name) {
                allow_list.push(name);
                entries.push(entry);
                continue;
            }
            match crate::tools::policy::effect_for(&policy.rules, &name, "*")
                .unwrap_or(crate::agents_catalog::agent_def::Effect::Allow)
            {
                crate::agents_catalog::agent_def::Effect::Deny
                | crate::agents_catalog::agent_def::Effect::Ask => confirm_list.push(name),
                crate::agents_catalog::agent_def::Effect::Allow => {
                    if selected {
                        allow_list.push(name);
                    } else {
                        confirm_list.push(name);
                    }
                }
            }
            entries.push(entry);
        }

        let mut runtime = self.runtime_from(entries, base);
        let gate = crate::tools::policy::ScopedGate::new(
            self.session_gate(session_id),
            ToolPolicy {
                allow_list,
                confirm_list,
            },
        );
        runtime.approval = Some(Arc::new(gate));
        runtime
    }

    /// 内置工具换成绑定工作区、进程表与会话的版本；MCP 工具原样返回。
    fn bind_entry(
        &self,
        entry: ToolEntry,
        base: Option<&Path>,
        session_id: Option<&str>,
    ) -> ToolEntry {
        let name = entry.name();
        if self.sources.get(&name).map(String::as_str) != Some("builtin") {
            return entry;
        }
        match name.as_str() {
            "shell" => into_dynamic(crate::tools::shell::Shell {
                base: base.map(Path::to_path_buf),
                procs: self.shell_processes.clone(),
                session_id: session_id.map(str::to_string),
            }),
            "shell_output" => into_dynamic(crate::tools::shell_control::ShellOutput {
                procs: self.shell_processes.clone(),
            }),
            "shell_kill" => into_dynamic(crate::tools::shell_control::ShellKill {
                procs: self.shell_processes.clone(),
            }),
            "project_overview" => into_dynamic(crate::tools::project_overview::ProjectOverview {
                provider: self.project_overview.clone(),
                workspace_root: base.map(Path::to_path_buf),
                session_id: session_id.map(str::to_string),
                gate: self.session_gate(session_id),
            }),
            _ => match base {
                Some(base) => rig_tools::workspace_entry(&name, base).unwrap_or(entry),
                None => entry,
            },
        }
    }

    /// 由已选定的条目组装 Rig 运行时与策略元数据。
    fn runtime_from(&self, entries: Vec<ToolEntry>, trusted_root: Option<&Path>) -> ToolRuntime {
        let mut tools = Vec::new();
        let mut meta = HashMap::new();

        for entry in entries {
            let definition = entry.tool.definition();
            let name = definition.name.as_str().to_string();
            let mut policy_meta = ToolPolicyMeta {
                annotations: definition.annotations,
                footprint: entry.footprint.clone(),
                trusted_root: trusted_root.map(Path::to_path_buf),
            };
            // shell 的绝对路径写入由自有函数审计（`Writes(Anything)` 会掩盖路径）。
            if name == "shell" {
                policy_meta.footprint = Some(std::sync::Arc::new(|v: &Value| {
                    v.get("command")
                        .and_then(|c| c.as_str())
                        .map(crate::tools::shell::extract_abs_paths)
                        .filter(|p| !p.is_empty())
                        .map(|p| {
                            rig::__core::tool::Touches::Writes(rig::__core::tool::Scope::Paths(p))
                        })
                }));
            }
            meta.insert(name, policy_meta);
            tools.push(entry.tool);
        }

        ToolRuntime {
            tools,
            meta: Arc::new(meta),
            approval: self.gate.clone(),
        }
    }

    /// 按名称查找工具。
    ///
    /// 依次尝试：精确匹配 → 别名 → 忽略大小写；都失败时返回错误。
    pub fn get(&self, name: &str) -> Result<ToolEntry> {
        // 先做精确匹配。
        if let Some(tool) = self.tools.get(name) {
            return Ok(tool.clone());
        }
        // 再查别名。
        if let Some(alias) = self.aliases.get(name) {
            if let Some(tool) = self.tools.get(alias) {
                return Ok(tool.clone());
            }
        }
        // 最后忽略大小写兜底。
        let lower = name.to_lowercase();
        for (key, tool) in &self.tools {
            if key.to_lowercase() == lower {
                return Ok(tool.clone());
            }
        }
        Err(AppError::Tool(format!("Tool '{}' not found", name)))
    }

    /// 解析别名后的规范注册名。
    pub fn canonical_name(&self, name: &str) -> Option<String> {
        if self.tools.contains_key(name) {
            return Some(name.to_string());
        }
        if let Some(target) = self.aliases.get(name) {
            if self.tools.contains_key(target) {
                return Some(target.clone());
            }
        }
        let lower = name.to_lowercase();
        self.tools
            .keys()
            .find(|key| key.to_lowercase() == lower)
            .cloned()
    }

    /// 当前启用的工具集合。
    ///
    /// 勾选列表只决定执行时是否免确认，未勾选工具仍需保留以便经用户确认后执行，
    /// 因此这里只按启用开关过滤。
    pub fn active(&self, _allowed: Option<&[String]>) -> Vec<ToolEntry> {
        self.tools
            .iter()
            .filter(|(name, _)| self.enabled.get(name.as_str()).copied().unwrap_or(false))
            .map(|(_, entry)| entry.clone())
            .collect()
    }

    /// 把生效的工具转成 Rig 的 [`DynamicTool`](rig::tool::DynamicTool)。
    ///
    /// 注册表存的是 [`ToolEntry`]，但交给 Rig 执行的只有其中的 `tool`——
    /// 执行形态保持唯一。
    pub fn to_rig_tools(&self, allowed: Option<&[String]>) -> Vec<rig::tool::DynamicTool> {
        self.active(allowed)
            .into_iter()
            .map(|entry| entry.tool)
            .collect()
    }

    /// 判断 `name` 是否落在给定白名单内。
    ///
    /// 两侧都先做别名归一（`read_file` → `read`），因此白名单可以沿用旧名。
    /// 未注册的名字一律视为「不在范围内」。
    pub fn allowed_in_scope(&self, name: &str, allowed: &[String]) -> bool {
        let Some(canonical) = self.canonical_name(name) else {
            return false;
        };
        allowed
            .iter()
            .any(|item| self.canonical_name(item).as_deref() == Some(canonical.as_str()))
    }

    /// 勾选判断：已注册名字走别名归一，未注册的临时工具按原名比较。
    fn matches_selection(&self, name: &str, selection: &[String]) -> bool {
        match self.canonical_name(name) {
            Some(canonical) => selection
                .iter()
                .any(|item| self.canonical_name(item).as_deref() == Some(canonical.as_str())),
            None => selection.iter().any(|item| item == name),
        }
    }

    /// 按勾选列表生成放行/确认名单：勾选放行，未勾选进入确认流程。
    fn selection_policy(&self, entries: &[ToolEntry], selection: &[String]) -> ToolPolicy {
        let mut allow_list = Vec::new();
        let mut confirm_list = Vec::new();
        for entry in entries {
            let name = entry.name();
            if self.matches_selection(&name, selection) {
                allow_list.push(name);
            } else {
                confirm_list.push(name);
            }
        }
        ToolPolicy {
            allow_list,
            confirm_list,
        }
    }

    /// 判断工具是否同时落在调用方勾选列表与角色工具上限内。
    fn selected_for_policy(
        &self,
        name: &str,
        allowed: Option<&[String]>,
        cap: Option<&[String]>,
    ) -> bool {
        let allowed_ok = allowed.map_or(true, |selection| self.matches_selection(name, selection));
        let cap_ok = cap.map_or(true, |cap| self.matches_selection(name, cap));
        allowed_ok && cap_ok
    }

    /// 以 JSON 对象调用工具，不施加调用期作用域限制。
    ///
    /// 返回 JSON 的工具直接解析；返回纯文本的工具则原样包成字符串。
    /// 不做「解析失败即报错」——工具输出形态本来就允许是文本。
    pub fn execute(
        &self,
        name: &str,
        input: Value,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_with_policy(name, input, None)
    }

    /// 带调用期作用域的调用：`allowed` 为 `None` 表示不限制。
    ///
    /// 这是 Rig 之外三条旁路（deep 路径、MCP 桥接、工作流）的唯一守门点：
    /// 工具名先归一别名再比对；未勾选时向审批网关请求确认，只有用户拒绝
    /// 或没有确认通道时才失败。
    pub fn execute_with_policy(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_with_policy_in_session(name, input, allowed, None)
    }

    /// 同 [`Self::execute_with_policy`]，但把会话归属透传给 shell。
    pub fn execute_with_policy_in_session(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        session_id: Option<&str>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_in_workspace_with_session(name, input, allowed, None, session_id)
    }

    /// 带工作区的调用：内置工具绑定到 `base`；`None` 时用默认根目录。
    pub fn execute_in_workspace(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        base: Option<&Path>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_in_workspace_with_session(name, input, allowed, base, None)
    }

    /// 同 [`Self::execute_in_workspace`]，但附带会话归属。
    pub fn execute_in_workspace_with_session(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        session_id: Option<&str>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        let denied = allowed.is_some_and(|list| !self.allowed_in_scope(name, list));
        let name_owned = name.to_string();
        let base_owned = base.map(Path::to_path_buf);
        let session_owned = session_id.map(str::to_string);
        async move {
            if denied {
                // 不做硬拒绝：未勾选的工具先问用户，只有用户拒绝才失败。
                if let Some(gate) = self.gate.as_ref() {
                    let call_id = format!("scope-{}", uuid::Uuid::new_v4());
                    let tool_name = self
                        .canonical_name(&name_owned)
                        .unwrap_or_else(|| name_owned.clone());
                    let reason = format!("工具 '{}' 未在当前勾选范围内，需要确认后执行", tool_name);
                    let approved = gate.request(&call_id, &tool_name, &input, &reason).await;
                    if approved {
                        return self
                            .run_entry(
                                &name_owned,
                                input,
                                base_owned.as_deref(),
                                session_owned.as_deref(),
                            )
                            .await;
                    }
                    return Err(AppError::ApprovalDenied(
                        "用户拒绝了这次工具调用".to_string(),
                    ));
                }
                return Err(AppError::Tool(format!(
                    "工具 '{}' 未在当前勾选范围内，需要人工确认后执行",
                    name_owned
                )));
            }
            self.run_entry(
                &name_owned,
                input,
                base_owned.as_deref(),
                session_owned.as_deref(),
            )
            .await
        }
    }

    /// 真正执行工具条目（审批闸门 + 运行 + 结果渲染）。
    async fn run_entry(
        &self,
        name: &str,
        input: Value,
        base: Option<&Path>,
        session_id: Option<&str>,
    ) -> Result<Value> {
        let name_owned = name.to_string();
        // deep 路径没有会话工作区，统一绑定到默认根目录，保证相对路径不落进程 CWD。
        let entry = match base.or(self.root.as_deref()) {
            Some(root) => self.bind_entry(self.get(&name_owned)?, Some(root), session_id),
            None => self.get(&name_owned)?,
        };

        // 审批闸门：deep 路径没有 Rig 的 dispatch hook，必须在注册表入口
        // 走同一套判定，否则同一条策略在两条路径上不一致。
        if let Some(gate) = &self.gate {
            let footprint = entry.footprint_for(&input);
            let definition = entry.tool.definition();
            match apply_workspace_trust(
                decide(
                    gate.policy(),
                    definition.name.as_str(),
                    &definition.annotations,
                    footprint.as_ref(),
                ),
                gate.policy(),
                definition.name.as_str(),
                footprint.as_ref(),
                base.or(self.root.as_deref()),
            ) {
                ApprovalDecision::Allow => {}
                ApprovalDecision::Confirm => {
                    let call_id = format!("deep-{}", uuid::Uuid::new_v4());
                    let approved = gate
                        .request(
                            &call_id,
                            definition.name.as_str(),
                            &input,
                            "这次工具调用可能修改数据，需要你确认",
                        )
                        .await;
                    if !approved {
                        return Err(AppError::ApprovalDenied(
                            "用户拒绝了这次工具调用".to_string(),
                        ));
                    }
                }
            }
        }

        let output = entry
            .tool
            .run(input)
            .await
            .map_err(|e| AppError::Tool(format!("工具 '{}' 执行失败：{}", name_owned, e)))?;

        let rendered = output.render();
        Ok(serde_json::from_str(&rendered).unwrap_or(Value::String(rendered)))
    }

    /// 工具目录：含真实描述、参数 schema 与风险注解，供前端与规划器使用。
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

    /// 列出所有工具及其启用状态（供前端展示）。
    pub fn list(&self) -> Vec<ToolInfo> {
        self.catalog()
    }

    /// 移除工具及其启用状态与来源记录。
    pub fn unregister(&mut self, name: &str) {
        self.tools.remove(name);
        self.enabled.remove(name);
        self.sources.remove(name);
        self.defaults.remove(name);
    }

    /// 判断某个名字是否已注册（不解析别名）。
    pub fn is_registered(&self, name: &str) -> bool {
        self.tools.contains_key(name)
    }

    /// 开关某个已注册的工具；未注册时返回错误。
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

/// 该工具是否自带用户交互通道、无需工具审批（目前仅 `ask_user`）。
fn bypasses_approval(name: &str) -> bool {
    name == "ask_user"
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_llm::provider::ToolPolicy;
    use rig::message::ToolName;
    use rig::tool::{DynamicTool, ToolExecutionError, ToolOutput};
    use serde_json::json;

    /// 构造一个不触碰外部世界的假工具：总是返回 `"ok"`。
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

    /// 只含指定工具的注册表，别名表与真实注册表一致。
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
        // MCP 的出厂默认恒为 true，启用与否由服务器配置决定。
        assert!(registry.default_enabled("srv__foo"));
        assert!(registry.is_builtin("read"));
        assert!(!registry.is_builtin("srv__foo"));
    }

    #[test]
    fn unknown_tool_names_fall_back_to_other() {
        assert_eq!(category_of("no_such_tool"), "other");
        assert_eq!(category_of("srv__foo"), "mcp");
        assert_eq!(category_of("project_overview"), "other");
    }

    /// 记录绑定信息的假项目概况提供者。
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
            .any(|name| name == "ask_user"));
        assert!(!gate
            .policy()
            .confirm_list
            .iter()
            .any(|name| name == "ask_user"));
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

    /// 固定答复的审批闸门。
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

        // 白名单用旧名，调用用新名。
        assert!(registry
            .execute_with_policy("read", json!({}), Some(&["read_file".to_string()]))
            .await
            .is_ok());
        // 调用用旧名，白名单用新名。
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
            "shell",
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
            "shell",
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
