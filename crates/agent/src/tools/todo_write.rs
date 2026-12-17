//! `todo_write` 工具：维护会话的线性任务清单。

use std::sync::Arc;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use agent_core::task_mode::TaskMode;

use crate::tools::task::{TaskStateStore, TaskTurn};
use crate::tools::task_executor::{TaskExecutor, TaskPlan};

/// 合法状态值。
const STATUSES: [&str; 3] = ["pending", "in_progress", "completed"];

/// `todo_write` 参数：每次调用重写整张表。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TodoWriteArgs {
    /// 完整任务清单，顺序即展示顺序。
    pub todos: Vec<TodoItem>,
}

/// 单个清单项。
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TodoItem {
    /// 稳定 id，同一清单内唯一。
    pub id: String,
    /// 任务说明。
    pub content: String,
    /// `pending` / `in_progress` / `completed`。
    pub status: String,
    /// 所属意图 id（必须是当前会话领域下已启用的意图）；可选，用于任务打标分组。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent_id: Option<String>,
}

/// 绑定单回合状态的 `todo_write` 工具。
#[derive(Clone)]
pub struct TodoWrite {
    turn: Arc<TaskTurn>,
    /// 任务执行器；注入后清单落库即执行，未注入时只落库（测试/旁路）。
    executor: Option<Arc<dyn TaskExecutor>>,
    /// 当前会话可标注意图 id 白名单；空表示未注入意图上下文，不校验。
    allowed_intents: Vec<String>,
}

impl TodoWrite {
    /// 用回合状态构造。
    pub fn new(turn: Arc<TaskTurn>) -> Self {
        Self {
            turn,
            executor: None,
            allowed_intents: Vec::new(),
        }
    }

    /// 注入任务执行器：清单落库后由它执行到终态。
    pub fn with_executor(mut self, executor: Arc<dyn TaskExecutor>) -> Self {
        self.executor = Some(executor);
        self
    }

    /// 设置可标注意图 id 白名单；非空时条目的 `intent_id` 必须命中。
    pub fn with_allowed_intents(mut self, allowed_intents: Vec<String>) -> Self {
        self.allowed_intents = allowed_intents;
        self
    }

    /// 校验并持久化清单；成功返回渲染后的文本。
    pub async fn apply(&self, args: TodoWriteArgs) -> Result<String, String> {
        validate(&args)?;
        validate_intent_ids(&args, &self.allowed_intents)?;
        self.turn.claim(TaskMode::Todo).await?;

        let payload = serde_json::to_string(&serde_json::json!({
            "kind": "todo",
            "todos": &args.todos,
        }))
        .map_err(|error| format!("序列化 todo 载荷失败：{error}"))?;
        TaskStateStore::save(
            self.turn.store.as_ref(),
            &self.turn.session_id,
            TaskMode::Todo,
            &payload,
        )
        .await?;

        match &self.executor {
            Some(executor) => {
                let outcome = executor.run(TaskPlan::Todo(args.todos)).await?;
                Ok(outcome.summary)
            }
            None => Ok(render(&args.todos)),
        }
    }
}

/// 校验 id 唯一、状态合法、至多一个 `in_progress`。
fn validate(args: &TodoWriteArgs) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    let mut in_progress = 0usize;
    for item in &args.todos {
        if item.id.trim().is_empty() {
            return Err("todo 的 id 不能为空".to_string());
        }
        if !seen.insert(item.id.as_str()) {
            return Err(format!("重复的 todo id '{}'", item.id));
        }
        if !STATUSES.contains(&item.status.as_str()) {
            return Err(format!(
                "无效的 todo 状态 '{}'；应为 pending|in_progress|completed",
                item.status
            ));
        }
        if item.status == "in_progress" {
            in_progress += 1;
        }
    }
    if in_progress > 1 {
        return Err("同一时间只允许一个 todo 处于 in_progress 状态".to_string());
    }
    Ok(())
}

/// 校验条目 `intent_id`：非空时必须是白名单里的意图 id。
fn validate_intent_ids(args: &TodoWriteArgs, allowed: &[String]) -> Result<(), String> {
    if allowed.is_empty() {
        return Ok(());
    }
    for item in &args.todos {
        if let Some(intent_id) = item.intent_id.as_deref() {
            if !allowed.iter().any(|id| id == intent_id) {
                return Err(format!(
                    "todo '{}' 的 intent_id '{}' 不在当前可用意图列表内",
                    item.id, intent_id
                ));
            }
        }
    }
    Ok(())
}

/// 渲染成模型可读的文本。
fn render(todos: &[TodoItem]) -> String {
    let mut out = String::from("待办清单：");
    for item in todos {
        let mark = match item.status.as_str() {
            "completed" => "[x]",
            "in_progress" => "[>]",
            _ => "[ ]",
        };
        out.push_str(&format!("\n- {mark} {} ({})", item.content, item.id));
    }
    out
}

impl Tool for TodoWrite {
    const NAME: &'static str = "todo_write";
    type Args = TodoWriteArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "维护会话的待办清单，适用于单线程工作。\n\
         每次调用都重写整张清单；同一时间只允许一项处于 in_progress。\n\
         如果提示词给出了可用意图清单，为每项填 intent_id 标注所属意图。\n\
         完成一项后立即标记为 completed，不要悄悄丢弃未完成项。"
            .to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<TodoWriteArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("待办写入")
            .with_read_only(false)
            .with_destructive(false)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        self.apply(args)
            .await
            .map_err(ToolExecutionError::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::Mutex as StdMutex;

    #[derive(Default)]
    struct MockStore {
        calls: StdMutex<Vec<(String, TaskMode, String)>>,
    }

    #[async_trait]
    impl TaskStateStore for MockStore {
        async fn save(&self, session_id: &str, mode: TaskMode, payload: &str) -> Result<(), String> {
            self.calls
                .lock()
                .expect("lock")
                .push((session_id.to_string(), mode, payload.to_string()));
            Ok(())
        }
    }

    fn item(id: &str, status: &str) -> TodoItem {
        TodoItem {
            id: id.to_string(),
            content: format!("task {id}"),
            status: status.to_string(),
            intent_id: None,
        }
    }

    fn turn(store: Arc<MockStore>) -> Arc<TaskTurn> {
        Arc::new(TaskTurn::new("s1", store))
    }

    #[tokio::test]
    async fn valid_list_is_persisted_and_locked() {
        let store = Arc::new(MockStore::default());
        let turn = turn(store.clone());
        let tool = TodoWrite::new(turn.clone());

        let out = tool
            .apply(TodoWriteArgs {
                todos: vec![item("a", "in_progress"), item("b", "pending")],
            })
            .await
            .expect("apply");

        assert!(out.contains("- [>]"));
        assert_eq!(turn.current().await, Some(TaskMode::Todo));
        let calls = store.calls.lock().expect("lock");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, TaskMode::Todo);
        assert!(calls[0].2.contains("\"kind\":\"todo\""));
    }

    #[tokio::test]
    async fn two_in_progress_items_are_rejected() {
        let store = Arc::new(MockStore::default());
        let tool = TodoWrite::new(turn(store.clone()));
        let error = tool
            .apply(TodoWriteArgs {
                todos: vec![item("a", "in_progress"), item("b", "in_progress")],
            })
            .await
            .expect_err("two in_progress");
        assert!(error.contains("只允许一个 todo"));
        assert!(store.calls.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn intent_tags_are_persisted_and_validated_against_whitelist() {
        let store = Arc::new(MockStore::default());
        let tool = TodoWrite::new(turn(store.clone()))
            .with_allowed_intents(vec!["test.intent".to_string()]);

        let mut tagged = item("a", "pending");
        tagged.intent_id = Some("test.intent".to_string());
        tool.apply(TodoWriteArgs {
            todos: vec![tagged],
        })
        .await
        .expect("allowed intent");
        let calls = store.calls.lock().expect("lock");
        let payload: serde_json::Value = serde_json::from_str(&calls[0].2).expect("json");
        assert_eq!(payload["todos"][0]["intent_id"], "test.intent");
        drop(calls);

        let store2 = Arc::new(MockStore::default());
        let tool2 = TodoWrite::new(turn(store2.clone()))
            .with_allowed_intents(vec!["test.intent".to_string()]);
        let mut unknown = item("a", "pending");
        unknown.intent_id = Some("ghost".to_string());
        let error = tool2
            .apply(TodoWriteArgs {
                todos: vec![unknown],
            })
            .await
            .expect_err("unknown intent rejected");
        assert!(error.contains("不在当前可用意图列表内"));
        assert!(store2.calls.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn todo_lock_allows_todo_write() {
        let store = Arc::new(MockStore::default());
        let turn = turn(store.clone());
        turn.claim(TaskMode::Todo).await.expect("claim todo");
        let tool = TodoWrite::new(turn);

        tool.apply(TodoWriteArgs {
            todos: vec![item("a", "pending")],
        })
        .await
        .expect("todo allowed");
        assert_eq!(store.calls.lock().expect("lock").len(), 1);
    }
}
