//! `todo_write` 工具：维护会话的线性任务清单。

use std::sync::Arc;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use agent_core::task_mode::TaskMode;

use crate::tools::task::{TaskStateStore, TaskTurn};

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
}

/// 绑定单回合状态的 `todo_write` 工具。
#[derive(Clone)]
pub struct TodoWrite {
    turn: Arc<TaskTurn>,
}

impl TodoWrite {
    /// 用回合状态构造。
    pub fn new(turn: Arc<TaskTurn>) -> Self {
        Self { turn }
    }

    /// 校验并持久化清单；成功返回渲染后的文本。
    pub async fn apply(&self, args: TodoWriteArgs) -> Result<String, String> {
        validate(&args)?;
        self.turn.claim(TaskMode::Todo).await?;

        let payload = serde_json::to_string(&serde_json::json!({
            "kind": "todo",
            "todos": args.todos,
        }))
        .map_err(|error| format!("serialize todo payload failed: {error}"))?;
        TaskStateStore::save(
            self.turn.store.as_ref(),
            &self.turn.session_id,
            TaskMode::Todo,
            &payload,
        )
        .await?;

        Ok(render(&args.todos))
    }
}

/// 校验 id 唯一、状态合法、至多一个 `in_progress`。
fn validate(args: &TodoWriteArgs) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    let mut in_progress = 0usize;
    for item in &args.todos {
        if item.id.trim().is_empty() {
            return Err("todo id must not be empty".to_string());
        }
        if !seen.insert(item.id.as_str()) {
            return Err(format!("duplicate todo id '{}'", item.id));
        }
        if !STATUSES.contains(&item.status.as_str()) {
            return Err(format!(
                "invalid todo status '{}'; expected pending|in_progress|completed",
                item.status
            ));
        }
        if item.status == "in_progress" {
            in_progress += 1;
        }
    }
    if in_progress > 1 {
        return Err("only one todo may be in_progress at a time".to_string());
    }
    Ok(())
}

/// 渲染成模型可读的文本。
fn render(todos: &[TodoItem]) -> String {
    let mut out = String::from("todo list:");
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
        "Maintain the session todo list for single-threaded work.\n\
         Rewrite the whole list on every call; exactly one item may be in_progress at a time.\n\
         Mark an item completed immediately after finishing it. Do not silently drop unfinished items."
            .to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<TodoWriteArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("TodoWrite")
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
        assert!(error.contains("only one todo"));
        assert!(store.calls.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn dag_lock_blocks_todo_write() {
        let store = Arc::new(MockStore::default());
        let turn = turn(store.clone());
        turn.claim(TaskMode::Dag).await.expect("claim dag");
        let tool = TodoWrite::new(turn);

        let error = tool
            .apply(TodoWriteArgs {
                todos: vec![item("a", "pending")],
            })
            .await
            .expect_err("locked to dag");
        assert!(error.contains("locked to 'dag'"));
        assert!(store.calls.lock().expect("lock").is_empty());
    }
}
