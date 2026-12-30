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
    pub fn tool_runtime(&self, allowed: Option<&[String]>) -> ToolRuntime {
        self.tool_runtime_in(allowed, self.root.as_deref())
    }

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

    pub fn tool_runtime_with_extra(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        extra: Option<ToolEntry>,
        session_id: Option<&str>,
    ) -> ToolRuntime {
        self.tool_runtime_with_extras(allowed, base, extra.into_iter().collect(), session_id)
    }

    pub fn tool_runtime_with_extras(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        extras: Vec<ToolEntry>,
        session_id: Option<&str>,
    ) -> ToolRuntime {
        self.tool_runtime_with_extras_linked(allowed, base, extras, session_id, None)
    }

    pub fn tool_runtime_with_extras_linked(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        extras: Vec<ToolEntry>,
        session_id: Option<&str>,
        linked_mcp: Option<&[String]>,
    ) -> ToolRuntime {
        let entries: Vec<ToolEntry> = self
            .active_for_linked_mcp(linked_mcp)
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

    pub fn tool_runtime_with_policy_extras(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        policy: &crate::tools::policy::RunPolicy,
        extras: Vec<ToolEntry>,
        session_id: Option<&str>,
    ) -> ToolRuntime {
        self.tool_runtime_with_policy_extras_linked(allowed, base, policy, extras, session_id, None)
    }

    pub fn tool_runtime_with_policy_extras_linked(
        &self,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        policy: &crate::tools::policy::RunPolicy,
        extras: Vec<ToolEntry>,
        session_id: Option<&str>,
        linked_mcp: Option<&[String]>,
    ) -> ToolRuntime {
        let mut entries = Vec::new();
        let mut allow_list = Vec::new();
        let mut confirm_list = Vec::new();

        for entry in self.active_for_linked_mcp(linked_mcp) {
            let name = entry.name();
            let selected = self.selected_for_policy(&name, allowed, policy.tools.as_deref());
            match crate::tools::policy::decide_for_rules(&policy.rules, &name, selected) {
                ApprovalDecision::Allow => allow_list.push(name),
                ApprovalDecision::Confirm => confirm_list.push(name),
            }
            entries.push(self.bind_entry(entry, base, session_id));
        }

        for entry in extras {
            let name = entry.name();
            let selected = match allowed {
                Some(selection) => self.matches_selection(&name, selection),
                None => true,
            };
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

    pub fn active(&self, _allowed: Option<&[String]>) -> Vec<ToolEntry> {
        self.tools
            .iter()
            .filter(|(name, _)| self.enabled.get(name.as_str()).copied().unwrap_or(false))
            .map(|(_, entry)| entry.clone())
            .collect()
    }

    pub fn active_for_linked_mcp(&self, linked: Option<&[String]>) -> Vec<ToolEntry> {
        let linked = match linked {
            Some(names) if !names.is_empty() => names,
            _ => return self.active(None),
        };
        self.tools
            .iter()
            .filter(|(name, _)| {
                if !self.enabled.get(name.as_str()).copied().unwrap_or(false) {
                    return false;
                }
                match self.sources.get(name.as_str()).map(String::as_str) {
                    Some(source) => match source.strip_prefix("mcp:") {
                        Some(server) => linked.iter().any(|item| item.eq_ignore_ascii_case(server)),
                        None => true,
                    },
                    None => true,
                }
            })
            .map(|(_, entry)| entry.clone())
            .collect()
    }

    pub fn to_rig_tools(&self, allowed: Option<&[String]>) -> Vec<rig::tool::DynamicTool> {
        self.active(allowed)
            .into_iter()
            .map(|entry| entry.tool)
            .collect()
    }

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
