//! 运行时组合装配：按作用域/策略构造 ToolRuntime 与内置工具绑定。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use agent_core::tool_names;
use agent_llm::provider::{ApprovalDecision, ToolPolicy, ToolPolicyMeta, ToolRuntime};

use crate::tools::convert::{into_dynamic, ToolEntry};
use crate::tools::rig_tools;

use super::gates::bypasses_approval;
use super::ToolRegistry;

impl ToolRegistry {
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
            match crate::tools::policy::decide_for_rules(&policy.rules, &name, selected) {
                ApprovalDecision::Allow => allow_list.push(name),
                ApprovalDecision::Confirm => confirm_list.push(name),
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
            match crate::tools::policy::decide_for_rules(&policy.rules, &name, selected) {
                ApprovalDecision::Allow => allow_list.push(name),
                ApprovalDecision::Confirm => confirm_list.push(name),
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
    pub(super) fn bind_entry(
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
            tool_names::SHELL => into_dynamic(crate::tools::shell::Shell {
                base: base.map(Path::to_path_buf),
                procs: self.shell_processes.clone(),
                session_id: session_id.map(str::to_string),
            }),
            tool_names::SHELL_OUTPUT => into_dynamic(crate::tools::shell_control::ShellOutput {
                procs: self.shell_processes.clone(),
            }),
            tool_names::SHELL_KILL => into_dynamic(crate::tools::shell_control::ShellKill {
                procs: self.shell_processes.clone(),
            }),
            tool_names::PROJECT_OVERVIEW => {
                into_dynamic(crate::tools::project_overview::ProjectOverview {
                    provider: self.project_overview.clone(),
                    workspace_root: base.map(Path::to_path_buf),
                    session_id: session_id.map(str::to_string),
                    gate: self.session_gate(session_id),
                })
            }
            tool_names::REMEMBER => into_dynamic(crate::tools::remember::Remember {
                writer: self.memory_writer.clone(),
                workspace_root: base.map(Path::to_path_buf),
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
            if name == tool_names::SHELL {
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
}
