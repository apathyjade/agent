//! 代码编辑 worker：通过统一工具内核，用注册表里的文件工具完成任务。
//!
//! 本模块不再解析 `@@command`；指令原文交给模型，副作用一律经过
//! [`crate::tools::registry::ToolRegistry`] 的审批闸门。

use async_trait::async_trait;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::tools::registry::ToolRegistry;
use crate::workers::kernel::WorkerKernel;
use crate::workers::profile::EDITOR;
use crate::workers::{SubTask, WorkerAgent, WorkerKind, WorkerResult};
use agent_core::error::Result;
use agent_core::prompts::PromptStore;
use agent_llm::provider::ProviderRegistry;

/// 代码编辑 worker。
pub struct CodeEditorWorker {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
    workspace_root: Arc<Mutex<Option<String>>>,
    prompts: PromptStore,
}

impl CodeEditorWorker {
    /// 创建 worker；工作区根目录在调用 [`Self::set_workspace_root`] 之前为空。
    pub fn new(providers: Arc<Mutex<ProviderRegistry>>, tools: Arc<Mutex<ToolRegistry>>) -> Self {
        Self {
            providers,
            tools,
            workspace_root: Arc::new(Mutex::new(None)),
            prompts: agent_core::prompts::builtin_store(),
        }
    }

    /// 注入提示词快照句柄；热加载后下次执行自动读到新正文。
    pub fn with_prompts(mut self, prompts: PromptStore) -> Self {
        self.prompts = prompts;
        self
    }

    /// 设置工作区根目录，文件工具的路径都以它为基准。
    pub async fn set_workspace_root(&self, root: String) {
        *self.workspace_root.lock().await = Some(root);
    }
}

#[async_trait]
impl WorkerAgent for CodeEditorWorker {
    fn kind(&self) -> WorkerKind {
        WorkerKind::CodeEditor
    }

    fn description(&self) -> &str {
        "Edits files using read, write, create, delete, and rename operations."
    }

    async fn execute(&self, task: SubTask) -> Result<WorkerResult> {
        let start = std::time::Instant::now();
        let workspace = self
            .workspace_root
            .lock()
            .await
            .as_ref()
            .map(PathBuf::from);

        let kernel = WorkerKernel::new(self.providers.clone(), self.tools.clone(), workspace)
            .with_prompts(self.prompts.clone());
        let outcome = kernel.run(&EDITOR, &task).await?;

        Ok(WorkerResult {
            worker: WorkerKind::CodeEditor,
            task_id: task.id,
            content: outcome.content,
            metadata: outcome.metadata,
            duration_ms: Some(start.elapsed().as_millis() as u64),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_code_editor_kind() {
        let providers = Arc::new(Mutex::new(ProviderRegistry::new(&[])));
        let tools = Arc::new(Mutex::new(ToolRegistry::new()));
        let worker = CodeEditorWorker::new(providers, tools);
        assert_eq!(worker.kind(), WorkerKind::CodeEditor);
    }
}
