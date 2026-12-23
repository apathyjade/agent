//! `remember` 工具：把一条长期记忆追加到当前记忆源（内置文件或 MCP 桥）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

use agent_core::error::Result;
use agent_core::tool_names;

/// `remember` 工具参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RememberArgs {
    /// 要记住的内容。
    pub content: String,
}

/// 记忆写入通道：由上层（api）注入具体实现（文件 provider 或 MCP 桥）。
#[async_trait::async_trait]
pub trait MemoryWriter: Send + Sync {
    /// 追加一条记忆；`workspace` 为当前会话工作区。
    async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;
}

/// `remember` 工具；绑定写入通道与工作区后由模型调用。
#[derive(Clone, Default)]
pub struct Remember {
    pub writer: Option<Arc<dyn MemoryWriter>>,
    pub workspace_root: Option<PathBuf>,
}

impl Remember {
    /// 构造未绑定写入通道的占位实例，仅供注册表目录展示。
    pub fn unbound() -> Self {
        Self::default()
    }
}

impl Tool for Remember {
    const NAME: &'static str = tool_names::REMEMBER;
    type Args = RememberArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "Append a durable memory entry for future sessions".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<RememberArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Remember")
            .with_read_only(false)
            .with_destructive(false)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> std::result::Result<Self::Output, Self::Error> {
        let writer = self
            .writer
            .as_ref()
            .ok_or_else(|| ToolExecutionError::other("memory service is not ready"))?;
        writer
            .remember(&args.content, self.workspace_root.as_deref())
            .await
            .map_err(|error| ToolExecutionError::other(error.to_string()))?;
        Ok("memory saved".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// 记录调用的测试写入器。
    struct RecordingWriter {
        calls: Mutex<Vec<(String, Option<PathBuf>)>>,
    }

    #[async_trait::async_trait]
    impl MemoryWriter for RecordingWriter {
        async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()> {
            let mut calls = self.calls.lock().expect("lock");
            calls.push((content.to_string(), workspace.map(Path::to_path_buf)));
            Ok(())
        }
    }

    #[tokio::test]
    async fn unbound_writer_errors() {
        let tool = Remember::unbound();
        let error = tool
            .call(
                &mut ToolContext::new(),
                RememberArgs {
                    content: "x".to_string(),
                },
            )
            .await
            .expect_err("unbound");
        assert!(error.to_string().contains("not ready"), "{error}");
    }

    #[tokio::test]
    async fn writer_receives_content_and_workspace() {
        let writer = Arc::new(RecordingWriter {
            calls: Mutex::new(Vec::new()),
        });
        let tool = Remember {
            writer: Some(writer.clone()),
            workspace_root: Some(PathBuf::from("ws")),
        };
        let out = tool
            .call(
                &mut ToolContext::new(),
                RememberArgs {
                    content: "note".to_string(),
                },
            )
            .await
            .expect("call");
        assert!(out.contains("saved"), "{out}");
        let calls = writer.calls.lock().expect("lock");
        assert_eq!(
            calls.as_slice(),
            &[("note".to_string(), Some(PathBuf::from("ws")))]
        );
    }
}
