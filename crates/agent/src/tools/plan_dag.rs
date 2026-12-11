//! `plan_dag` 工具：把目标拆成有依赖的图并交给上层调度。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use agent_core::task_mode::TaskMode;

use crate::tools::task::{TaskStateStore, TaskTurn};

/// `plan_dag` 参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanDagArgs {
    /// 为什么这样拆图。
    pub rationale: String,
    /// 节点列表。
    pub nodes: Vec<DagNode>,
    /// 依赖边；`from` 必须在 `to` 之前完成。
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

/// 交给上层的图请求。
#[derive(Clone, Debug)]
pub struct DagRequest {
    pub rationale: String,
    pub nodes: Vec<DagNode>,
    pub edges: Vec<DagEdge>,
}

/// DAG 执行器：由上层实现，复用现有 `ExecutionRuntime`。
#[async_trait]
pub trait DagRunner: Send + Sync {
    async fn run(&self, session_id: &str, request: DagRequest) -> Result<String, String>;
}

/// 绑定单回合状态的 `plan_dag` 工具。
#[derive(Clone)]
pub struct PlanDag {
    turn: Arc<TaskTurn>,
    runner: Arc<dyn DagRunner>,
}

impl PlanDag {
    /// 用回合状态与执行器构造。
    pub fn new(turn: Arc<TaskTurn>, runner: Arc<dyn DagRunner>) -> Self {
        Self { turn, runner }
    }

    /// 校验、锁定、持久化并执行图。
    pub async fn apply(&self, args: PlanDagArgs) -> Result<String, String> {
        validate(&args)?;
        self.turn.claim(TaskMode::Dag).await?;

        let payload = serde_json::to_string(&serde_json::json!({
            "kind": "dag",
            "rationale": args.rationale,
            "nodes": args.nodes,
            "edges": args.edges,
        }))
        .map_err(|error| format!("serialize dag payload failed: {error}"))?;
        TaskStateStore::save(
            self.turn.store.as_ref(),
            &self.turn.session_id,
            TaskMode::Dag,
            &payload,
        )
        .await?;

        self.runner
            .run(
                &self.turn.session_id,
                DagRequest {
                    rationale: args.rationale,
                    nodes: args.nodes,
                    edges: args.edges,
                },
            )
            .await
    }
}

/// 校验节点非空且唯一、依赖引用存在、无环。
fn validate(args: &PlanDagArgs) -> Result<(), String> {
    if args.nodes.is_empty() {
        return Err("plan_dag requires at least one node".to_string());
    }

    let mut ids = HashSet::new();
    for node in &args.nodes {
        if node.id.trim().is_empty() {
            return Err("dag node id must not be empty".to_string());
        }
        if !ids.insert(node.id.as_str()) {
            return Err(format!("duplicate dag node id '{}'", node.id));
        }
    }

    for node in &args.nodes {
        for need in &node.needs {
            if !ids.contains(need.as_str()) {
                return Err(format!(
                    "node '{}' needs unknown node '{}'",
                    node.id, need
                ));
            }
            if need == &node.id {
                return Err(format!("node '{}' cannot depend on itself", node.id));
            }
        }
    }
    for edge in &args.edges {
        if !ids.contains(edge.from.as_str()) || !ids.contains(edge.to.as_str()) {
            return Err(format!(
                "edge {} -> {} references an unknown node",
                edge.from, edge.to
            ));
        }
        if edge.from == edge.to {
            return Err(format!("edge {} -> {} is a self loop", edge.from, edge.to));
        }
    }

    detect_cycle(args)
}

/// Kahn 拓扑排序判环；同时存在依赖成环返回错误。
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
            *indegree.get_mut(node.id.as_str()).expect("validated node") += 1;
        }
    }
    for edge in &args.edges {
        adjacency
            .entry(edge.from.as_str())
            .or_default()
            .push(edge.to.as_str());
        *indegree.get_mut(edge.to.as_str()).expect("validated node") += 1;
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
                let degree = indegree.get_mut(to).expect("validated node");
                *degree -= 1;
                if *degree == 0 {
                    ready.push(to);
                }
            }
        }
    }

    if visited != args.nodes.len() {
        return Err("dag contains a dependency cycle".to_string());
    }
    Ok(())
}

impl Tool for PlanDag {
    const NAME: &'static str = "plan_dag";
    type Args = PlanDagArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "Decompose the goal into a dependency graph before acting.\n\
         Edges express real data/order dependencies only; cycles are rejected.\n\
         Read-only nodes may run in parallel; write nodes run serially unless partitioned by workspace.\n\
         Re-plan only after a node fails, not on every turn."
            .to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<PlanDagArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("PlanDag")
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
        calls: StdMutex<Vec<String>>,
    }

    #[async_trait]
    impl TaskStateStore for MockStore {
        async fn save(&self, _session_id: &str, _mode: TaskMode, payload: &str) -> Result<(), String> {
            self.calls.lock().expect("lock").push(payload.to_string());
            Ok(())
        }
    }

    #[derive(Default)]
    struct MockRunner {
        calls: StdMutex<usize>,
    }

    #[async_trait]
    impl DagRunner for MockRunner {
        async fn run(&self, _session_id: &str, request: DagRequest) -> Result<String, String> {
            *self.calls.lock().expect("lock") += 1;
            Ok(format!("ran {} nodes", request.nodes.len()))
        }
    }

    fn node(id: &str, needs: &[&str]) -> DagNode {
        DagNode {
            id: id.to_string(),
            role: "explorer".to_string(),
            instruction: format!("do {id}"),
            needs: needs.iter().map(|value| value.to_string()).collect(),
        }
    }

    fn args(nodes: Vec<DagNode>, edges: Vec<DagEdge>) -> PlanDagArgs {
        PlanDagArgs {
            rationale: "test".to_string(),
            nodes,
            edges,
        }
    }

    async fn tool() -> (PlanDag, Arc<MockStore>, Arc<MockRunner>) {
        let store = Arc::new(MockStore::default());
        let runner = Arc::new(MockRunner::default());
        let turn = Arc::new(TaskTurn::new("s1", store.clone()));
        (PlanDag::new(turn, runner.clone()), store, runner)
    }

    #[tokio::test]
    async fn valid_graph_runs_once_and_persists() {
        let (tool, store, runner) = tool().await;
        let out = tool
            .apply(args(
                vec![node("a", &[]), node("b", &["a"])],
                vec![DagEdge {
                    from: "a".to_string(),
                    to: "b".to_string(),
                }],
            ))
            .await
            .expect("apply");
        assert!(out.contains("2 nodes"));
        assert_eq!(*runner.calls.lock().expect("lock"), 1);
        assert_eq!(store.calls.lock().expect("lock").len(), 1);
    }

    #[tokio::test]
    async fn duplicate_ids_are_rejected() {
        let (tool, store, runner) = tool().await;
        let error = tool
            .apply(args(vec![node("a", &[]), node("a", &[])], Vec::new()))
            .await
            .expect_err("duplicate");
        assert!(error.contains("duplicate"));
        assert_eq!(*runner.calls.lock().expect("lock"), 0);
        assert!(store.calls.lock().expect("lock").is_empty());
    }

    #[tokio::test]
    async fn unknown_reference_is_rejected() {
        let (tool, _store, runner) = tool().await;
        let error = tool
            .apply(args(vec![node("a", &["missing"])], Vec::new()))
            .await
            .expect_err("unknown ref");
        assert!(error.contains("unknown node"));
        assert_eq!(*runner.calls.lock().expect("lock"), 0);
    }

    #[tokio::test]
    async fn cycle_is_rejected() {
        let (tool, _store, runner) = tool().await;
        let error = tool
            .apply(args(
                vec![node("a", &["b"]), node("b", &["a"])],
                Vec::new(),
            ))
            .await
            .expect_err("cycle");
        assert!(error.contains("cycle"));
        assert_eq!(*runner.calls.lock().expect("lock"), 0);
    }

    #[tokio::test]
    async fn todo_lock_blocks_dag() {
        let runner = Arc::new(MockRunner::default());
        let pinned = TaskTurn::pinned("s1", TaskMode::Todo, Arc::new(MockStore::default()));
        let tool = PlanDag::new(Arc::new(pinned), runner.clone());

        let error = tool
            .apply(args(vec![node("a", &[])], Vec::new()))
            .await
            .expect_err("locked to todo");
        assert!(error.contains("locked to 'todo'"));
        assert_eq!(*runner.calls.lock().expect("lock"), 0);
    }
}
