//! 思考 worker：只做纯 LLM 推理，不接触任何外部工具。
//!
//! 适合需要结构化分析的子任务；系统提示词强制按「问题分析 → 上下文 →
//! 方案比较 → 选定方案 → 执行计划」的步骤输出。

use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::workers::{SubTask, WorkerAgent, WorkerKind, WorkerResult};
use agent_core::error::Result;
use agent_core::prompts::{ids, snapshot, PromptCatalog, PromptStore};
use agent_llm::provider::ProviderRegistry;

/// 5 步推理骨架：Thinker 与规划器共用同一份文本，避免两份提示词漂移。
pub(crate) const COT_STEPS: &str = r#"[STEP 1: Problem Analysis]
Analyze what the user truly needs. Identify implicit requirements, constraints, and success criteria.

[STEP 2: Context Gathering]
What information do I need? What do I already know? What assumptions am I making?

[STEP 3: Approach Exploration]
Consider 2-3 approaches. Evaluate trade-offs for each. Identify risks and unknowns.

[STEP 4: Selected Approach]
Choose the best approach. Justify the choice. Define success criteria.

[STEP 5: Execution Plan]
Step-by-step plan with clear checkpoints. Note parallelization opportunities."#;

/// Thinker 的系统提示：推理骨架 + 输出要求；正文来自提示词目录。
fn cot_system_prompt(catalog: &PromptCatalog) -> String {
    catalog
        .get(ids::ROLE_THINKER)
        .replace("{{cot_steps}}", catalog.get(ids::ROLE_COT_STEPS))
}

/// 深度推理 worker。
pub struct ThinkerWorker {
    providers: Arc<Mutex<ProviderRegistry>>,
    prompts: PromptStore,
}

impl ThinkerWorker {
    /// 用共享的 provider 注册表构造 worker。
    pub fn new(providers: Arc<Mutex<ProviderRegistry>>) -> Self {
        Self {
            providers,
            prompts: agent_core::prompts::builtin_store(),
        }
    }

    /// 注入提示词快照句柄；热加载后下次执行自动读到新正文。
    pub fn with_prompts(mut self, prompts: PromptStore) -> Self {
        self.prompts = prompts;
        self
    }
}

#[async_trait]
impl WorkerAgent for ThinkerWorker {
    fn kind(&self) -> WorkerKind {
        WorkerKind::Thinker
    }

    fn description(&self) -> &str {
        "Deep reasoning and chain-of-thought analysis. No external tools — pure LLM thinking."
    }

    async fn execute(&self, task: SubTask) -> Result<WorkerResult> {
        let start = std::time::Instant::now();

        let catalog = snapshot(&self.prompts);
        let system_prompt = if let Some(ctx) = &task.context {
            format!(
                "{}\n\nAdditional context:\n{}",
                cot_system_prompt(&catalog),
                serde_json::to_string_pretty(ctx).unwrap_or_default()
            )
        } else {
            cot_system_prompt(&catalog)
        };

        let content = {
            let registry = self.providers.lock().await;
            let provider = registry.resolve(task.model_id.as_deref())?;
            provider.prompt(&system_prompt, &task.instruction).await?
        };

        Ok(WorkerResult {
            worker: WorkerKind::Thinker,
            task_id: task.id,
            content,
            metadata: None,
            duration_ms: Some(start.elapsed().as_millis() as u64),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_thinker_kind() {
        let providers = Arc::new(Mutex::new(agent_llm::provider::ProviderRegistry::new(&[])));
        let worker = ThinkerWorker::new(providers);
        assert_eq!(worker.kind(), WorkerKind::Thinker);
        assert!(!worker.description().is_empty());
    }
}
