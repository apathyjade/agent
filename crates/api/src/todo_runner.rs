//! 线性任务清单执行器：按顺序执行 todo 项，每项一个隔离节点回合。
//!
//! 状态变更仅经 [`TaskStateStore::save`] 落库并触发前端刷新；
//! 某项失败即停，剩余项保持 `pending`。

use std::sync::Arc;

use async_trait::async_trait;

use agent_core::task_mode::TaskMode;
use agent_core::util::truncate_chars;
use agent_engine::tools::plan_dag::DagNode;
use agent_engine::tools::task::TaskStateStore;
use agent_engine::tools::task_executor::{TaskExecutor, TaskPlan, TaskRunOutcome};
use agent_engine::tools::todo_write::TodoItem;

use crate::dag_runner::{intersect_tools, resolve_role, NodeExecutor, RunContext};

/// 单项输出在摘要里的最大字符数。
const ITEM_SUMMARY_MAX_CHARS: usize = 200;
/// 注入前序结果时单项的最大字符数。
const HISTORY_MAX_CHARS: usize = 2000;

/// 顺序执行清单项的执行器。
pub struct TodoExecutor {
    store: Arc<dyn TaskStateStore>,
    context: RunContext,
    executor: Arc<dyn NodeExecutor>,
}

impl TodoExecutor {
    /// 用任务状态存储、回合上下文与节点执行器构造。
    pub(crate) fn new(
        store: Arc<dyn TaskStateStore>,
        context: RunContext,
        executor: Arc<dyn NodeExecutor>,
    ) -> Self {
        Self {
            store,
            context,
            executor,
        }
    }

    /// 把当前清单状态落库（完整载荷，与 `todo_write` 同构）。
    async fn save(&self, items: &[TodoItem]) -> Result<(), String> {
        let payload = serde_json::to_string(&serde_json::json!({
            "kind": "todo",
            "todos": items,
        }))
        .map_err(|error| format!("序列化 todo 载荷失败：{error}"))?;
        TaskStateStore::save(
            self.store.as_ref(),
            &self.context.session_id,
            TaskMode::Todo,
            &payload,
        )
        .await
    }
}

#[async_trait]
impl TaskExecutor for TodoExecutor {
    async fn run(&self, plan: TaskPlan) -> Result<TaskRunOutcome, String> {
        let TaskPlan::Todo(mut items) = plan else {
            return Err("TodoExecutor 只接受清单任务".to_string());
        };
        let total = items.len();
        if total == 0 {
            return Ok(TaskRunOutcome {
                summary: "清单为空，无需执行".to_string(),
                ..TaskRunOutcome::default()
            });
        }

        // 清单项没有自己的角色配置：统一用默认编辑器角色与当前会话模型。
        let agents = self
            .context
            .agents
            .read()
            .map_err(|error| format!("读取 agent 目录失败：{error}"))?
            .clone();
        let role = resolve_role(&agents, &self.context.prompt_catalog, "editor");

        let mut outcome = TaskRunOutcome::default();
        let mut history: Vec<String> = Vec::new();
        let mut lines: Vec<String> = Vec::new();

        for index in 0..total {
            if items[index].status == "completed" {
                outcome.completed += 1;
                continue;
            }
            items[index].status = "in_progress".to_string();
            self.save(&items).await?;

            // 条目带 intent_id 时解析能力包；查不到或不满足条件时保持现状。
            let item_intent = {
                let db = self.context.db.lock().await;
                items[index]
                    .intent_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .and_then(|id| crate::intent_resolver::resolve_intent(&db, id))
            };
            let item_role = match item_intent
                .as_ref()
                .and_then(|intent| intent.default_subagent.as_deref())
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                Some(role_name) => {
                    resolve_role(&agents, &self.context.prompt_catalog, role_name)
                }
                None => role.clone(),
            };
            let item_allowed = intersect_tools(&item_role, self.context.tool_ceiling.as_deref());
            let item_max_turns = item_intent
                .as_ref()
                .and_then(|intent| intent.max_turns)
                .map(|cap| self.context.max_iterations.min(cap.max(1)))
                .unwrap_or(self.context.max_iterations);
            let node = DagNode {
                id: items[index].id.clone(),
                role: item_role.name.clone(),
                instruction: items[index].content.clone(),
                needs: Vec::new(),
                intent_id: items[index].intent_id.clone(),
            };
            let mut input = format!("当前任务：\n{}", items[index].content);
            if !history.is_empty() {
                input.push_str("\n\n前序任务结果：\n");
                input.push_str(&history.join("\n\n"));
            }

            let result = self
                .executor
                .execute(
                    &node,
                    &input,
                    &item_role,
                    item_allowed,
                    item_max_turns,
                    item_intent.as_ref(),
                )
                .await;

            match result {
                Ok(output) => {
                    items[index].status = "completed".to_string();
                    self.save(&items).await?;
                    outcome.completed += 1;
                    history.push(format!(
                        "[{}]\n{}",
                        items[index].id,
                        truncate_chars(output.output.trim(), HISTORY_MAX_CHARS)
                    ));
                    lines.push(format!(
                        "[{}/{}] 完成：{} → {}",
                        index + 1,
                        total,
                        items[index].content,
                        truncate_chars(output.output.trim(), ITEM_SUMMARY_MAX_CHARS)
                    ));
                }
                Err(error) => {
                    // 保持 in_progress 作为失败位置标记，剩余项不动。
                    outcome.failed += 1;
                    let remaining = total - index - 1;
                    return Err(format!(
                        "第 {} 项失败（{}）：{error}；已完成 {}/{}，剩余 {} 项保持 pending",
                        index + 1,
                        items[index].content,
                        outcome.completed,
                        total,
                        remaining
                    ));
                }
            }
        }

        outcome.summary = format!(
            "清单 {total} 项全部执行完成：\n{}",
            lines.join("\n")
        );
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    use agent_core::prompts::builtin_catalog;
    use agent_engine::agents_catalog::agent_def::AgentCatalog;
    use agent_engine::tools::plan_dag::DagRequest;
    use agent_engine::tools::registry::ToolRegistry;
    use agent_llm::provider::ProviderRegistry;
    use tokio::sync::Mutex;

    use crate::dag_runner::{NodeOutput, ResolvedRole};

    /// 记录每次保存的测试存储。
    #[derive(Default)]
    struct RecordingStore {
        saves: StdMutex<Vec<String>>,
    }

    impl RecordingStore {
        fn saves(&self) -> Vec<String> {
            self.saves
                .lock()
                .expect("lock")
                .clone()
        }

        fn last_json(&self) -> serde_json::Value {
            let saves = self.saves();
            let last = saves.last().expect("至少保存过一次状态");
            serde_json::from_str(last).expect("载荷必须是合法 JSON")
        }
    }

    #[async_trait]
    impl TaskStateStore for RecordingStore {
        async fn save(
            &self,
            _session_id: &str,
            _mode: TaskMode,
            payload: &str,
        ) -> Result<(), String> {
            self.saves
                .lock()
                .expect("lock")
                .push(payload.to_string());
            Ok(())
        }
    }

    /// 可编程节点执行器：记录调用顺序，可在指定项失败。
    struct MockNodeExecutor {
        calls: StdMutex<Vec<String>>,
        details: StdMutex<Vec<(String, String, usize, Option<String>)>>,
        fail_on: Option<&'static str>,
    }

    impl MockNodeExecutor {
        fn calls(&self) -> Vec<String> {
            self.calls.lock().expect("lock").clone()
        }

        fn details(&self) -> Vec<(String, String, usize, Option<String>)> {
            self.details.lock().expect("lock").clone()
        }
    }

    #[async_trait]
    impl NodeExecutor for MockNodeExecutor {
        async fn execute(
            &self,
            node: &DagNode,
            _input: &str,
            role: &ResolvedRole,
            _allowed_tools: Option<Vec<String>>,
            max_turns: usize,
            intent: Option<&crate::intent_resolver::ResolvedIntent>,
        ) -> Result<NodeOutput, String> {
            self.calls.lock().expect("lock").push(node.id.clone());
            self.details.lock().expect("lock").push((
                node.id.clone(),
                role.name.clone(),
                max_turns,
                intent.map(|resolved| resolved.intent_id.clone()),
            ));
            if self.fail_on == Some(node.id.as_str()) {
                return Err("节点失败".to_string());
            }
            Ok(NodeOutput {
                output: format!("done {}", node.id),
                turns_used: 1,
            })
        }
    }

    fn test_context(session_id: &str) -> RunContext {
        RunContext {
            session_id: session_id.to_string(),
            model_id: "test-model".to_string(),
            workspace: None,
            tools_enabled: true,
            tool_ceiling: None,
            policy: None,
            prompt_catalog: builtin_catalog(),
            agents: Arc::new(std::sync::RwLock::new(Arc::new(AgentCatalog::from_defs(
                AgentCatalog::builtin_seeds(),
            )))),
            providers: Arc::new(Mutex::new(ProviderRegistry::new(&[]))),
            tools: Arc::new(Mutex::new(ToolRegistry::new())),
            db: Arc::new(Mutex::new(
                agent_core::db::repository::Database::new_test().expect("test database"),
            )),
            max_iterations: 3,
            total_turns: 200,
        }
    }

    fn item(id: &str, status: &str) -> TodoItem {
        TodoItem {
            id: id.to_string(),
            content: format!("任务 {id}"),
            status: status.to_string(),
            intent_id: None,
        }
    }

    fn make(
        fail_on: Option<&'static str>,
    ) -> (Arc<TodoExecutor>, Arc<MockNodeExecutor>, Arc<RecordingStore>) {
        let store = Arc::new(RecordingStore::default());
        let node = Arc::new(MockNodeExecutor {
            calls: StdMutex::new(Vec::new()),
            details: StdMutex::new(Vec::new()),
            fail_on,
        });
        let executor = Arc::new(TodoExecutor::new(
            store.clone(),
            test_context("s-todo"),
            node.clone(),
        ));
        (executor, node, store)
    }

    #[tokio::test]
    async fn executes_all_items_in_order() {
        let (executor, node, store) = make(None);
        let outcome = executor
            .run(TaskPlan::Todo(vec![
                item("t1", "pending"),
                item("t2", "pending"),
                item("t3", "pending"),
            ]))
            .await
            .expect("全部成功");

        assert_eq!(node.calls(), vec!["t1", "t2", "t3"]);
        assert_eq!(outcome.completed, 3);
        assert_eq!(outcome.failed, 0);
        assert!(outcome.summary.contains("清单 3 项全部执行完成"), "{}", outcome.summary);

        let last = store.last_json();
        let todos = last["todos"].as_array().expect("todos 数组");
        assert!(todos.iter().all(|todo| todo["status"] == "completed"));
    }

    #[tokio::test]
    async fn stops_on_first_failure() {
        let (executor, node, store) = make(Some("t2"));
        let err = executor
            .run(TaskPlan::Todo(vec![
                item("t1", "pending"),
                item("t2", "pending"),
                item("t3", "pending"),
            ]))
            .await
            .expect_err("第二项失败应报错");

        assert_eq!(node.calls(), vec!["t1", "t2"]);
        assert!(err.contains("第 2 项失败"), "{err}");
        assert!(err.contains("剩余 1 项保持 pending"), "{err}");

        let last = store.last_json();
        let todos = last["todos"].as_array().expect("todos 数组");
        assert_eq!(todos[0]["status"], "completed");
        assert_eq!(todos[1]["status"], "in_progress");
        assert_eq!(todos[2]["status"], "pending");
    }

    #[tokio::test]
    async fn skips_completed_items() {
        let (executor, node, store) = make(None);
        let outcome = executor
            .run(TaskPlan::Todo(vec![
                item("t1", "completed"),
                item("t2", "pending"),
            ]))
            .await
            .expect("执行剩余项");

        assert_eq!(node.calls(), vec!["t2"]);
        assert_eq!(outcome.completed, 2);
        assert!(store.saves().len() >= 2, "运行前后都应落库");
    }

    fn seed_intent(
        db: &agent_core::db::repository::Database,
        id: &str,
        default_subagent: Option<&str>,
        max_turns: Option<usize>,
    ) {
        use agent_core::db::models::{IntentDomainRecord, IntentRecord, ToolPermission};
        let now = "2026-12-19T00:00:00Z".to_string();
        let domain = IntentDomainRecord {
            id: format!("{id}-domain"),
            name: id.to_string(),
            description: String::new(),
            is_active: false,
            source: "user".to_string(),
            version: 1,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        db.insert_intent_domain(&domain).expect("domain");
        let intent = IntentRecord {
            id: id.to_string(),
            domain_id: domain.id,
            name: id.to_string(),
            description: String::new(),
            examples: Vec::new(),
            enabled: true,
            version: 1,
            prompt_appendix: Some("意图补充".to_string()),
            model_override: Some("intent-model".to_string()),
            max_turns,
            tool_permissions: std::collections::BTreeMap::from([(
                "shell".to_string(),
                ToolPermission::Allow,
            )]),
            default_subagent: default_subagent.map(str::to_string),
            sort_order: 0,
            created_at: now.clone(),
            updated_at: now,
        };
        db.insert_intent(&intent).expect("intent");
    }

    #[tokio::test]
    async fn applies_intent_capabilities_and_tolerates_missing() {
        let store = Arc::new(RecordingStore::default());
        let node = Arc::new(MockNodeExecutor {
            calls: StdMutex::new(Vec::new()),
            details: StdMutex::new(Vec::new()),
            fail_on: None,
        });
        let context = test_context("s-todo-intent");
        {
            let db = context.db.lock().await;
            seed_intent(&db, "intent-todo", Some("researcher"), Some(1));
        }
        let executor = TodoExecutor::new(store, context, node.clone());
        let mut with_intent = item("t1", "pending");
        with_intent.intent_id = Some("intent-todo".to_string());
        let mut missing = item("t2", "pending");
        missing.intent_id = Some("ghost".to_string());
        executor
            .run(TaskPlan::Todo(vec![with_intent, missing]))
            .await
            .expect("意图缺失不应阻断");

        let details = node.details();
        assert_eq!(details[0].1, "researcher");
        assert_eq!(details[0].2, 1);
        assert_eq!(details[0].3.as_deref(), Some("intent-todo"));
        assert_eq!(details[1].1, "editor");
        assert_eq!(details[1].2, 3);
        assert_eq!(details[1].3, None);
    }

    #[tokio::test]
    async fn rejects_dag_plan() {
        let (executor, node, _store) = make(None);
        let err = executor
            .run(TaskPlan::Dag(DagRequest {
                rationale: String::new(),
                nodes: Vec::new(),
                edges: Vec::new(),
            }))
            .await
            .expect_err("清单执行器不接受 DAG");
        assert!(err.contains("只接受清单任务"), "{err}");
        assert!(node.calls().is_empty());
    }
}
