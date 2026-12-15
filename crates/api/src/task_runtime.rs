//! 任务模式的 API 侧实现：任务状态落库与 DAG 执行适配。

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use tokio::sync::Mutex;

use agent_core::db::repository::Database;
use agent_core::db::models::SessionTaskState;
use agent_core::llm_trace::TraceCtx;
use agent_core::task_mode::TaskMode;
use agent_engine::orchestrator::plan_types::{
    ExecStep, ExecutionPlan, PlanBudget, PlanEdge, PlanRunMode, PlanSource, PlanStatus, PlanStep,
    StepStatus,
};
use agent_engine::orchestrator::runtime::{ExecutionRuntime, ScopeUsageSink};
use agent_engine::tools::plan_dag::{DagRequest, DagRunner};
use agent_engine::tools::registry::{ToolRegistry, ToolResolver};
use agent_engine::tools::task::TaskStateStore;
use agent_engine::workers::agent_def::AgentCatalog;
use agent_llm::provider::ProviderRegistry;

use crate::state::AppState;

/// 把任务载荷写进 `session_task_state`，并向前端推送状态变更。
pub struct DbTaskStateStore {
    db: Arc<Mutex<Database>>,
    events: Arc<dyn agent_core::events::EventSink>,
    /// 本回合是否已推送过 `task_mode_chosen`；模式一经锁定只需通知一次。
    chosen_emitted: AtomicBool,
}

impl DbTaskStateStore {
    /// 用共享数据库与事件出口构造。
    pub fn new(db: Arc<Mutex<Database>>, events: Arc<dyn agent_core::events::EventSink>) -> Self {
        Self {
            db,
            events,
            chosen_emitted: AtomicBool::new(false),
        }
    }
}

#[async_trait]
impl TaskStateStore for DbTaskStateStore {
    async fn save(&self, session_id: &str, mode: TaskMode, payload: &str) -> Result<(), String> {
        let state = SessionTaskState {
            session_id: session_id.to_string(),
            mode: mode.as_str().to_string(),
            payload: payload.to_string(),
            updated_at: Utc::now().to_rfc3339(),
        };
        let db = self.db.lock().await;
        db.upsert_session_task_state(&state)
            .map_err(|error| format!("save task state failed: {error}"))?;
        drop(db);

        if !self
            .chosen_emitted
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            self.events.emit(
                "task_mode_chosen",
                Some(session_id),
                None,
                serde_json::json!({ "mode": mode.as_str() }),
            );
        }
        // 载荷是工具写入的 JSON；解析失败时整串下发，前端按原始文本兜底。
        let task = serde_json::from_str::<serde_json::Value>(payload)
            .unwrap_or_else(|_| serde_json::Value::String(payload.to_string()));
        self.events.emit(
            "task_state_updated",
            Some(session_id),
            None,
            serde_json::json!({ "mode": mode.as_str(), "task": task }),
        );
        Ok(())
    }
}

/// 把 `plan_dag` 的图请求交给现有 `ExecutionRuntime`。
///
/// `AppState` 本身不是 `Clone`，这里只持有执行所需的共享句柄，
/// 保证 runner 能作为 `'static` 工具依赖存进工具表。
#[derive(Clone)]
pub struct TurnDagRunner {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
    db: Arc<Mutex<Database>>,
    agents: Arc<std::sync::RwLock<Arc<AgentCatalog>>>,
    resolver: Arc<dyn ToolResolver>,
    events: Arc<dyn agent_core::events::EventSink>,
    traces: Arc<crate::state::TurnTraceBook>,
    usage_sink: Arc<dyn ScopeUsageSink>,
    model_id: String,
    workspace: Option<std::path::PathBuf>,
    turn_id: String,
    prompts: agent_core::prompts::PromptStore,
}

impl TurnDagRunner {
    /// 用当前回合上下文构造；工作区与模型沿用主回合。
    pub fn new(
        state: &AppState,
        model_id: String,
        workspace: Option<std::path::PathBuf>,
        turn_id: String,
    ) -> Self {
        Self {
            providers: state.providers.clone(),
            tools: state.tools.clone(),
            db: state.db.clone(),
            agents: state.agents.clone(),
            resolver: state.tool_resolver.clone(),
            events: state.events.clone(),
            traces: state.llm_traces.clone(),
            usage_sink: state.usage_sink(),
            model_id,
            workspace,
            turn_id,
            prompts: state.prompts.clone(),
        }
    }
}

fn build_plan(session_id: &str, request: &DagRequest) -> ExecutionPlan {
    let steps = request
        .nodes
        .iter()
        .map(|node| PlanStep {
            id: node.id.clone(),
            label: node.instruction.clone(),
            execution: ExecStep::AgentTask {
                instruction: node.instruction.clone(),
                model_id: None,
                max_iterations: None,
                allowed_tools: None,
                temperature: None,
                task_appendix: None,
                role: Some(node.role.clone()),
            },
            status: StepStatus::Pending,
            result: None,
            error: None,
            started_at: None,
            duration_ms: None,
            intent_id: None,
            confidence: None,
            uncertain: false,
            scope: None,
            prompt_appendix: None,
            workflow: None,
        })
        .collect();
    let edges = request
        .edges
        .iter()
        .map(|edge| PlanEdge::new(edge.from.clone(), edge.to.clone()))
        .collect();

    ExecutionPlan {
        id: uuid::Uuid::new_v4().to_string(),
        session_id: session_id.to_string(),
        source: PlanSource::Dynamic {
            goal: request.rationale.clone(),
            generated_by: "plan_dag".to_string(),
        },
        steps,
        status: PlanStatus::Pending,
        created_at: Utc::now().to_rfc3339(),
        finished_at: None,
        rationale: Some(request.rationale.clone()),
        edges,
    }
}

#[async_trait]
impl DagRunner for TurnDagRunner {
    async fn run(&self, session_id: &str, request: DagRequest) -> Result<String, String> {
        let plan = build_plan(session_id, &request);
        let total = plan.steps.len();
        PlanBudget::default().check(&plan)?;

        let runtime = ExecutionRuntime::new(
            self.providers.clone(),
            self.tools.clone(),
            self.db.clone(),
        )
        .with_agent_catalog(self.agents.read().ok().map(|guard| Arc::clone(&guard)))
        .with_prompts(self.prompts.clone())
        .with_session_id(Some(session_id.to_string()))
        .with_resolver(self.resolver.clone())
        .with_usage_sink(self.usage_sink.clone())
        .with_events(self.events.clone())
        .with_system_prompt(None)
        .with_session_model(Some(self.model_id.clone()))
        .with_workspace(self.workspace.clone())
        .with_trace(Some(TraceCtx {
            sink: self.traces.clone(),
            turn_id: self.turn_id.clone(),
            session_id: session_id.to_string(),
            stage: "execute".to_string(),
        }));

        let (tx, mut rx) = tokio::sync::mpsc::channel::<agent_engine::orchestrator::plan_types::PlanProgressEvent>(32);
        tokio::spawn(async move { while rx.recv().await.is_some() {} });

        let result = runtime
            .run(
                plan,
                tx,
                Arc::new(AtomicBool::new(false)),
                Arc::new(AtomicBool::new(false)),
                PlanRunMode::Interactive,
            )
            .await;

        match result {
            Ok(outcome) => Ok(format!(
                "dag completed: {} of {} steps",
                outcome.completed.len(),
                total
            )),
            Err(failure) => Err(format!(
                "{} ({} of {} steps completed)",
                failure.message,
                failure.completed.len(),
                total
            )),
        }
    }
}
