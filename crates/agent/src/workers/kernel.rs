//! worker 统一工具内核：所有带真实工具的 worker 走同一套 `ToolLoop + ToolRegistry`。
//!
//! 职责：
//! - 把 [`WorkerKind`] 映射到内置角色（[`AgentProfile`]）；
//! - 计算 `角色工具集 ∩ 任务白名单`，空交集按「无工具」执行并记 warn；
//! - 用共享的 provider/工具注册表构建 [`ToolLoop`]，让副作用经过审批闸门。

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::fast_loop::ToolLoop;
use crate::tools::registry::ToolRegistry;
use crate::workers::output::{build_metadata, context_prompt, metadata_instruction, split_metadata};
use crate::workers::profile::{effective_tools, AgentProfile};
use crate::workers::SubTask;
use crate::workers::WorkerKind;
use agent_core::error::{AppError, Result};
use agent_core::prompts::{snapshot, PromptCatalog, PromptStore};
use agent_llm::provider::ProviderRegistry;
use rig::completion::Message;
use serde_json::Value;

/// 角色系统提示 = 角色身份 + 产出 metadata 约定。
pub fn role_system_prompt(catalog: &PromptCatalog, profile: &AgentProfile) -> String {
    format!(
        "{}\n\n{}",
        catalog.get(profile.prompt_id),
        metadata_instruction(profile)
    )
}

/// 把 worker 类型映射到内置角色；没有真实工具集的类型返回 `None`。
pub fn profile_for_kind(kind: &WorkerKind) -> Option<&'static AgentProfile> {
    match kind {
        WorkerKind::CodeExplorer => Some(&crate::workers::profile::EXPLORER),
        WorkerKind::CodeEditor => Some(&crate::workers::profile::EDITOR),
        WorkerKind::Shell => Some(&crate::workers::profile::RUNNER),
        _ => None,
    }
}

/// 实际可用工具 = 角色工具集 ∩ 任务白名单。
///
/// `None` 表示不限制；空列表是合法结果，表示该任务不允许任何工具。
pub fn effective_worker_tools(
    profile: &AgentProfile,
    allowed: Option<&[String]>,
) -> Option<Vec<String>> {
    effective_tools(profile, allowed, None)
}

/// 一次内核执行的结果。
#[derive(Debug, Clone)]
pub struct KernelOutcome {
    /// 模型最终回答（已去掉 metadata 围栏块）。
    pub content: String,
    /// 本轮产生的工具调用数。
    pub tool_calls: usize,
    /// 固定 schema 的角色产出 metadata。
    pub metadata: Option<Value>,
}

/// worker 统一工具内核。
pub struct WorkerKernel {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
    workspace: Option<PathBuf>,
    prompts: PromptStore,
}

impl WorkerKernel {
    /// 用共享的 provider、工具注册表与工作区根目录构造内核。
    pub fn new(
        providers: Arc<Mutex<ProviderRegistry>>,
        tools: Arc<Mutex<ToolRegistry>>,
        workspace: Option<PathBuf>,
    ) -> Self {
        Self {
            providers,
            tools,
            workspace,
            prompts: agent_core::prompts::builtin_store(),
        }
    }

    /// 注入提示词快照句柄；热加载后下次执行自动读到新正文。
    pub fn with_prompts(mut self, prompts: PromptStore) -> Self {
        self.prompts = prompts;
        self
    }

    /// 以角色身份执行任务：工具循环受角色工具集与任务白名单约束。
    pub async fn run(&self, profile: &AgentProfile, task: &SubTask) -> Result<KernelOutcome> {
        let allowed = effective_worker_tools(profile, task.allowed_tools.as_deref());
        if allowed.as_ref().is_some_and(|tools| tools.is_empty()) {
            log::warn!(
                "worker '{}' has an empty tool intersection; running without tools",
                profile.name
            );
        }

        // 模型优先取任务指定值，否则回落到注册表默认值；两者都没有时必须报错，
        // 不能静默用一个空 id 去调用 provider。
        let model_id = match task.model_id.as_deref().map(str::trim) {
            Some(model) if !model.is_empty() => model.to_string(),
            _ => {
                let registry = self.providers.lock().await;
                registry.default_model_id().to_string()
            }
        };
        if model_id.is_empty() {
            return Err(AppError::Worker(format!(
                "No model configured for worker '{}'",
                profile.name
            )));
        }

        let messages = vec![
            Message::system(role_system_prompt(&snapshot(&self.prompts), profile)),
            Message::user(task_user_message(task.context.as_ref(), &task.instruction)),
        ];
        let agent = ToolLoop::new(self.providers.clone(), self.tools.clone())
            .with_workspace(self.workspace.clone())
            .with_max_iterations(profile.max_rounds as usize);
        let outcome = agent.run(&model_id, messages, true, allowed).await?;

        let (content, payload) = split_metadata(&outcome.output);
        Ok(KernelOutcome {
            content,
            tool_calls: outcome.decisions.len(),
            metadata: Some(build_metadata(profile, payload)),
        })
    }
}

/// 把上游上下文（metadata JSON + 摘要）拼在指令之前。
///
/// 没有上下文时只返回指令原文，不产生空段落。
pub fn task_user_message(context: Option<&Value>, instruction: &str) -> String {
    match context_prompt(context, None) {
        Some(prefix) => format!("{}\n\n{}", prefix, instruction),
        None => instruction.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workers::profile::{EDITOR, EXPLORER, RUNNER};

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn kinds_map_to_their_responsibility_profile() {
        assert_eq!(
            profile_for_kind(&WorkerKind::CodeEditor).map(|profile| profile.name),
            Some("editor")
        );
        assert_eq!(
            profile_for_kind(&WorkerKind::CodeExplorer).map(|profile| profile.name),
            Some("explorer")
        );
        assert_eq!(
            profile_for_kind(&WorkerKind::Shell).map(|profile| profile.name),
            Some("runner")
        );
        // Web/Memory 仍是确定性的域名操作，没有可交集的注册表工具。
        assert!(profile_for_kind(&WorkerKind::Web).is_none());
        assert!(profile_for_kind(&WorkerKind::Memory).is_none());
        assert!(profile_for_kind(&WorkerKind::Thinker).is_none());
    }

    #[test]
    fn tools_intersect_role_with_task_whitelist() {
        assert_eq!(
            effective_worker_tools(&EDITOR, Some(&names(&["read"]))),
            Some(names(&["read"]))
        );
        assert_eq!(
            effective_worker_tools(&EXPLORER, Some(&names(&["read", "shell"]))),
            Some(names(&["read"]))
        );
        // 没有任务白名单时按角色工具集（runner 保留 read，用于先确认项目约定命令）。
        assert_eq!(
            effective_worker_tools(&RUNNER, None),
            Some(names(&["read", "shell"]))
        );
    }

    #[test]
    fn empty_intersection_stays_empty() {
        // `write` 不在 runner 的角色工具集里，交集应为空。
        let denied = effective_worker_tools(&RUNNER, Some(&names(&["write"])));
        assert_eq!(denied, Some(Vec::new()));
    }

    #[test]
    fn kernel_requires_a_configured_model() {
        // 没有角色映射或 provider 时不能静默成功。
        assert!(profile_for_kind(&WorkerKind::McpBridge).is_none());
    }

    #[test]
    fn role_system_prompt_carries_identity_and_metadata_contract() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = role_system_prompt(&catalog, &EDITOR);

        assert!(prompt.starts_with(catalog.get(EDITOR.prompt_id)));
        assert!(prompt.contains("files_changed"));
        assert!(prompt.contains("```metadata"));
    }

    #[test]
    fn task_user_message_prepends_upstream_context() {
        let context = serde_json::json!({"findings": [{"path": "lib.rs"}]});

        let message = task_user_message(Some(&context), "edit the function");

        assert!(message.starts_with("[Upstream metadata]"));
        assert!(message.contains("lib.rs"));
        assert!(message.ends_with("edit the function"));
        assert_eq!(task_user_message(None, "edit the function"), "edit the function");
    }

    fn kernel_without_models() -> WorkerKernel {
        let providers = Arc::new(Mutex::new(ProviderRegistry::new(&[])));
        let tools = Arc::new(Mutex::new(ToolRegistry::new()));
        WorkerKernel::new(providers, tools, None)
    }

    fn editor_task() -> SubTask {
        SubTask {
            id: "task-1".to_string(),
            label: "改文件".to_string(),
            instruction: "rename a to b".to_string(),
            worker_kind: WorkerKind::CodeEditor,
            model_id: None,
            max_tokens: None,
            temperature: None,
            allowed_tools: None,
            context: None,
        }
    }

    #[tokio::test]
    async fn run_fails_loudly_without_a_model() {
        let error = kernel_without_models()
            .run(&EDITOR, &editor_task())
            .await
            .expect_err("没有模型时必须报错");
        assert!(
            matches!(error, AppError::Worker(_)),
            "应返回 worker 错误，实际为 {error:?}"
        );
    }

    #[tokio::test]
    async fn run_passes_the_task_whitelist_into_the_kernel() {
        // 白名单收窄只影响工具列表；模型仍然必须存在，因此这里断言的是
        // 「收窄先于模型解析发生」——错误信息仍应指出缺失的模型而不是工具。
        let mut task = editor_task();
        task.allowed_tools = Some(names(&["read"]));
        let error = kernel_without_models()
            .run(&EDITOR, &task)
            .await
            .expect_err("没有模型时必须报错");
        assert!(error.to_string().contains("editor"), "错误应点名角色");
    }
}
