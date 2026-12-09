//! `subagent` 工具：让模型按 description 自选子代理，交给运行器后台执行。
//!
//! 工具本身不执行 agent：它只持有 [`SubagentRunner`]，把「启动哪个 agent、
//! 干什么」原样转交。真正的子会话创建、后台调度与回报由 `api` 层实现，
//! 因此本模块可以在不依赖上层的前提下单测参数校验与权限收窄。

use std::sync::Arc;

use async_trait::async_trait;
use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 启动子代理的请求；`parent_session_id` 由运行期工具实例绑定，模型不可指定。
#[derive(Debug, Clone)]
pub struct SubagentRequest {
    pub parent_session_id: String,
    pub agent_id: String,
    pub prompt: String,
    /// 续跑已有子任务时由模型回传；`None` 表示新建子会话。
    pub task_id: Option<String>,
}

/// 启动成功后返回给模型的句柄。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentSpawn {
    pub task_id: String,
    pub session_id: String,
}

/// 子代理运行器：由上层实现，负责子会话与后台执行。
#[async_trait]
pub trait SubagentRunner: Send + Sync {
    /// 启动（或续跑）一个子代理任务，立即返回句柄，不等待执行完成。
    async fn run(
        &self,
        request: SubagentRequest,
    ) -> agent_core::error::Result<SubagentSpawn>;
}

/// `subagent` 工具参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubagentArgs {
    /// 目标 agent id，必须是描述中列出的可见项。
    pub agent: String,
    /// 交给子代理的任务说明。
    pub prompt: String,
    /// 之前启动返回的 task id；提供时续跑同一子会话。
    #[serde(default)]
    pub task_id: Option<String>,
}

/// 运行期绑定父会话与可用 agent 列表的 `subagent` 工具。
#[derive(Clone)]
pub struct Subagent {
    runner: Arc<dyn SubagentRunner>,
    parent_session_id: String,
    /// 经权限收窄后的可见 `(id, description)`。
    agents: Arc<Vec<(String, String)>>,
}

impl Subagent {
    /// 用运行期上下文构造工具实例。
    pub fn new(
        runner: Arc<dyn SubagentRunner>,
        parent_session_id: impl Into<String>,
        agents: Vec<(String, String)>,
    ) -> Self {
        Self {
            runner,
            parent_session_id: parent_session_id.into(),
            agents: Arc::new(agents),
        }
    }

    /// 解析模型给出的 id；大小写不敏感，未知时返回错误（失败关闭）。
    fn resolve(&self, requested: &str) -> Result<&str, ToolExecutionError> {
        let requested = requested.trim();
        if self.agents.is_empty() {
            return Err(ToolExecutionError::other(
                "subagent is not allowed in this run".to_string(),
            ));
        }
        self.agents
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(requested))
            .map(|(id, _)| id.as_str())
            .ok_or_else(|| {
                let available: Vec<&str> = self.agents.iter().map(|(id, _)| id.as_str()).collect();
                ToolExecutionError::other(format!(
                    "unknown subagent '{requested}'; available: {}",
                    available.join(", ")
                ))
            })
    }
}

impl Tool for Subagent {
    const NAME: &'static str = "subagent";
    type Args = SubagentArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        let mut text = String::from(
            "Start a subagent for a self-contained task. The subagent runs in its own \
             session and reports back when idle; this call returns immediately with a \
             task id.\n\nAvailable subagents:\n",
        );
        for (id, description) in self.agents.iter() {
            text.push_str(&format!("- {id}: {description}\n"));
        }
        text
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<SubagentArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Subagent")
            .with_read_only(false)
            .with_destructive(false)
            .with_open_world(true)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let agent_id = self.resolve(&args.agent)?.to_string();
        if args.prompt.trim().is_empty() {
            return Err(ToolExecutionError::other(
                "prompt must not be empty".to_string(),
            ));
        }

        let spawn = self
            .runner
            .run(SubagentRequest {
                parent_session_id: self.parent_session_id.clone(),
                agent_id,
                prompt: args.prompt,
                task_id: args.task_id,
            })
            .await
            .map_err(|error| ToolExecutionError::other(error.to_string()))?;

        serde_json::to_string(&spawn).map_err(|error| {
            ToolExecutionError::other(format!("failed to serialize spawn handle: {error}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// 记录调用并返回固定句柄的替身。
    #[derive(Default)]
    struct StubRunner {
        calls: Mutex<Vec<SubagentRequest>>,
    }

    #[async_trait]
    impl SubagentRunner for StubRunner {
        async fn run(
            &self,
            request: SubagentRequest,
        ) -> agent_core::error::Result<SubagentSpawn> {
            self.calls.lock().expect("lock").push(request);
            Ok(SubagentSpawn {
                task_id: "task-1".to_string(),
                session_id: "child-1".to_string(),
            })
        }
    }

    fn tool(runner: Arc<StubRunner>) -> Subagent {
        Subagent::new(
            runner,
            "parent-1",
            vec![
                ("reviewer".to_string(), "审查代码".to_string()),
                ("explorer".to_string(), "查找证据".to_string()),
            ],
        )
    }

    #[test]
    fn description_lists_visible_agents() {
        let tool = tool(Arc::new(StubRunner::default()));
        let description = tool.description();
        assert!(description.contains("reviewer: 审查代码"));
        assert!(description.contains("explorer: 查找证据"));
    }

    #[test]
    fn schema_requires_agent_and_prompt() {
        let schema = rig::__core::tool::args_schema::<SubagentArgs>();
        let required = schema
            .get("required")
            .and_then(|value| value.as_array())
            .expect("required list");
        assert!(required.iter().any(|item| item == "agent"));
        assert!(required.iter().any(|item| item == "prompt"));
        assert!(!required.iter().any(|item| item == "task_id"));
    }

    #[tokio::test]
    async fn rejects_unknown_agent_without_calling_runner() {
        let runner = Arc::new(StubRunner::default());
        let tool = tool(runner.clone());
        let error = tool
            .call(
                &mut ToolContext::new(),
                SubagentArgs {
                    agent: "ghost".to_string(),
                    prompt: "do".to_string(),
                    task_id: None,
                },
            )
            .await
            .expect_err("unknown agent must fail");
        assert!(error.to_string().contains("unknown subagent"));
        assert!(runner.calls.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn disabled_run_fails_closed() {
        let runner = Arc::new(StubRunner::default());
        let tool = Subagent::new(runner.clone(), "parent-1", Vec::new());
        let error = tool
            .call(
                &mut ToolContext::new(),
                SubagentArgs {
                    agent: "reviewer".to_string(),
                    prompt: "do".to_string(),
                    task_id: None,
                },
            )
            .await
            .expect_err("empty allow list must fail");
        assert!(error.to_string().contains("not allowed"));
        assert!(runner.calls.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn forwards_request_and_returns_handle() {
        let runner = Arc::new(StubRunner::default());
        let tool = tool(runner.clone());
        let output = tool
            .call(
                &mut ToolContext::new(),
                SubagentArgs {
                    agent: "Reviewer".to_string(),
                    prompt: "检查改动".to_string(),
                    task_id: Some("task-9".to_string()),
                },
            )
            .await
            .expect("spawn");
        assert!(output.contains("\"session_id\":\"child-1\""));

        let calls = runner.calls.lock().expect("lock");
        assert_eq!(calls.len(), 1);
        // 大小写归一后转发规范 id。
        assert_eq!(calls[0].agent_id, "reviewer");
        assert_eq!(calls[0].parent_session_id, "parent-1");
        assert_eq!(calls[0].task_id.as_deref(), Some("task-9"));
    }
}
