//! `plan_dag` 工具：把目标拆成依赖图并交给上层调度执行。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use agent_core::task_mode::TaskMode;

use crate::tools::task::{TaskStateStore, TaskTurn};
use crate::tools::task_executor::{TaskExecutor, TaskPlan};

/// `plan_dag` 参数：完整依赖图定义。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanDagArgs {
    /// 为什么这样拆图。
    pub rationale: String,
    /// 节点列表。
    pub nodes: Vec<DagNode>,
    /// 依赖边；`from` 必须先于 `to` 完成。
    pub edges: Vec<DagEdge>,
}

/// DAG 节点。
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DagNode {
    /// 节点 id，同一图内唯一。
    pub id: String,
    /// 执行角色（如 explorer / editor / runner / reviewer）。
    pub role: String,
    /// 节点任务说明。
    pub instruction: String,
    /// 需要先完成的节点 id；与 `edges` 表达同一依赖时可只填一处。
    #[serde(default)]
    pub needs: Vec<String>,
    /// 所属意图 id（必须是当前会话领域下已启用的意图）；可选，用于任务打标分组。
    #[serde(default)]
    pub intent_id: Option<String>,
}

/// DAG 依赖边。
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DagEdge {
    /// 上游节点 id。
    pub from: String,
    /// 下游节点 id。
    pub to: String,
}

/// 交给上层的图执行请求。
#[derive(Clone, Debug)]
pub struct DagRequest {
    /// 拆图理由。
    pub rationale: String,
    /// 节点列表。
    pub nodes: Vec<DagNode>,
    /// 依赖边。
    pub edges: Vec<DagEdge>,
}

/// 绑定单回合状态的 `plan_dag` 工具。
#[derive(Clone)]
pub struct PlanDag {
    turn: Arc<TaskTurn>,
    runner: Arc<dyn TaskExecutor>,
    /// 当前会话可标注意图 id 白名单；空表示未注入意图上下文，不校验。
    allowed_intents: Vec<String>,
}

impl PlanDag {
    /// 用回合状态与执行器构造。
    pub fn new(turn: Arc<TaskTurn>, runner: Arc<dyn TaskExecutor>) -> Self {
        Self {
            turn,
            runner,
            allowed_intents: Vec::new(),
        }
    }

    /// 设置可标注意图 id 白名单；非空时节点的 `intent_id` 必须命中。
    pub fn with_allowed_intents(mut self, allowed_intents: Vec<String>) -> Self {
        self.allowed_intents = allowed_intents;
        self
    }

    /// 校验、锁定、持久化并执行图。
    pub async fn apply(&self, args: PlanDagArgs) -> Result<String, String> {
        validate(&args)?;
        validate_intent_ids(&args, &self.allowed_intents)?;
        self.turn.claim(TaskMode::Dag).await?;

        let nodes: Vec<serde_json::Value> = args
            .nodes
            .iter()
            .map(|node| {
                let mut value = serde_json::json!({
                    "id": node.id,
                    "role": node.role,
                    "instruction": node.instruction,
                    "needs": node.needs,
                    "status": "pending",
                });
                if let Some(intent_id) = node.intent_id.as_deref() {
                    value["intent_id"] = serde_json::json!(intent_id);
                }
                value
            })
            .collect();
        let payload = serde_json::to_string(&serde_json::json!({
            "kind": "dag",
            "rationale": args.rationale,
            "nodes": nodes,
            "edges": args.edges,
        }))
        .map_err(|error| format!("序列化 DAG 载荷失败：{error}"))?;
        TaskStateStore::save(
            self.turn.store.as_ref(),
            &self.turn.session_id,
            TaskMode::Dag,
            &payload,
        )
        .await?;

        self.runner
            .run(TaskPlan::Dag(DagRequest {
                rationale: args.rationale,
                nodes: args.nodes,
                edges: args.edges,
            }))
            .await
            .map(|outcome| outcome.summary)
    }
}

/// 校验节点非空且唯一、依赖引用存在、无环。
fn validate(args: &PlanDagArgs) -> Result<(), String> {
    if args.nodes.is_empty() {
        return Err("plan_dag 至少需要一个节点".to_string());
    }

    let mut ids = HashSet::new();
    for node in &args.nodes {
        if node.id.trim().is_empty() {
            return Err("DAG 节点 id 不能为空".to_string());
        }
        if !ids.insert(node.id.as_str()) {
            return Err(format!("重复的 DAG 节点 id '{}'", node.id));
        }
    }

    for node in &args.nodes {
        for need in &node.needs {
            if !ids.contains(need.as_str()) {
                return Err(format!(
                    "节点 '{}' 依赖了未知节点 '{}'",
                    node.id, need
                ));
            }
            if need == &node.id {
                return Err(format!("节点 '{}' 不能依赖自身", node.id));
            }
        }
    }
    for edge in &args.edges {
        if !ids.contains(edge.from.as_str()) || !ids.contains(edge.to.as_str()) {
            return Err(format!(
                "边 {} -> {} 引用了未知节点",
                edge.from, edge.to
            ));
        }
        if edge.from == edge.to {
            return Err(format!("边 {} -> {} 是自环", edge.from, edge.to));
        }
    }

    detect_cycle(args)
}

/// 校验节点 `intent_id`：非空时必须是白名单里的意图 id。
fn validate_intent_ids(args: &PlanDagArgs, allowed: &[String]) -> Result<(), String> {
    if allowed.is_empty() {
        return Ok(());
    }
    for node in &args.nodes {
        if let Some(intent_id) = node.intent_id.as_deref() {
            if !allowed.iter().any(|id| id == intent_id) {
                return Err(format!(
                    "节点 '{}' 的 intent_id '{}' 不在当前可用意图列表内",
                    node.id, intent_id
                ));
            }
        }
    }
    Ok(())
}

/// Kahn 拓扑排序判环；存在依赖环返回错误。
fn detect_cycle(args: &PlanDagArgs) -> Result<(), String> {
    let mut indegree: HashMap<&str, usize> = args
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), 0usize))
        .collect();
    let mut adjacency: HashMap<&str, Vec<&str>> = HashMap::new();

    for node in &args.nodes {
        for need in &node.needs {
            adjacency
                .entry(need.as_str())
                .or_default()
                .push(node.id.as_str());
            if let Some(degree) = indegree.get_mut(node.id.as_str()) {
                *degree += 1;
            }
        }
    }
    for edge in &args.edges {
        adjacency
            .entry(edge.from.as_str())
            .or_default()
            .push(edge.to.as_str());
        if let Some(degree) = indegree.get_mut(edge.to.as_str()) {
            *degree += 1;
        }
    }

    let mut ready: Vec<&str> = indegree
        .iter()
        .filter(|(_, degree)| **degree == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut visited = 0usize;
    while let Some(id) = ready.pop() {
        visited += 1;
        if let Some(next) = adjacency.get(id) {
            for to in next {
                if let Some(degree) = indegree.get_mut(to) {
                    *degree -= 1;
                    if *degree == 0 {
                        ready.push(to);
                    }
                }
            }
        }
    }

    if visited != args.nodes.len() {
        return Err("DAG 中存在依赖循环".to_string());
    }
    Ok(())
}

impl Tool for PlanDag {
    const NAME: &'static str = "plan_dag";
    type Args = PlanDagArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "在动手前把目标拆解成依赖图并执行。\n\
         边与 needs 只表达真实的数据/顺序依赖；循环会被拒绝。\n\
         只读节点可以并行，写入节点串行执行。\n\
         如果提示词给出了可用意图清单，为每个节点填 intent_id 标注所属意图。\n\
         只在节点失败后才重新规划，而不是每轮都重建图。"
            .to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<PlanDagArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("计划有向无环图")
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
    use crate::tools::task_executor::TaskRunOutcome;
    use crate::tools::todo_write::{TodoWrite, TodoWriteArgs};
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

    #[derive(Default)]
    struct MockRunner {
        calls: StdMutex<Vec<DagRequest>>,
    }

    #[async_trait]
    impl TaskExecutor for MockRunner {
        async fn run(&self, plan: TaskPlan) -> Result<TaskRunOutcome, String> {
            let TaskPlan::Dag(request) = plan else {
                return Err("MockRunner 只接受 DAG 任务".to_string());
            };
            let count = request.nodes.len();
            self.calls.lock().expect("lock").push(request);
            Ok(TaskRunOutcome {
                summary: format!("dag completed: {count} of {count} steps"),
                completed: count,
                failed: 0,
                skipped: 0,
            })
        }
    }

    fn node(id: &str, needs: &[&str]) -> DagNode {
        DagNode {
            id: id.to_string(),
            role: "explorer".to_string(),
            instruction: format!("do {id}"),
            needs: needs.iter().map(|value| value.to_string()).collect(),
            intent_id: None,
        }
    }

    fn args(nodes: Vec<DagNode>, edges: Vec<DagEdge>) -> PlanDagArgs {
        PlanDagArgs {
            rationale: "拆图".to_string(),
            nodes,
            edges,
        }
    }

    fn edge(from: &str, to: &str) -> DagEdge {
        DagEdge {
            from: from.to_string(),
            to: to.to_string(),
        }
    }

    #[test]
    fn validate_rejects_invalid_graphs() {
        assert!(validate(&args(vec![], vec![])).expect_err("empty").contains("至少需要一个节点"));
        assert!(validate(&args(vec![node("", &[])], vec![]))
            .expect_err("empty id")
            .contains("id 不能为空"));
        assert!(
            validate(&args(vec![node("a", &[]), node("a", &[])], vec![]))
                .expect_err("duplicate")
                .contains("重复")
        );
        assert!(
            validate(&args(vec![node("a", &["missing"])], vec![]))
                .expect_err("unknown need")
                .contains("未知节点")
        );
        assert!(validate(&args(vec![node("a", &["a"])], vec![]))
            .expect_err("self need")
            .contains("不能依赖自身"));
        assert!(validate(&args(vec![node("a", &[])], vec![edge("a", "missing")]))
            .expect_err("unknown edge")
            .contains("未知节点"));
        assert!(validate(&args(vec![node("a", &[])], vec![edge("a", "a")]))
            .expect_err("self edge")
            .contains("自环"));
        assert!(
            validate(&args(
                vec![node("a", &["b"]), node("b", &["a"])],
                vec![]
            ))
            .expect_err("two cycle")
            .contains("DAG 中存在依赖循环")
        );
        assert!(
            validate(&args(
                vec![node("a", &[]), node("b", &["a"]), node("c", &["b"])],
                vec![edge("c", "a")]
            ))
            .expect_err("three cycle")
            .contains("DAG 中存在依赖循环")
        );
    }

    #[test]
    fn validate_accepts_diamond_and_mixed_edges() {
        validate(&args(
            vec![
                node("a", &[]),
                node("b", &["a"]),
                node("c", &[]),
                node("d", &["b", "c"]),
            ],
            vec![edge("a", "c"), edge("b", "d")],
        ))
        .expect("diamond");
        validate(&args(
            vec![node("a", &[]), node("b", &["a"])],
            vec![edge("a", "b"), edge("a", "b")],
        ))
        .expect("duplicate edge");
    }

    #[tokio::test]
    async fn apply_persists_initial_payload_then_calls_runner() {
        let store = Arc::new(MockStore::default());
        let runner = Arc::new(MockRunner::default());
        let turn = Arc::new(TaskTurn::new("s1", store.clone()));
        let tool = PlanDag::new(turn.clone(), runner.clone());

        let out = tool
            .apply(args(
                vec![node("a", &[]), node("b", &["a"])],
                vec![edge("a", "b")],
            ))
            .await
            .expect("apply");

        assert!(out.contains("dag completed: 2 of 2 steps"));
        assert_eq!(turn.current().await, Some(TaskMode::Dag));
        let calls = store.calls.lock().expect("lock");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, TaskMode::Dag);
        let payload: serde_json::Value = serde_json::from_str(&calls[0].2).expect("json");
        assert_eq!(payload["kind"], "dag");
        assert!(payload["rationale"].is_string());
        assert_eq!(payload["nodes"][0]["status"], "pending");
        assert_eq!(payload["nodes"][1]["status"], "pending");
        assert_eq!(payload["nodes"][0]["id"], "a");
        assert_eq!(runner.calls.lock().expect("lock").len(), 1);
    }

    #[tokio::test]
    async fn apply_validation_failure_has_no_side_effects() {
        let store = Arc::new(MockStore::default());
        let runner = Arc::new(MockRunner::default());
        let turn = Arc::new(TaskTurn::new("s1", store.clone()));
        let tool = PlanDag::new(turn.clone(), runner.clone());

        let error = tool
            .apply(args(vec![node("a", &["b"]), node("b", &["a"])], vec![]))
            .await
            .expect_err("cycle");
        assert!(error.contains("DAG 中存在依赖循环"));
        assert!(store.calls.lock().expect("lock").is_empty());
        assert!(runner.calls.lock().expect("lock").is_empty());
        assert_eq!(turn.current().await, None);
    }

    #[tokio::test]
    async fn plan_dag_persists_and_validates_intent_tags() {
        let store = Arc::new(MockStore::default());
        let runner = Arc::new(MockRunner::default());
        let turn = Arc::new(TaskTurn::new("s1", store.clone()));
        let tool = PlanDag::new(turn.clone(), runner.clone())
            .with_allowed_intents(vec!["test.intent".to_string()]);

        let mut tagged = node("a", &[]);
        tagged.intent_id = Some("test.intent".to_string());
        tool.apply(args(vec![tagged], vec![]))
            .await
            .expect("allowed intent");
        let calls = store.calls.lock().expect("lock");
        let payload: serde_json::Value = serde_json::from_str(&calls[0].2).expect("json");
        assert_eq!(payload["nodes"][0]["intent_id"], "test.intent");
        drop(calls);

        let turn2 = Arc::new(TaskTurn::new("s2", store.clone()));
        let tool2 = PlanDag::new(turn2.clone(), runner)
            .with_allowed_intents(vec!["test.intent".to_string()]);
        let mut unknown = node("a", &[]);
        unknown.intent_id = Some("ghost".to_string());
        let error = tool2
            .apply(args(vec![unknown], vec![]))
            .await
            .expect_err("unknown intent rejected");
        assert!(error.contains("不在当前可用意图列表内"));
        assert_eq!(turn2.current().await, None);
    }

    #[tokio::test]
    async fn plan_dag_and_todo_write_share_lock_both_directions() {
        let store = Arc::new(MockStore::default());
        let runner = Arc::new(MockRunner::default());
        let turn = Arc::new(TaskTurn::new("s1", store));
        let dag = PlanDag::new(turn.clone(), runner);
        let todo = TodoWrite::new(turn.clone());

        dag.apply(args(vec![node("a", &[])], vec![]))
            .await
            .expect("dag first");
        let error = todo
            .apply(TodoWriteArgs { todos: vec![] })
            .await
            .expect_err("todo blocked");
        assert!(error.contains("任务模式已锁定为 'dag'"));

        let store2 = Arc::new(MockStore::default());
        let runner2 = Arc::new(MockRunner::default());
        let turn2 = Arc::new(TaskTurn::new("s2", store2));
        let dag2 = PlanDag::new(turn2.clone(), runner2);
        let todo2 = TodoWrite::new(turn2.clone());

        todo2
            .apply(TodoWriteArgs {
                todos: vec![crate::tools::todo_write::TodoItem {
                    id: "t".to_string(),
                    content: "task".to_string(),
                    status: "pending".to_string(),
                    intent_id: None,
                }],
            })
            .await
            .expect("todo first");
        let error = dag2
            .apply(args(vec![node("a", &[])], vec![]))
            .await
            .expect_err("dag blocked");
        assert!(error.contains("任务模式已锁定为 'todo'"));
    }
}
