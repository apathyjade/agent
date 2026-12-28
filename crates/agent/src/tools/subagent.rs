use std::sync::Arc;

use async_trait::async_trait;
use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct SubagentBrief {
    pub goal: String,
    #[serde(default)]
    pub constraints: Vec<String>,
    #[serde(default)]
    pub deliverable: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SubagentRequest {
    pub parent_session_id: String,
    pub agent_id: String,
    pub prompt: String,
    pub task_id: Option<String>,
    pub brief: Option<SubagentBrief>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentSpawn {
    pub task_id: String,
    pub session_id: String,
}

#[async_trait]
pub trait SubagentRunner: Send + Sync {
    async fn run(&self, request: SubagentRequest) -> agent_core::error::Result<SubagentSpawn>;
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubagentArgs {
    pub agent: String,
    pub prompt: String,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub brief: Option<SubagentBrief>,
}

#[derive(Clone)]
pub struct Subagent {
    runner: Arc<dyn SubagentRunner>,
    parent_session_id: String,
    agents: Arc<Vec<(String, String)>>,
}

impl Subagent {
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

    fn resolve(&self, requested: &str) -> Result<&str, ToolExecutionError> {
        let requested = requested.trim();
        if self.agents.is_empty() {
            return Err(ToolExecutionError::other(
                "本次运行不允许调用子代理".to_string(),
            ));
        }
        self.agents
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(requested))
            .map(|(id, _)| id.as_str())
            .ok_or_else(|| {
                let available: Vec<&str> = self.agents.iter().map(|(id, _)| id.as_str()).collect();
                ToolExecutionError::other(format!(
                    "未知的子代理 '{requested}'；可用：{}",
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
            "为一个独立任务启动子代理。子代理在自己的会话中运行，空闲时回报结果；\
             本次调用会立即返回一个任务 id。\n\
             启动时请尽量提供 brief（目标 goal、执行约束 constraints、期望产出 deliverable），\
             让子代理明确任务目标；prompt 仍是执行所需的详细任务说明。\n\n可用子代理：\n",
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
            return Err(ToolExecutionError::other("prompt 不能为空".to_string()));
        }
        if let Some(brief) = &args.brief {
            if brief.goal.trim().is_empty() {
                return Err(ToolExecutionError::other("brief.goal 不能为空".to_string()));
            }
        }

        let spawn = self
            .runner
            .run(SubagentRequest {
                parent_session_id: self.parent_session_id.clone(),
                agent_id,
                prompt: args.prompt,
                task_id: args.task_id,
                brief: args.brief,
            })
            .await
            .map_err(|error| ToolExecutionError::other(error.to_string()))?;

        serde_json::to_string(&spawn)
            .map_err(|error| ToolExecutionError::other(format!("序列化子代理句柄失败：{error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct StubRunner {
        calls: Mutex<Vec<SubagentRequest>>,
    }

    #[async_trait]
    impl SubagentRunner for StubRunner {
        async fn run(&self, request: SubagentRequest) -> agent_core::error::Result<SubagentSpawn> {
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
                    brief: None,
                },
            )
            .await
            .expect_err("unknown agent must fail");
        assert!(error.to_string().contains("未知的子代理"));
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
                    brief: None,
                },
            )
            .await
            .expect_err("empty allow list must fail");
        assert!(error.to_string().contains("不允许"));
        assert!(runner.calls.lock().expect("lock").is_empty());
    }

    #[test]
    fn schema_allows_optional_brief() {
        let schema = rig::__core::tool::args_schema::<SubagentArgs>();
        let required = schema
            .get("required")
            .and_then(|value| value.as_array())
            .expect("required list");
        assert!(!required.iter().any(|item| item == "brief"));
    }

    #[test]
    fn brief_ignores_legacy_source_intent_field() {
        let brief = serde_json::from_str::<SubagentBrief>(
            r#"{"goal":"do it","constraints":[],"deliverable":null,"source_intent_id":"legacy.intent"}"#,
        )
        .expect("legacy brief json must still deserialize");
        assert_eq!(brief.goal, "do it");
    }

    #[tokio::test]
    async fn rejects_blank_brief_goal_without_calling_runner() {
        let runner = Arc::new(StubRunner::default());
        let tool = tool(runner.clone());
        let error = tool
            .call(
                &mut ToolContext::new(),
                SubagentArgs {
                    agent: "reviewer".to_string(),
                    prompt: "do".to_string(),
                    task_id: None,
                    brief: Some(SubagentBrief {
                        goal: "   ".to_string(),
                        constraints: Vec::new(),
                        deliverable: None,
                    }),
                },
            )
            .await
            .expect_err("blank brief goal must fail");
        assert!(error.to_string().contains("goal"));
        assert!(runner.calls.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn forwards_brief_in_request() {
        let runner = Arc::new(StubRunner::default());
        let tool = tool(runner.clone());
        let brief = SubagentBrief {
            goal: "审查改动".to_string(),
            constraints: vec!["只看 diff".to_string()],
            deliverable: Some("问题列表".to_string()),
        };
        tool.call(
            &mut ToolContext::new(),
            SubagentArgs {
                agent: "reviewer".to_string(),
                prompt: "检查改动".to_string(),
                task_id: None,
                brief: Some(brief.clone()),
            },
        )
        .await
        .expect("spawn");
        let calls = runner.calls.lock().expect("lock");
        assert_eq!(calls[0].brief.as_ref(), Some(&brief));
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
                    brief: None,
                },
            )
            .await
            .expect("spawn");
        assert!(output.contains("\"session_id\":\"child-1\""));

        let calls = runner.calls.lock().expect("lock");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].agent_id, "reviewer");
        assert_eq!(calls[0].parent_session_id, "parent-1");
        assert_eq!(calls[0].task_id.as_deref(), Some("task-9"));
    }
}
