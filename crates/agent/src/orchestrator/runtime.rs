//! 计划执行运行时：按顺序驱动 `ExecutionPlan` 的步骤，并同步落库与上报进度。
//!
//! 职责边界：
//! - 只负责「执行 + 状态持久化 + 事件上报」，不负责生成计划（见 `planner`）；
//! - 单个步骤的调度细节在 `executor` 子模块；
//! - 持久化失败只记日志、不改变控制流，避免因为历史记录写失败而中断正在跑的步骤。
//!
//! 约束：进度事件字段与写入 DB 的状态取值是前端与断点续跑的依据，不可随意改动。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use futures::future::join_all;
use serde_json::Value;
use tokio::sync::{mpsc, Mutex};

use crate::fast_loop::ToolLoop;
use crate::workers::agent_def::AgentCatalog;
use crate::orchestrator::plan_error::ExecutionError;
use crate::orchestrator::plan_types::*;
use crate::orchestrator::planner::LlmPlanner;
use crate::tools::registry::ToolRegistry;
use crate::workers::profile::{AgentProfile, ConcurrencyClass};
use agent_core::db::repository::Database;
use agent_core::events::emit_serde;
use agent_core::util::truncate_chars;
use agent_llm::provider::ProviderRegistry;
use rig::completion::Message;

mod executor;

/// 写入 `sessions.mode` 的自主执行标记。
const SESSION_MODE_AUTONOMOUS: &str = "autonomous";
/// 结果摘要最多保留的字符数（按字符而非字节，避免切断中文）。
const RESULT_SUMMARY_CHARS: usize = 100;
/// 计划来源描述中目标文本最多保留的字符数。
const GOAL_DESC_CHARS: usize = 50;

/// 资源使用反馈接收端：计划执行成功后上报「收窄可见集合 + 实际调用集合」。
///
/// 实现方负责聚合与持久化；运行时只在成功出口调用一次。
pub trait ScopeUsageSink: Send + Sync {
    fn record_usage(&self, scoped: Vec<String>, used: Vec<String>);
}

/// 执行计划的运行时。
///
/// 持有 LLM provider、工具注册表与数据库连接；每次 [`Self::run`] 会按顺序
/// 执行计划中的步骤，并在每个关键节点写 checkpoint、向前端推送进度事件。
pub struct ExecutionRuntime {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
    db: Arc<Mutex<Database>>,
    events: Option<Arc<dyn agent_core::events::EventSink>>,
    /// 运行级工具白名单；`None` 表示不限制。
    allowed_tools: Option<Vec<String>>,
    /// 运行级工具总开关。
    tools_enabled: bool,
    /// 会话工作区根目录（内置工具的基准目录）；`None` 时用注册表默认根目录。
    workspace: Option<std::path::PathBuf>,
    /// agent 任务的可选系统提示词（缺省时回落到内置文案）。
    system_prompt: Option<String>,
    /// agent 任务未单独指定时的默认迭代上限。
    max_iterations: Option<usize>,
    /// 会话当前模型；步骤未指定 `model_id` 时优先用它，而不是全局默认模型。
    session_model_id: Option<String>,
    /// 按需解析钩子（MCP 按需连接）；`None` 表示不做按需连接。
    resolver: Option<Arc<dyn crate::tools::registry::ToolResolver>>,
    /// 资源使用反馈接收端；`None` 表示不采集。
    usage_sink: Option<Arc<dyn ScopeUsageSink>>,
    /// 本次运行实际调用过的工具（规范名，去重）。
    used_tools: std::sync::Mutex<Vec<String>>,
    /// 原文留痕出口；`None` 表示不记录（内部调用与测试）。
    trace: Option<agent_core::llm_trace::TraceCtx>,
    /// 运行时 agent 目录；`None` 时角色只认内置静态 profile。
    agent_catalog: Option<Arc<AgentCatalog>>,
    /// 提示词快照句柄；角色与默认提示都从这里解析。
    prompts: agent_core::prompts::PromptStore,
    /// 本次执行所属会话；用于给审批事件补会话归属。
    session_id: Option<String>,
    /// 运行预算：节点数、重规划次数与 LLM 型步骤估算。
    budget: PlanBudget,
    /// 本运行时实例是否已用过重规划机会，防止递归重规划。
    replan_used: AtomicBool,
}

impl ExecutionRuntime {
    /// 用共享的 provider、工具注册表与数据库构造运行时。
    ///
    /// 默认不限制工具、不覆盖系统提示词；需要收紧策略时用 `with_*` 方法。
    pub fn new(
        providers: Arc<Mutex<ProviderRegistry>>,
        tools: Arc<Mutex<ToolRegistry>>,
        db: Arc<Mutex<Database>>,
    ) -> Self {
        Self {
            providers,
            tools,
            db,
            events: None,
            allowed_tools: None,
            tools_enabled: true,
            workspace: None,
            system_prompt: None,
            max_iterations: None,
            session_model_id: None,
            resolver: None,
            usage_sink: None,
            used_tools: std::sync::Mutex::new(Vec::new()),
            trace: None,
            agent_catalog: None,
            session_id: None,
            prompts: agent_core::prompts::builtin_store(),            budget: PlanBudget::default(),
            replan_used: AtomicBool::new(false),
        }
    }

    /// 覆盖默认运行预算。
    pub fn with_budget(mut self, budget: PlanBudget) -> Self {
        self.budget = budget;
        self
    }

    /// 绑定原文留痕出口：执行计划里每次子调用都会投递一条记录。
    pub fn with_trace(mut self, trace: Option<agent_core::llm_trace::TraceCtx>) -> Self {
        self.trace = trace;
        self
    }

    /// 绑定运行时 agent 目录：步骤里的 `role` 先按目录解析工具集与步骤上限。
    pub fn with_agent_catalog(mut self, catalog: Option<Arc<AgentCatalog>>) -> Self {
        self.agent_catalog = catalog;
        self
    }

    /// 注入提示词快照句柄；角色与默认提示从这里解析，热加载后自动生效。
    pub fn with_prompts(mut self, prompts: agent_core::prompts::PromptStore) -> Self {
        self.prompts = prompts;
        self
    }

    /// 绑定本次执行所属会话：审批事件据此标注发起方。
    pub fn with_session_id(mut self, session_id: Option<String>) -> Self {
        self.session_id = session_id;
        self
    }

    /// 注入按需解析钩子（MCP 按需连接）。
    ///
    /// 解析在调用期进行，且发生在获取注册表锁之前，避免与连接流程互锁。
    pub fn with_resolver(
        mut self,
        resolver: Arc<dyn crate::tools::registry::ToolResolver>,
    ) -> Self {
        self.resolver = Some(resolver);
        self
    }

    /// 注入资源使用反馈接收端。
    pub fn with_usage_sink(mut self, sink: Arc<dyn ScopeUsageSink>) -> Self {
        self.usage_sink = Some(sink);
        self
    }

    /// 绑定事件出口，使执行日志可以推送到前端。
    pub fn with_events(mut self, events: Arc<dyn agent_core::events::EventSink>) -> Self {
        self.events = Some(events);
        self
    }

    /// 设置运行级工具策略。
    ///
    /// `allowed_tools = None` 表示不设白名单；`Some(vec![])` 表示一个工具都不允许。
    /// 当 `tools_enabled` 为 `false` 时，任何 `ToolCall` 步骤以及任何请求工具的
    /// `AgentTask` 都会在执行前被拒绝。
    /// 绑定会话工作区：本次运行的文件工具与 shell 以它为根目录。
    pub fn with_workspace(mut self, workspace: Option<std::path::PathBuf>) -> Self {
        self.workspace = workspace;
        self
    }

    pub fn with_tool_policy(
        mut self,
        allowed_tools: Option<Vec<String>>,
        tools_enabled: bool,
    ) -> Self {
        self.allowed_tools = allowed_tools;
        self.tools_enabled = tools_enabled;
        self
    }

    /// 覆盖 `AgentTask` 步骤使用的系统提示词。
    /// 缺省或为空时使用内置的 agent 任务提示词。
    pub fn with_system_prompt(mut self, system_prompt: Option<String>) -> Self {
        self.system_prompt = system_prompt;
        self
    }

    /// 绑定会话当前模型：步骤未指定 `model_id` 时优先用它。
    ///
    /// 缺省时才回退到全局默认模型。旧计划或模型生成的计划常常不带
    /// `model_id`，没有这一层会静默改用全局默认（例如 OpenAI）。
    pub fn with_session_model(mut self, model_id: Option<String>) -> Self {
        self.session_model_id = model_id.filter(|id| !id.is_empty());
        self
    }

    /// 为未单独指定迭代上限的 `AgentTask` 步骤提供默认值。
    pub fn with_max_iterations(mut self, max_iterations: Option<usize>) -> Self {
        self.max_iterations = max_iterations;
        self
    }

    /// 向前端推送执行日志（仅在绑定了事件出口时生效）。
    fn emit_log(&self, level: &str, step: &str, message: String) {
        if let Some(ref events) = self.events {
            let entry = ExecutionLogEntry::new(level, step, message);
            emit_serde(events.as_ref(), "execution_log", None, None, &entry);
        }
    }

    /// 向前端上报当前阶段（空内容 chunk）；没有事件出口时静默跳过。
    fn emit_phase(&self, phase: &str) {
        if let Some(ref events) = self.events {
            let chunk = agent_core::ipc::StreamChunk {
                content: String::new(),
                done: false,
                tool_calls: None,
                phase: Some(phase.to_string()),
            };
            emit_serde(events.as_ref(), "stream_chunk", None, None, &chunk);
        }
    }

    /// 执行一个 Plan，通过 event_tx 发射进度事件。
    ///
    /// 旧版入口：以 [`PlanRunMode::Autonomous`] 运行，只报告成功或
    /// [`ExecutionError`]。需要在失败时拿到部分结果的调用方应改用 [`Self::run`]。
    pub async fn execute(
        &self,
        plan: ExecutionPlan,
        event_tx: mpsc::Sender<PlanProgressEvent>,
        cancel_flag: Arc<AtomicBool>,
        pause_flag: Arc<AtomicBool>,
    ) -> Result<(), ExecutionError> {
        self.run(
            plan,
            event_tx,
            cancel_flag,
            pause_flag,
            PlanRunMode::Autonomous,
        )
        .await
        .map(|_| ())
        .map_err(|failure| failure.to_execution_error())
    }

    /// 执行一个 Plan；节点失败时最多用「已完成结果 + 错误」重规划一次。
    ///
    /// 取消不触发重规划；重规划后的计划仍需通过运行预算。两次都失败时返回
    /// 第一次的 `PlanFailure`（partial）；重规划成功则合并两段已完成步骤。
    pub async fn run(
        &self,
        plan: ExecutionPlan,
        event_tx: mpsc::Sender<PlanProgressEvent>,
        cancel_flag: Arc<AtomicBool>,
        pause_flag: Arc<AtomicBool>,
        mode: PlanRunMode,
    ) -> Result<PlanOutcome, PlanFailure> {
        let first = self
            .run_once(
                plan.clone(),
                event_tx.clone(),
                cancel_flag.clone(),
                pause_flag.clone(),
                mode,
            )
            .await;

        let failure = match first {
            Ok(outcome) => return Ok(outcome),
            Err(failure) => failure,
        };
        if failure.message == ExecutionError::Cancelled.to_string()
            || self.budget.max_replans == 0
            || self.replan_used.swap(true, Ordering::SeqCst)
        {
            return Err(failure);
        }

        let Some(replanned) = self.build_replan(&plan, &failure).await else {
            return Err(failure);
        };
        if let Err(reason) = self.budget.check(&replanned) {
            log::warn!("replanned plan exceeds budget, returning partial: {}", reason);
            return Err(failure);
        }

        match self
            .run_once(replanned, event_tx, cancel_flag, pause_flag, mode)
            .await
        {
            Ok(mut outcome) => {
                let mut completed = failure.completed.clone();
                completed.extend(outcome.completed);
                outcome.completed = completed;
                Ok(outcome)
            }
            Err(second) => {
                log::warn!("replanned plan also failed: {}", second.message);
                Err(failure)
            }
        }
    }

    /// 用已完成结果与失败原因生成一次修订计划；没有目标文本或规划失败时返回 `None`。
    async fn build_replan(
        &self,
        plan: &ExecutionPlan,
        failure: &PlanFailure,
    ) -> Option<ExecutionPlan> {
        let PlanSource::Dynamic { goal, .. } = &plan.source else {
            return None;
        };
        let done = upstream_context(&failure.completed).unwrap_or_else(|| "none".to_string());
        let prompt = format!(
            "Original goal: {goal}\n\nCompleted steps:\n{done}\n\nStep '{}' failed: {}\n\n\
             Produce a revised plan that keeps the completed work and avoids this failure.",
            failure.failed_step, failure.message
        );

        let planner = LlmPlanner::new(self.providers.clone(), self.tools.clone())
            .with_prompts(self.prompts.clone());
        match planner
            .generate_plan(&prompt, &plan.session_id, self.session_model_id.as_deref())
            .await
        {
            Ok(mut plan) => {
                // 重规划计划同样以验证步骤收尾，仍受运行预算约束。
                append_verify_step(&mut plan, self.budget.max_nodes);
                Some(plan)
            }
            Err(error) => {
                log::warn!("replan failed to generate a plan: {}", error);
                None
            }
        }
    }

    /// 单次执行（不重规划），失败时保留已完成进度。
    ///
    /// 取消同样通过 [`PlanFailure`] 返回，`message` 为旧版的 cancelled 文案，
    /// 便于 [`Self::execute`] 映射回 [`ExecutionError::Cancelled`]。
    async fn run_once(
        &self,
        plan: ExecutionPlan,
        event_tx: mpsc::Sender<PlanProgressEvent>,
        cancel_flag: Arc<AtomicBool>,
        pause_flag: Arc<AtomicBool>,
        mode: PlanRunMode,
    ) -> Result<PlanOutcome, PlanFailure> {
        let plan_id = plan.id.clone();
        let session_id = plan.session_id.clone();
        let total_steps = plan.steps.len();
        let writes_session_state = mode.writes_session_state();
        let writes_session_mode = mode.writes_session_mode();

        self.log_run_start(&plan, total_steps);
        // 三种模式都持久化计划记录，作为历史留存。
        self.persist_plan(&plan).await;

        // 自主模式接管 `sessions.mode`；会话级计划只写活跃计划与执行状态。
        if writes_session_state {
            self.mark_session_running(&session_id, &plan_id, writes_session_mode)
                .await;
        }

        // 带依赖边时走 ready 集合调度；无依赖边的旧计划保持严格顺序执行。
        if !plan.edges.is_empty() {
            return self
                .run_dag(
                    &plan,
                    &plan_id,
                    &session_id,
                    total_steps,
                    writes_session_state,
                    cancel_flag,
                    pause_flag,
                    event_tx,
                )
                .await;
        }

        let mut completed: Vec<CompletedStep> = Vec::new();

        for (i, step) in plan.steps.iter().enumerate() {
            // 断点续跑：已完成或用户跳过的步骤不重复执行。
            if matches!(step.status, StepStatus::Completed | StepStatus::Skipped) {
                continue;
            }
            let completed_steps = completed.len();

            if cancel_flag.load(Ordering::Relaxed) {
                return Err(self
                    .abort_cancelled(
                        &plan_id,
                        &session_id,
                        i,
                        &step.label,
                        total_steps,
                        &completed,
                        writes_session_state,
                        &event_tx,
                    )
                    .await);
            }

            // 暂停期间自旋等待，每 200ms 检查一次取消标记。
            while pause_flag.load(Ordering::Relaxed) {
                if writes_session_state {
                    self.set_session_status(
                        &session_id,
                        ExecStatus::Paused {
                            step_index: i,
                            reason: "user_paused".to_string(),
                        },
                    )
                    .await;
                }
                tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
                if cancel_flag.load(Ordering::Relaxed) {
                    return Err(self
                        .abort_cancelled(
                            &plan_id,
                            &session_id,
                            i,
                            &step.label,
                            total_steps,
                            &completed,
                            writes_session_state,
                            &event_tx,
                        )
                        .await);
                }
            }

            Self::send_progress(
                &event_tx,
                PlanProgressEvent::new(
                    plan_id.as_str(),
                    session_id.as_str(),
                    "step_started",
                    total_steps,
                    completed_steps,
                )
                .with_step_index(i)
                .with_step_label(step.label.clone()),
            )
            .await;

            self.emit_log(
                "info",
                "execution",
                format!("步骤 {}/{} 开始: {}", i + 1, total_steps, step.label),
            );

            let step_start = Instant::now();
            let upstream = upstream_context(&completed);
            let result = self
                .execute_step(
                    &step.execution,
                    &step.id,
                    upstream.as_deref(),
                    cancel_flag.clone(),
                    event_tx.clone(),
                )
                .await;

            match result {
                Ok(val) => {
                    let duration = step_start.elapsed().as_millis() as u64;
                    self.emit_log(
                        "info",
                        "execution",
                        format!(
                            "步骤 {}/{} 完成 ({}ms): {}",
                            i + 1,
                            total_steps,
                            duration,
                            step.label
                        ),
                    );
                    self.checkpoint_step_completed(&plan_id, step, i, duration, &val)
                        .await;

                    completed.push(CompletedStep {
                        index: i,
                        id: step.id.clone(),
                        label: step.label.clone(),
                        result: val.clone(),
                    });

                    let mut event = PlanProgressEvent::new(
                        plan_id.as_str(),
                        session_id.as_str(),
                        "step_completed",
                        total_steps,
                        completed.len(),
                    )
                    .with_step_index(i)
                    .with_step_label(step.label.clone());
                    if let Some(summary) = result_summary(&val) {
                        event = event.with_result_summary(summary);
                    }
                    Self::send_progress(&event_tx, event).await;
                }
                Err(e) => {
                    let duration = step_start.elapsed().as_millis() as u64;
                    self.emit_log(
                        "error",
                        "execution",
                        format!(
                            "步骤 {}/{} 失败: {} — {}",
                            i + 1,
                            total_steps,
                            step.label,
                            e
                        ),
                    );
                    self.checkpoint_step_failed(&plan_id, step, i, duration, &e)
                        .await;

                    let completed_steps = completed.len();

                    Self::send_progress(
                        &event_tx,
                        PlanProgressEvent::new(
                            plan_id.as_str(),
                            session_id.as_str(),
                            "step_failed",
                            total_steps,
                            completed_steps,
                        )
                        .with_step_index(i)
                        .with_step_label(step.label.clone())
                        .with_error(e.to_string()),
                    )
                    .await;

                    self.set_plan_status(
                        &plan_id,
                        PlanStatus::Failed,
                        Some(&Utc::now().to_rfc3339()),
                    )
                    .await;
                    if writes_session_state {
                        self.set_session_status(
                            &session_id,
                            ExecStatus::Failed {
                                step_index: i,
                                error: e.to_string(),
                            },
                        )
                        .await;
                    }

                    Self::send_progress(
                        &event_tx,
                        PlanProgressEvent::new(
                            plan_id.as_str(),
                            session_id.as_str(),
                            "plan_failed",
                            total_steps,
                            completed_steps,
                        )
                        .with_step_index(i)
                        .with_error(e.to_string()),
                    )
                    .await;

                    return Err(PlanFailure {
                        completed,
                        failed_step: step.label.clone(),
                        message: e.to_string(),
                    });
                }
            }
        }

        let completed_steps = completed.len();

        self.emit_log(
            "info",
            "execution",
            format!("执行计划完成: {}/{} 步成功", completed_steps, total_steps),
        );
        let finished_at = Utc::now().to_rfc3339();
        self.set_plan_status(&plan_id, PlanStatus::Completed, Some(&finished_at))
            .await;
        if writes_session_state {
            self.set_session_status(
                &session_id,
                ExecStatus::Completed {
                    finished_at: finished_at.clone(),
                },
            )
            .await;
        }

        Self::send_progress(
            &event_tx,
            PlanProgressEvent::new(
                plan_id.as_str(),
                session_id.as_str(),
                "plan_completed",
                total_steps,
                completed_steps,
            ),
        )
        .await;

        self.report_usage().await;

        Ok(PlanOutcome {
            plan_id,
            session_id,
            completed,
        })
    }

    /// 依赖感知调度：反复执行依赖已完成的 ready 步骤。
    ///
    /// 读角色（`ConcurrencyClass::ReadParallel`）的 ready 步骤并发执行；写角色、
    /// 未知角色与非 agent 步骤一次一个串行执行。计划成环时返回失败。
    #[allow(clippy::too_many_arguments)]
    async fn run_dag(
        &self,
        plan: &ExecutionPlan,
        plan_id: &str,
        session_id: &str,
        total_steps: usize,
        writes_session_state: bool,
        cancel_flag: Arc<AtomicBool>,
        pause_flag: Arc<AtomicBool>,
        event_tx: mpsc::Sender<PlanProgressEvent>,
    ) -> Result<PlanOutcome, PlanFailure> {
        let deps = dependency_table(&plan.steps, &plan.edges);
        let mut done = vec![false; plan.steps.len()];
        let mut pending: Vec<usize> = Vec::new();
        for (i, step) in plan.steps.iter().enumerate() {
            if matches!(step.status, StepStatus::Completed | StepStatus::Skipped) {
                done[i] = true;
            } else {
                pending.push(i);
            }
        }

        let mut completed: Vec<CompletedStep> = Vec::new();

        while !pending.is_empty() {
            let first_pending = pending[0];
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(self
                    .abort_cancelled(
                        plan_id,
                        session_id,
                        first_pending,
                        &plan.steps[first_pending].label,
                        total_steps,
                        &completed,
                        writes_session_state,
                        &event_tx,
                    )
                    .await);
            }
            while pause_flag.load(Ordering::Relaxed) {
                if writes_session_state {
                    self.set_session_status(
                        session_id,
                        ExecStatus::Paused {
                            step_index: first_pending,
                            reason: "user_paused".to_string(),
                        },
                    )
                    .await;
                }
                tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
                if cancel_flag.load(Ordering::Relaxed) {
                    return Err(self
                        .abort_cancelled(
                            plan_id,
                            session_id,
                            first_pending,
                            &plan.steps[first_pending].label,
                            total_steps,
                            &completed,
                            writes_session_state,
                            &event_tx,
                        )
                        .await);
                }
            }

            let ready = ready_steps(&deps, &done, &pending);
            if ready.is_empty() {
                let waiting: Vec<&str> = pending
                    .iter()
                    .map(|&i| plan.steps[i].label.as_str())
                    .collect();
                let message = format!(
                    "dependency cycle detected among steps: {}",
                    waiting.join(", ")
                );
                self.fail_dag_plan(
                    plan_id,
                    session_id,
                    total_steps,
                    &plan.steps[first_pending].label,
                    first_pending,
                    &message,
                    &completed,
                    writes_session_state,
                    &event_tx,
                )
                .await;
                return Err(PlanFailure {
                    completed,
                    failed_step: plan.steps[first_pending].label.clone(),
                    message,
                });
            }

            let (parallel, serial): (Vec<usize>, Vec<usize>) = ready
                .into_iter()
                .partition(|&i| {
                    is_parallel_safe(&plan.steps[i].execution, self.agent_catalog.as_deref())
                });

            if !parallel.is_empty() {
                let upstreams: Vec<Option<String>> = parallel
                    .iter()
                    .map(|&i| upstream_for(i, &deps, &completed))
                    .collect();
                let futures = parallel
                    .iter()
                    .zip(upstreams.iter())
                    .map(|(&i, upstream)| {
                        self.execute_dag_step(
                            plan_id,
                            session_id,
                            total_steps,
                            &plan.steps[i],
                            i,
                            completed.len(),
                            upstream.as_deref(),
                            cancel_flag.clone(),
                            event_tx.clone(),
                            writes_session_state,
                        )
                    });
                let results = join_all(futures).await;

                let mut first_error: Option<(usize, String)> = None;
                for (offset, result) in results.into_iter().enumerate() {
                    let i = parallel[offset];
                    match result {
                        Ok(value) => {
                            done[i] = true;
                            completed.push(CompletedStep {
                                index: i,
                                id: plan.steps[i].id.clone(),
                                label: plan.steps[i].label.clone(),
                                result: value,
                            });
                        }
                        Err(error) => {
                            if first_error.is_none() {
                                first_error = Some((i, error));
                            }
                        }
                    }
                }

                if let Some((i, error)) = first_error {
                    Self::send_progress(
                        &event_tx,
                        PlanProgressEvent::new(
                            plan_id,
                            session_id,
                            "plan_failed",
                            total_steps,
                            completed.len(),
                        )
                        .with_step_index(i)
                        .with_error(error.clone()),
                    )
                    .await;
                    return Err(PlanFailure {
                        completed,
                        failed_step: plan.steps[i].label.clone(),
                        message: error,
                    });
                }
            }

            for i in serial {
                if cancel_flag.load(Ordering::Relaxed) {
                    return Err(self
                        .abort_cancelled(
                            plan_id,
                            session_id,
                            i,
                            &plan.steps[i].label,
                            total_steps,
                            &completed,
                            writes_session_state,
                            &event_tx,
                        )
                        .await);
                }
                let upstream = upstream_for(i, &deps, &completed);
                let result = self
                    .execute_dag_step(
                        plan_id,
                        session_id,
                        total_steps,
                        &plan.steps[i],
                        i,
                        completed.len(),
                        upstream.as_deref(),
                        cancel_flag.clone(),
                        event_tx.clone(),
                        writes_session_state,
                    )
                    .await;
                match result {
                    Ok(value) => {
                        done[i] = true;
                        completed.push(CompletedStep {
                            index: i,
                            id: plan.steps[i].id.clone(),
                            label: plan.steps[i].label.clone(),
                            result: value,
                        });
                    }
                    Err(error) => {
                        Self::send_progress(
                            &event_tx,
                            PlanProgressEvent::new(
                                plan_id,
                                session_id,
                                "plan_failed",
                                total_steps,
                                completed.len(),
                            )
                            .with_step_index(i)
                            .with_error(error.clone()),
                        )
                        .await;
                        return Err(PlanFailure {
                            completed,
                            failed_step: plan.steps[i].label.clone(),
                            message: error,
                        });
                    }
                }
            }

            pending.retain(|i| !done[*i]);
        }

        let completed_steps = completed.len();
        self.emit_log(
            "info",
            "execution",
            format!("执行计划完成: {}/{} 步成功", completed_steps, total_steps),
        );
        let finished_at = Utc::now().to_rfc3339();
        self.set_plan_status(plan_id, PlanStatus::Completed, Some(&finished_at))
            .await;
        if writes_session_state {
            self.set_session_status(
                session_id,
                ExecStatus::Completed {
                    finished_at: finished_at.clone(),
                },
            )
            .await;
        }
        Self::send_progress(
            &event_tx,
            PlanProgressEvent::new(
                plan_id,
                session_id,
                "plan_completed",
                total_steps,
                completed_steps,
            ),
        )
        .await;

        self.report_usage().await;

        Ok(PlanOutcome {
            plan_id: plan_id.to_string(),
            session_id: session_id.to_string(),
            completed,
        })
    }

    /// 执行 DAG 中的单个步骤，并完成进度事件与持久化。
    ///
    /// 返回步骤结果；失败时写失败状态并返回错误文本，计划级失败由调用方收尾。
    #[allow(clippy::too_many_arguments)]
    async fn execute_dag_step(
        &self,
        plan_id: &str,
        session_id: &str,
        total_steps: usize,
        step: &PlanStep,
        index: usize,
        completed_count: usize,
        upstream: Option<&str>,
        cancel_flag: Arc<AtomicBool>,
        event_tx: mpsc::Sender<PlanProgressEvent>,
        writes_session_state: bool,
    ) -> Result<Value, String> {
        Self::send_progress(
            &event_tx,
            PlanProgressEvent::new(
                plan_id,
                session_id,
                "step_started",
                total_steps,
                completed_count,
            )
            .with_step_index(index)
            .with_step_label(step.label.clone()),
        )
        .await;
        self.emit_log(
            "info",
            "execution",
            format!("步骤 {}/{} 开始: {}", index + 1, total_steps, step.label),
        );

        let step_start = Instant::now();
        let result = self
            .execute_step(
                &step.execution,
                &step.id,
                upstream,
                cancel_flag,
                event_tx.clone(),
            )
            .await;
        let duration = step_start.elapsed().as_millis() as u64;

        match result {
            Ok(value) => {
                self.emit_log(
                    "info",
                    "execution",
                    format!(
                        "步骤 {}/{} 完成 ({}ms): {}",
                        index + 1,
                        total_steps,
                        duration,
                        step.label
                    ),
                );
                self.checkpoint_step_completed(plan_id, step, index, duration, &value)
                    .await;

                let mut event = PlanProgressEvent::new(
                    plan_id,
                    session_id,
                    "step_completed",
                    total_steps,
                    completed_count + 1,
                )
                .with_step_index(index)
                .with_step_label(step.label.clone());
                if let Some(summary) = result_summary(&value) {
                    event = event.with_result_summary(summary);
                }
                Self::send_progress(&event_tx, event).await;
                Ok(value)
            }
            Err(error) => {
                self.emit_log(
                    "error",
                    "execution",
                    format!(
                        "步骤 {}/{} 失败: {} — {}",
                        index + 1,
                        total_steps,
                        step.label,
                        error
                    ),
                );
                self.checkpoint_step_failed(plan_id, step, index, duration, &error)
                    .await;
                Self::send_progress(
                    &event_tx,
                    PlanProgressEvent::new(
                        plan_id,
                        session_id,
                        "step_failed",
                        total_steps,
                        completed_count,
                    )
                    .with_step_index(index)
                    .with_step_label(step.label.clone())
                    .with_error(error.to_string()),
                )
                .await;
                self.set_plan_status(plan_id, PlanStatus::Failed, Some(&Utc::now().to_rfc3339()))
                    .await;
                if writes_session_state {
                    self.set_session_status(
                        session_id,
                        ExecStatus::Failed {
                            step_index: index,
                            error: error.to_string(),
                        },
                    )
                    .await;
                }
                Err(error.to_string())
            }
        }
    }

    /// 依赖成环时统一收尾：写失败状态并抛出 `plan_failed`。
    #[allow(clippy::too_many_arguments)]
    async fn fail_dag_plan(
        &self,
        plan_id: &str,
        session_id: &str,
        total_steps: usize,
        failed_step: &str,
        failed_index: usize,
        message: &str,
        completed: &[CompletedStep],
        writes_session_state: bool,
        event_tx: &mpsc::Sender<PlanProgressEvent>,
    ) {
        self.emit_log(
            "error",
            "execution",
            format!("计划调度失败: {}", message),
        );
        self.set_plan_status(plan_id, PlanStatus::Failed, Some(&Utc::now().to_rfc3339()))
            .await;
        if writes_session_state {
            self.set_session_status(
                session_id,
                ExecStatus::Failed {
                    step_index: failed_index,
                    error: message.to_string(),
                },
            )
            .await;
        }
        Self::send_progress(
            event_tx,
            PlanProgressEvent::new(
                plan_id,
                session_id,
                "plan_failed",
                total_steps,
                completed.len(),
            )
            .with_step_index(failed_index)
            .with_step_label(failed_step.to_string())
            .with_error(message.to_string()),
        )
        .await;
    }

    /// 记录一次实际工具调用（按注册表规范名去重）。
    pub(super) async fn record_tool_use(&self, tool: &str) {
        let canonical = {
            let tools = self.tools.lock().await;
            tools
                .canonical_name(tool)
                .unwrap_or_else(|| tool.to_string())
        };
        if let Ok(mut used) = self.used_tools.lock() {
            if !used.iter().any(|item| item == &canonical) {
                used.push(canonical);
            }
        }
    }

    /// 计划成功后上报使用样本；未设置收窄白名单或接收端时静默跳过。
    async fn report_usage(&self) {
        let (Some(sink), Some(scoped)) = (self.usage_sink.as_ref(), self.allowed_tools.as_ref())
        else {
            return;
        };
        let used = self
            .used_tools
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        sink.record_usage(scoped.clone(), used);
    }

    /// 记录运行开始日志，来源描述中的目标文本按字符截断。
    fn log_run_start(&self, plan: &ExecutionPlan, total_steps: usize) {
        let source_desc = match &plan.source {
            PlanSource::Dynamic { goal, .. } => {
                format!("dynamic: {}", truncate_chars(goal, GOAL_DESC_CHARS))
            }
            PlanSource::Static { workflow_name } => format!("static: {}", workflow_name),
        };
        self.emit_log(
            "info",
            "execution",
            format!("执行计划开始: {} 步, {}", total_steps, source_desc),
        );
    }

    /// 落库计划记录；失败只记日志，历史丢失不应阻断本次执行。
    async fn persist_plan(&self, plan: &ExecutionPlan) {
        let source = match serde_json::to_string(&plan.source) {
            Ok(json) => json,
            Err(e) => {
                log::error!(
                    "序列化计划来源失败，将以空字符串落库: plan_id={}, error={}",
                    plan.id,
                    e
                );
                String::new()
            }
        };
        let plan_json = match serde_json::to_string(plan) {
            Ok(json) => json,
            Err(e) => {
                log::error!(
                    "序列化计划失败，将以空字符串落库: plan_id={}, error={}",
                    plan.id,
                    e
                );
                String::new()
            }
        };

        let record = ExecutionPlanRecord {
            id: plan.id.clone(),
            session_id: plan.session_id.clone(),
            source,
            goal: match &plan.source {
                PlanSource::Dynamic { goal, .. } => Some(goal.clone()),
                _ => None,
            },
            plan_json,
            status: PlanStatus::Running.as_str().to_string(),
            created_at: plan.created_at.clone(),
            finished_at: None,
        };

        let db = self.db.lock().await;
        if let Err(e) = db.upsert_execution_plan(&record) {
            log::error!(
                "持久化执行计划失败，计划历史将丢失: plan_id={}, error={}",
                plan.id,
                e
            );
        }
    }

    /// 把会话标记为「执行中」。
    ///
    /// `writes_mode` 为 true 时是自主模式：同时把 `sessions.mode` 改成
    /// `autonomous`；为 false 时是会话级计划（[`PlanRunMode::Planned`]）：
    /// 只写 `active_plan_id` 与 `execution_status`，会话仍是 `chat`。
    async fn mark_session_running(&self, session_id: &str, plan_id: &str, writes_mode: bool) {
        let status_json = serialize_session_status(&ExecStatus::Running {
            step_index: 0,
            started_at: Utc::now().to_rfc3339(),
        });

        let db = self.db.lock().await;
        let result = if writes_mode {
            db.update_session_execution(
                session_id,
                SESSION_MODE_AUTONOMOUS,
                &status_json,
                Some(plan_id),
            )
        } else {
            db.update_session_active_plan(session_id, &status_json, Some(plan_id))
        };
        if let Err(e) = result {
            log::error!(
                "更新会话执行状态失败，会话状态可能与实际执行不同步: session_id={}, plan_id={}, error={}",
                session_id,
                plan_id,
                e
            );
        }
    }

    /// 处理取消：写状态、上报事件，并返回携带已完成步骤的失败结果。
    #[allow(clippy::too_many_arguments)]
    async fn abort_cancelled(
        &self,
        plan_id: &str,
        session_id: &str,
        step_index: usize,
        step_label: &str,
        total_steps: usize,
        completed: &[CompletedStep],
        writes_session_state: bool,
        event_tx: &mpsc::Sender<PlanProgressEvent>,
    ) -> PlanFailure {
        self.set_plan_status(plan_id, PlanStatus::Cancelled, None)
            .await;
        if writes_session_state {
            self.set_session_status(session_id, ExecStatus::Cancelled)
                .await;
        }

        Self::send_progress(
            event_tx,
            PlanProgressEvent::new(
                plan_id,
                session_id,
                "cancelled",
                total_steps,
                completed.len(),
            )
            .with_step_index(step_index),
        )
        .await;

        cancelled_failure(completed, step_label)
    }

    /// 写入成功步骤的 checkpoint；失败只记日志，避免影响执行结果。
    async fn checkpoint_step_completed(
        &self,
        plan_id: &str,
        step: &PlanStep,
        step_index: usize,
        duration_ms: u64,
        value: &Value,
    ) {
        let record = PlanStepRecord {
            id: step.id.clone(),
            plan_id: plan_id.to_string(),
            step_index: step_index as i32,
            label: step.label.clone(),
            step_type: exec_step_type_name(&step.execution).to_string(),
            status: StepStatus::Completed.as_str().to_string(),
            result_json: Some(value.to_string()),
            error: None,
            started_at: Some(Utc::now().to_rfc3339()),
            duration_ms: Some(duration_ms as i64),
        };

        let db = self.db.lock().await;
        if let Err(e) = db.upsert_plan_step(&record) {
            log::error!(
                "写入步骤 checkpoint 失败，断点续跑将丢失该步骤: plan_id={}, step_id={}, error={}",
                plan_id,
                step.id,
                e
            );
        }
    }

    /// 写入失败步骤的 checkpoint；失败只记日志，避免掩盖真正的执行错误。
    async fn checkpoint_step_failed(
        &self,
        plan_id: &str,
        step: &PlanStep,
        step_index: usize,
        duration_ms: u64,
        error: &ExecutionError,
    ) {
        let record = PlanStepRecord {
            id: step.id.clone(),
            plan_id: plan_id.to_string(),
            step_index: step_index as i32,
            label: step.label.clone(),
            step_type: exec_step_type_name(&step.execution).to_string(),
            status: StepStatus::Failed.as_str().to_string(),
            result_json: None,
            error: Some(error.to_string()),
            started_at: Some(Utc::now().to_rfc3339()),
            duration_ms: Some(duration_ms as i64),
        };

        let db = self.db.lock().await;
        if let Err(e) = db.upsert_plan_step(&record) {
            log::error!(
                "写入失败步骤 checkpoint 失败，断点续跑将丢失该步骤: plan_id={}, step_id={}, error={}",
                plan_id,
                step.id,
                e
            );
        }
    }

    /// 发送进度事件；接收端已关闭时静默忽略。
    async fn send_progress(event_tx: &mpsc::Sender<PlanProgressEvent>, event: PlanProgressEvent) {
        let _ = event_tx.send(event).await;
    }

    /// 拒绝当前运行策略不允许的 `ToolCall` 步骤。
    ///
    /// 白名单两侧都按注册表归一别名，因此计划里写 `read_file` 也能匹配到
    /// `read`；未注册的名字一律视为越界。
    pub(super) async fn validate_tool_call(&self, tool: &str) -> Result<(), ExecutionError> {
        // shell 不做硬拒绝：越界或工具被全局禁用时都交给审批闸门问用户，
        // 只有用户拒绝才失败（见 `ToolApprovalService`）。
        let is_shell = self.tools.lock().await.canonical_name(tool).as_deref() == Some("shell");

        if !self.tools_enabled && !is_shell {
            return Err(ExecutionError::StepFailed {
                step: 0,
                message: format!(
                    "Tools are disabled for this run; refusing to execute tool '{}'",
                    tool
                ),
            });
        }

        if let Some(allowed) = &self.allowed_tools {
            let permitted = self.tools.lock().await.allowed_in_scope(tool, allowed);
            if !permitted && !is_shell {
                return Err(ExecutionError::StepFailed {
                    step: 0,
                    message: format!(
                        "Tool '{}' is not in the allowed tool list for this run",
                        tool
                    ),
                });
            }
        }

        Ok(())
    }

    /// 当工具被全局禁用时，拒绝请求工具的 `AgentTask`。
    pub(super) fn validate_agent_task(
        &self,
        allowed_tools: &Option<Vec<String>>,
    ) -> Result<(), ExecutionError> {
        if self.tools_enabled {
            return Ok(());
        }

        let requests_tools = allowed_tools
            .as_ref()
            .map(|tools| !tools.is_empty())
            .unwrap_or(false);

        if requests_tools {
            return Err(ExecutionError::StepFailed {
                step: 0,
                message: "Tools are disabled for this run; refusing to execute an agent task that requests tools"
                    .to_string(),
            });
        }

        Ok(())
    }

    /// 计算 agent 任务实际生效的工具白名单：运行级上限与步骤级列表取交集。
    ///
    /// `None` 表示该层不限制；任一侧给出列表即视为上限，步骤级列表不能借此
    /// 放宽运行级的意图/会话上限。交集为空是「没有任何工具」，只记告警，
    /// 不得静默扩权。
    pub(super) fn effective_allowed_tools(
        &self,
        step_allowed: &Option<Vec<String>>,
    ) -> Option<Vec<String>> {
        let effective = intersect_whitelists(self.allowed_tools.as_ref(), step_allowed.as_ref());
        if effective.as_ref().is_some_and(|tools| tools.is_empty()) {
            log::warn!("effective tool whitelist is empty; the step runs without tools");
        }
        effective
    }

    /// 计算 agent 任务实际生效的迭代上限：步骤级配置优先于运行级默认值。
    pub(super) fn effective_max_iterations(&self, step_max: Option<usize>) -> Option<usize> {
        step_max.or(self.max_iterations)
    }

    /// 更新计划状态；失败只记日志。
    async fn set_plan_status(&self, plan_id: &str, status: PlanStatus, finished_at: Option<&str>) {
        let db = self.db.lock().await;
        if let Err(e) = db.update_execution_plan_status(plan_id, status.as_str(), finished_at) {
            log::error!(
                "更新计划状态失败，计划状态可能与实际执行不同步: plan_id={}, status={}, error={}",
                plan_id,
                status.as_str(),
                e
            );
        }
    }

    /// 更新会话执行状态；失败只记日志。
    async fn set_session_status(&self, session_id: &str, status: ExecStatus) {
        let status_json = serialize_session_status(&status);
        let db = self.db.lock().await;
        if let Err(e) = db.update_session_execution_status(session_id, &status_json) {
            log::error!(
                "更新会话执行状态失败，会话状态可能与实际执行不同步: session_id={}, error={}",
                session_id,
                e
            );
        }
    }
}

/// 序列化会话执行状态；失败时返回空字符串并记录日志（保持原有落库行为）。
fn serialize_session_status(status: &ExecStatus) -> String {
    match serde_json::to_string(status) {
        Ok(json) => json,
        Err(e) => {
            log::error!("序列化会话执行状态失败，将以空字符串落库: error={}", e);
            String::new()
        }
    }
}

/// 依赖表：第 `i` 项是步骤 `i` 依赖的前驱下标。
///
/// 引用不存在步骤、或自环的边会被忽略并记 warn；重复边去重。
fn dependency_table(steps: &[PlanStep], edges: &[PlanEdge]) -> Vec<Vec<usize>> {
    let mut index: HashMap<&str, usize> = HashMap::with_capacity(steps.len());
    for (i, step) in steps.iter().enumerate() {
        index.insert(step.id.as_str(), i);
    }

    let mut deps = vec![Vec::new(); steps.len()];
    for edge in edges {
        let (Some(&from), Some(&to)) = (
            index.get(edge.from.as_str()),
            index.get(edge.to.as_str()),
        ) else {
            log::warn!(
                "plan edge {} -> {} references an unknown step; ignored",
                edge.from,
                edge.to
            );
            continue;
        };
        if from == to {
            log::warn!("plan edge {} -> {} is a self-loop; ignored", edge.from, edge.to);
            continue;
        }
        if !deps[to].contains(&from) {
            deps[to].push(from);
        }
    }
    deps
}

/// 当前 ready 的待执行步骤：所有依赖都已完成，按计划顺序返回。
fn ready_steps(deps: &[Vec<usize>], done: &[bool], pending: &[usize]) -> Vec<usize> {
    pending
        .iter()
        .copied()
        .filter(|&i| deps[i].iter().all(|&dep| done[dep]))
        .collect()
}

/// 读角色可以并行；写角色、未知角色与非 agent 步骤必须串行。
///
/// FR-4.5：写隔离靠「同类写角色串行」实现——`WriteSerial` 角色永远落入串行
/// 批次，因此不需要再按工作区分区。未识别的角色同样按串行处理，避免未知
/// 写行为被并行放大。
///
/// 目录定义的 agent 没有并发类别字段，改用声明的工具集判定：只有全部工具
/// 都在只读白名单里才并行；未声明工具集按串行处理。
fn is_parallel_safe(execution: &ExecStep, catalog: Option<&AgentCatalog>) -> bool {
    match execution {
        ExecStep::AgentTask {
            role: Some(role), ..
        } => {
            if let Some(agent) = catalog.and_then(|catalog| catalog.get(role)) {
                return agent.def.tools.as_ref().is_some_and(|tools| {
                    !tools.is_empty()
                        && tools.iter().all(|tool| {
                            READ_ONLY_TOOLS.contains(&tool.to_ascii_lowercase().as_str())
                        })
                });
            }
            AgentProfile::by_name(role)
                .is_some_and(|profile| profile.concurrency == ConcurrencyClass::ReadParallel)
        }
        _ => false,
    }
}

/// 只读工具名白名单（小写比较）：出现在这里才允许并行执行。
const READ_ONLY_TOOLS: &[&str] = &[
    "read", "glob", "grep", "ls", "list", "list_dir", "search", "websearch", "webfetch", "view",
];

/// 某个步骤的上游上下文：只取它直接依赖的已完成步骤。
fn upstream_for(
    index: usize,
    deps: &[Vec<usize>],
    completed: &[CompletedStep],
) -> Option<String> {
    if deps[index].is_empty() {
        return None;
    }
    let subset: Vec<CompletedStep> = completed
        .iter()
        .filter(|step| deps[index].contains(&step.index))
        .cloned()
        .collect();
    upstream_context(&subset)
}

/// 从步骤结果中提取给前端展示的摘要，按字符截断以免切断中文。
fn result_summary(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(|s| truncate_chars(s, RESULT_SUMMARY_CHARS).to_string())
}

/// 把已完成步骤的结果摘要拼成 `[Upstream results]` 段落。
///
/// 只为顺序执行提供「上一步产出」上下文；没有可展示摘要时返回 `None`，
/// 不注入空段落。
fn upstream_context(completed: &[CompletedStep]) -> Option<String> {
    let lines: Vec<String> = completed
        .iter()
        .filter_map(|step| {
            result_summary(&step.result).map(|summary| format!("- {}: {}", step.label, summary))
        })
        .collect();

    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

/// 构造「已取消」的失败结果，`message` 沿用旧版 cancelled 文案。
fn cancelled_failure(completed: &[CompletedStep], failed_step: &str) -> PlanFailure {
    PlanFailure {
        completed: completed.to_vec(),
        failed_step: failed_step.to_string(),
        message: ExecutionError::Cancelled.to_string(),
    }
}

/// 运行级上限与步骤级白名单取交集；`None` 表示该层不限制。
///
/// 保持运行级顺序（它是上限的来源），只保留步骤列表里也出现的工具。
fn intersect_whitelists(
    runtime: Option<&Vec<String>>,
    step: Option<&Vec<String>>,
) -> Option<Vec<String>> {
    match (runtime, step) {
        (Some(runtime), Some(step)) => Some(
            runtime
                .iter()
                .filter(|tool| step.contains(tool))
                .cloned()
                .collect(),
        ),
        (Some(runtime), None) => Some(runtime.clone()),
        (None, Some(step)) => Some(step.clone()),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::db::models::Session;
    use std::collections::HashMap;
    use uuid::Uuid;

    fn test_runtime() -> (ExecutionRuntime, Arc<Mutex<Database>>) {
        let providers = Arc::new(Mutex::new(ProviderRegistry::new(&[])));
        let tools = Arc::new(Mutex::new(ToolRegistry::new()));
        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        let runtime = ExecutionRuntime::new(providers, tools, db.clone());
        (runtime, db)
    }

    async fn insert_session(db: &Arc<Mutex<Database>>, id: &str) {
        let now = Utc::now().to_rfc3339();
        let db = db.lock().await;
        db.create_session(&Session {
            id: id.to_string(),
            title: "test session".to_string(),
            model_id: "test-model".to_string(),
            provider: "test".to_string(),
            system_prompt: None,
            persona_id: None,
            config: None,
            title_source: "manual".to_string(),
            archived: false,
            created_at: now.clone(),
            updated_at: now,
            mode: "chat".to_string(),
            execution_status: String::new(),
            active_plan_id: None,
            project_id: None,
            intent_domain_id: None,
            intent_domain_mode: "auto".to_string(),
            parent_session_id: None,
            agent_id: None,
            kind: "primary".to_string(),
            task_mode: "auto".to_string(),
        })
        .expect("create session");
    }

    fn build_plan(session_id: &str, steps: Vec<ExecStep>) -> ExecutionPlan {
        ExecutionPlan {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            source: PlanSource::Dynamic {
                goal: "test goal".to_string(),
                generated_by: "test".to_string(),
            },
            steps: steps
                .into_iter()
                .enumerate()
                .map(|(i, execution)| PlanStep {
                    id: format!("step-{}", i + 1),
                    label: format!("Step {}", i + 1),
                    execution,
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
                .collect(),
            status: PlanStatus::Pending,
            created_at: Utc::now().to_rfc3339(),
            finished_at: None,
            rationale: None,
            edges: Vec::new(),
        }
    }

    fn condition_step() -> ExecStep {
        ExecStep::Condition {
            expression: "true".to_string(),
            on_true: BranchTarget::Continue,
            on_false: BranchTarget::End,
        }
    }

    fn tool_step(tool: &str) -> ExecStep {
        ExecStep::ToolCall {
            tool: tool.to_string(),
            params: HashMap::new(),
            retry: None,
            timeout_seconds: None,
        }
    }

    fn flags() -> (Arc<AtomicBool>, Arc<AtomicBool>) {
        (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        )
    }

    #[tokio::test]
    async fn interactive_leaves_session_state_untouched_autonomous_writes_it() {
        let (runtime, db) = test_runtime();
        insert_session(&db, "s1").await;

        let interactive_plan = build_plan("s1", vec![condition_step()]);
        let interactive_plan_id = interactive_plan.id.clone();
        let (tx, _rx) = mpsc::channel(32);
        let (cf, pf) = flags();
        runtime
            .run(interactive_plan, tx, cf, pf, PlanRunMode::Interactive)
            .await
            .expect("interactive run should succeed");

        {
            let db = db.lock().await;
            let session = db.get_session("s1").unwrap().expect("session");
            assert_eq!(session.mode, "chat");
            assert_eq!(session.execution_status, "");
            assert_eq!(session.active_plan_id, None);
            // 交互模式下计划记录仍会被持久化。
            assert!(db
                .get_execution_plan(&interactive_plan_id)
                .unwrap()
                .is_some());
        }

        let autonomous_plan = build_plan("s1", vec![condition_step()]);
        let autonomous_plan_id = autonomous_plan.id.clone();
        let (tx, _rx) = mpsc::channel(32);
        let (cf, pf) = flags();
        runtime
            .run(autonomous_plan, tx, cf, pf, PlanRunMode::Autonomous)
            .await
            .expect("autonomous run should succeed");

        let db = db.lock().await;
        let session = db.get_session("s1").unwrap().expect("session");
        assert_eq!(session.mode, "autonomous");
        assert_eq!(
            session.active_plan_id.as_deref(),
            Some(autonomous_plan_id.as_str())
        );
        assert!(session.execution_status.contains("completed"));
    }

    #[tokio::test]
    async fn tools_disabled_rejects_tool_steps() {
        let (runtime, db) = test_runtime();
        let runtime = runtime.with_tool_policy(None, false);
        insert_session(&db, "s1").await;

        let plan = build_plan("s1", vec![tool_step("calculator")]);
        let (tx, _rx) = mpsc::channel(32);
        let (cf, pf) = flags();
        let failure = runtime
            .run(plan, tx, cf, pf, PlanRunMode::Interactive)
            .await
            .expect_err("tool step should be rejected");

        assert!(failure.completed.is_empty());
        assert!(
            failure.message.contains("disabled"),
            "unexpected message: {}",
            failure.message
        );
    }

    #[tokio::test]
    async fn tool_outside_whitelist_is_rejected() {
        let (runtime, db) = test_runtime();
        let runtime = runtime.with_tool_policy(Some(vec!["calculator".to_string()]), true);
        insert_session(&db, "s1").await;

        let plan = build_plan("s1", vec![tool_step("web_search")]);
        let (tx, _rx) = mpsc::channel(32);
        let (cf, pf) = flags();
        let failure = runtime
            .run(plan, tx, cf, pf, PlanRunMode::Interactive)
            .await
            .expect_err("out-of-whitelist tool should be rejected");

        assert!(
            failure.message.contains("not in the allowed tool list"),
            "unexpected message: {}",
            failure.message
        );
    }

    #[tokio::test]
    async fn system_prompt_override_reaches_agent_task() {
        let (runtime, _db) = test_runtime();
        let custom = runtime.with_system_prompt(Some("CUSTOM AGENT PROMPT".to_string()));
        let messages = custom.agent_task_messages("do the thing");

        let system = messages.iter().find_map(|m| match m {
            Message::System { content } => Some(content.clone()),
            _ => None,
        });
        assert_eq!(system.as_deref(), Some("CUSTOM AGENT PROMPT"));

        let (default_runtime, _db) = test_runtime();
        let messages = default_runtime.agent_task_messages("do the thing");
        let system = messages.iter().find_map(|m| match m {
            Message::System { content } => Some(content.clone()),
            _ => None,
        });
        assert!(system
            .as_deref()
            .unwrap_or_default()
            .starts_with("You are an autonomous agent"));
    }

    #[tokio::test]
    async fn planned_mode_writes_active_plan_but_keeps_chat_mode() {
        let (runtime, db) = test_runtime();
        insert_session(&db, "s1").await;

        let plan = build_plan("s1", vec![condition_step()]);
        let plan_id = plan.id.clone();
        let (tx, _rx) = mpsc::channel(32);
        let (cf, pf) = flags();
        runtime
            .run(plan, tx, cf, pf, PlanRunMode::Planned)
            .await
            .expect("planned run should succeed");

        let db = db.lock().await;
        let session = db.get_session("s1").unwrap().expect("session");
        assert_eq!(session.mode, "chat", "会话级计划不得把会话改成 autonomous");
        assert_eq!(session.active_plan_id.as_deref(), Some(plan_id.as_str()));
        assert!(session.execution_status.contains("completed"));
    }

    #[tokio::test]
    async fn step_level_appendix_is_merged_into_the_task_context() {
        let (runtime, _db) = test_runtime();
        let runtime = runtime.with_system_prompt(Some("BASE PROMPT".to_string()));

        let messages = runtime.agent_task_messages_with("do it", Some("STEP APPENDIX"), None, None);

        let system = messages.iter().find_map(|m| match m {
            Message::System { content } => Some(content.clone()),
            _ => None,
        });
        // 任务补充说明不得进入 system 提示，避免污染角色身份。
        assert_eq!(system.as_deref(), Some("BASE PROMPT"));

        let user = messages.iter().find_map(|m| match m {
            Message::User { content } => content.iter().find_map(|item| match item {
                rig::message::UserContent::Text(text) => Some(text.text.clone()),
                _ => None,
            }),
            _ => None,
        });
        let user = user.expect("user message");
        assert!(user.contains("do it"));
        assert!(user.contains("STEP APPENDIX"));
    }

    #[tokio::test]
    async fn a_blank_step_appendix_keeps_the_base_prompt() {
        let (runtime, _db) = test_runtime();
        let runtime = runtime.with_system_prompt(Some("BASE PROMPT".to_string()));

        let messages = runtime.agent_task_messages_with("do it", Some("   "), None, None);

        let system = messages.iter().find_map(|m| match m {
            Message::System { content } => Some(content.clone()),
            _ => None,
        });
        assert_eq!(system.as_deref(), Some("BASE PROMPT"));
    }

    #[tokio::test]
    async fn role_prompt_is_the_whole_system_when_no_runtime_prompt_is_set() {
        let (runtime, _db) = test_runtime();
        let runner_prompt = agent_core::prompts::builtin_catalog()
            .get(crate::workers::profile::RUNNER.prompt_id)
            .to_string();
        let messages = runtime.agent_task_messages_with(
            "do it",
            None,
            Some(&runner_prompt),
            None,
        );

        let system = messages.iter().find_map(|m| match m {
            Message::System { content } => Some(content.clone()),
            _ => None,
        });
        // 编排不给运行级提示：system 不得混入会话人格或任务协议。
        assert_eq!(system.as_deref(), Some(runner_prompt.as_str()));
    }

    #[tokio::test]
    async fn role_prompt_is_appended_after_the_runtime_prompt() {
        let (runtime, _db) = test_runtime();
        let runtime = runtime.with_system_prompt(Some("BASE PROMPT".to_string()));
        let editor_prompt = agent_core::prompts::builtin_catalog()
            .get(crate::workers::profile::EDITOR.prompt_id)
            .to_string();

        let messages = runtime.agent_task_messages_with(
            "do it",
            None,
            Some(&editor_prompt),
            None,
        );

        let system = messages.iter().find_map(|m| match m {
            Message::System { content } => Some(content.clone()),
            _ => None,
        });
        let system = system.expect("system message");
        assert!(system.starts_with("BASE PROMPT"), "运行级提示必须在前");
        assert!(system.contains("code editing agent"), "角色提示必须被拼接");
    }

    #[tokio::test]
    async fn upstream_results_are_injected_into_the_user_message() {
        let (runtime, _db) = test_runtime();

        let messages = runtime.agent_task_messages_with(
            "do it",
            None,
            None,
            Some("- 读取配置: found 3 files"),
        );

        let user = messages.iter().find_map(|m| match m {
            Message::User { content } => content.iter().find_map(|item| match item {
                rig::message::UserContent::Text(text) => Some(text.text.clone()),
                _ => None,
            }),
            _ => None,
        });
        let user = user.expect("user message");
        assert!(user.contains("do it"));
        assert!(user.contains("[Upstream results]"));
        assert!(user.contains("found 3 files"));
    }

    #[test]
    fn role_round_budget_takes_the_smaller_cap() {
        use crate::workers::profile::{EDITOR, PLANNER};

        // 角色上限更小时被角色压住。
        assert_eq!(
            super::executor::role_max_iterations(Some(&EDITOR), Some(9)),
            Some(EDITOR.max_rounds as usize)
        );
        // 调用方上限更小时保留调用方上限。
        assert_eq!(
            super::executor::role_max_iterations(Some(&EDITOR), Some(1)),
            Some(1)
        );
        // 没有调用方上限时用角色上限；没有角色时保持原值。
        assert_eq!(
            super::executor::role_max_iterations(Some(&PLANNER), None),
            Some(PLANNER.max_rounds as usize)
        );
        assert_eq!(super::executor::role_max_iterations(None, Some(4)), Some(4));
    }

    fn roled_agent_step(role: Option<&str>) -> ExecStep {
        ExecStep::AgentTask {
            instruction: "do it".to_string(),
            model_id: None,
            max_iterations: None,
            allowed_tools: None,
            temperature: None,
            task_appendix: None,
            role: role.map(str::to_string),
        }
    }

    /// FR-4.5：写隔离靠串行实现，锁定读可并行、写与其他一律串行。
    #[test]
    fn write_roles_and_non_agent_steps_are_never_parallel_safe() {
        for role in ["explorer", "reviewer", "researcher"] {
            assert!(
                super::is_parallel_safe(&roled_agent_step(Some(role)), None),
                "{role} 应可并行"
            );
        }
        for role in ["editor", "runner", "planner", "unknown_role"] {
            assert!(
                !super::is_parallel_safe(&roled_agent_step(Some(role)), None),
                "{role} 必须串行"
            );
        }
        assert!(!super::is_parallel_safe(&roled_agent_step(None), None));
        assert!(!super::is_parallel_safe(&condition_step(), None));
    }

    /// 目录定义按声明的工具集判定：全只读才并行，含写工具或未声明一律串行。
    #[test]
    fn catalog_roles_are_parallel_only_with_read_only_tools() {
        use crate::workers::agent_def::{AgentDef, AgentMode, AgentSource};

        let def = |id: &str, tools: Option<Vec<String>>| AgentDef {
            id: id.to_string(),
            description: id.to_string(),
            mode: AgentMode::Subagent,
            model: None,
            system: String::new(),
            tools,
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Project(std::path::PathBuf::from(format!("agents/{id}.md"))),
            disabled: false,
        };
        let read_only = Some(vec!["read".to_string(), "grep".to_string()]);
        let has_write = Some(vec!["read".to_string(), "write".to_string()]);
        let catalog = AgentCatalog::from_defs(vec![
            def("catalog-reader", read_only),
            def("catalog-writer", has_write),
            def("catalog-undeclared", None),
        ]);

        assert!(is_parallel_safe(
            &roled_agent_step(Some("catalog-reader")),
            Some(&catalog)
        ));
        assert!(!is_parallel_safe(
            &roled_agent_step(Some("catalog-writer")),
            Some(&catalog)
        ));
        assert!(!is_parallel_safe(
            &roled_agent_step(Some("catalog-undeclared")),
            Some(&catalog)
        ));
        // 目录未定义该角色时回落到静态 profile。
        assert!(!is_parallel_safe(
            &roled_agent_step(Some("catalog-unknown")),
            Some(&catalog)
        ));
    }

    #[test]
    fn dependency_table_maps_edges_and_ignores_unknown_steps() {
        let mut plan = build_plan(
            "s1",
            vec![condition_step(), condition_step(), condition_step()],
        );
        plan.edges = vec![
            PlanEdge::new("step-1", "step-3"),
            PlanEdge::new("step-1", "step-3"), // 重复边去重
            PlanEdge::new("ghost", "step-2"),  // 未知前驱忽略
            PlanEdge::new("step-2", "ghost"),  // 未知后继忽略
            PlanEdge::new("step-2", "step-2"), // 自环忽略
        ];

        let deps = dependency_table(&plan.steps, &plan.edges);

        assert_eq!(deps[2], vec![0]);
        assert!(deps[1].is_empty());
    }

    #[test]
    fn ready_steps_follow_dependencies() {
        let deps = vec![vec![], vec![0], vec![1]];
        let done = vec![false, false, false];
        let pending = vec![0, 1, 2];

        assert_eq!(ready_steps(&deps, &done, &pending), vec![0]);

        let done = vec![true, false, false];
        let pending = vec![1, 2];
        assert_eq!(ready_steps(&deps, &done, &pending), vec![1]);
    }

    #[test]
    fn only_read_roles_are_parallel_safe() {
        assert!(is_parallel_safe(&roled_agent_step(Some("explorer")), None));
        assert!(is_parallel_safe(&roled_agent_step(Some("reviewer")), None));
        assert!(is_parallel_safe(&roled_agent_step(Some("researcher")), None));

        assert!(!is_parallel_safe(&roled_agent_step(Some("editor")), None));
        assert!(!is_parallel_safe(&roled_agent_step(Some("runner")), None));
        assert!(!is_parallel_safe(&roled_agent_step(None), None));
        assert!(!is_parallel_safe(
            &roled_agent_step(Some("unknown-role")),
            None
        ));
        assert!(!is_parallel_safe(&condition_step(), None));
    }

    #[test]
    fn upstream_for_uses_only_direct_dependencies() {
        let deps = vec![vec![], vec![0]];
        let completed = vec![
            CompletedStep {
                index: 0,
                id: "step-1".to_string(),
                label: "读取".to_string(),
                result: Value::String("found".to_string()),
            },
            CompletedStep {
                index: 5,
                id: "step-6".to_string(),
                label: "无关".to_string(),
                result: Value::String("noise".to_string()),
            },
        ];

        let upstream = upstream_for(1, &deps, &completed).expect("应注入直接依赖");
        assert!(upstream.contains("found"));
        assert!(!upstream.contains("noise"));
        assert!(upstream_for(0, &deps, &completed).is_none());
    }

    #[tokio::test]
    async fn dag_edges_execute_steps_in_dependency_order() {
        let (runtime, db) = test_runtime();
        insert_session(&db, "s1").await;

        let mut plan = build_plan("s1", vec![condition_step(), condition_step()]);
        plan.edges = vec![PlanEdge::new("step-1", "step-2")];

        let (tx, _rx) = mpsc::channel(64);
        let (cf, pf) = flags();
        let outcome = runtime
            .run(plan, tx, cf, pf, PlanRunMode::Planned)
            .await
            .expect("DAG 计划应执行成功");

        assert_eq!(outcome.completed.len(), 2);
        assert_eq!(outcome.completed[0].index, 0);
        assert_eq!(outcome.completed[1].index, 1);
    }

    #[tokio::test]
    async fn dag_cycle_fails_without_hanging() {
        let (runtime, db) = test_runtime();
        insert_session(&db, "s1").await;

        let mut plan = build_plan("s1", vec![condition_step(), condition_step()]);
        plan.edges = vec![
            PlanEdge::new("step-1", "step-2"),
            PlanEdge::new("step-2", "step-1"),
        ];

        let (tx, _rx) = mpsc::channel(64);
        let (cf, pf) = flags();
        let failure = runtime
            .run(plan, tx, cf, pf, PlanRunMode::Planned)
            .await
            .expect_err("成环计划必须失败");

        assert!(failure.message.contains("dependency cycle"), "{}", failure.message);
        assert!(failure.completed.is_empty());
    }

    #[test]
    fn upstream_context_skips_steps_without_text_results() {
        let completed = vec![
            CompletedStep {
                index: 0,
                id: "step_1".to_string(),
                label: "读取配置".to_string(),
                result: Value::String("found 3 files".to_string()),
            },
            CompletedStep {
                index: 1,
                id: "step_2".to_string(),
                label: "无输出".to_string(),
                result: Value::Null,
            },
        ];

        let context = upstream_context(&completed).expect("应有上游摘要");
        assert!(context.contains("读取配置: found 3 files"));
        assert!(!context.contains("无输出"));
        assert!(upstream_context(&[]).is_none());
    }

    #[test]
    fn policy_defaults_apply_when_step_omits_them() {
        let (runtime, _db) = test_runtime();
        let runtime = runtime
            .with_tool_policy(Some(vec!["calculator".to_string()]), true)
            .with_max_iterations(Some(3));

        assert_eq!(
            runtime.effective_allowed_tools(&None),
            Some(vec!["calculator".to_string()])
        );
        assert_eq!(runtime.effective_max_iterations(None), Some(3));
        assert_eq!(runtime.effective_max_iterations(Some(7)), Some(7));
    }

    #[test]
    fn step_whitelist_can_only_narrow_the_runtime_ceiling() {
        let (runtime, _db) = test_runtime();
        let runtime = runtime.with_tool_policy(
            Some(vec!["read".to_string(), "write".to_string()]),
            true,
        );

        // 子集原样保留。
        assert_eq!(
            runtime.effective_allowed_tools(&Some(vec!["read".to_string()])),
            Some(vec!["read".to_string()])
        );
        // 交集为空表示没有工具，而不是放宽成步骤自己的列表。
        assert_eq!(
            runtime.effective_allowed_tools(&Some(vec!["shell".to_string()])),
            Some(Vec::new())
        );
        // 步骤省略白名单时仍受运行级上限约束。
        assert_eq!(
            runtime.effective_allowed_tools(&None),
            Some(vec!["read".to_string(), "write".to_string()])
        );
    }

    #[tokio::test]
    async fn second_step_failure_returns_partial_results() {
        let (runtime, db) = test_runtime();
        insert_session(&db, "s1").await;

        let plan = build_plan(
            "s1",
            vec![
                condition_step(),
                tool_step("does_not_exist"),
                condition_step(),
            ],
        );
        let (tx, _rx) = mpsc::channel(32);
        let (cf, pf) = flags();
        let failure = runtime
            .run(plan, tx, cf, pf, PlanRunMode::Interactive)
            .await
            .expect_err("second step should fail");

        assert_eq!(failure.completed.len(), 1);
        assert_eq!(failure.completed[0].label, "Step 1");
        assert_eq!(failure.failed_step, "Step 2");
        assert!(
            failure.message.contains("does_not_exist"),
            "unexpected message: {}",
            failure.message
        );
        assert!(failure.combined_result().is_some());
    }

    #[tokio::test]
    async fn execute_maps_failure_to_execution_error() {
        let (runtime, db) = test_runtime();
        insert_session(&db, "s1").await;

        let plan = build_plan("s1", vec![tool_step("does_not_exist")]);
        let (tx, _rx) = mpsc::channel(32);
        let (cf, pf) = flags();
        let error = runtime
            .execute(plan, tx, cf, pf)
            .await
            .expect_err("step should fail");

        assert!(matches!(error, ExecutionError::StepFailed { .. }));
    }

    #[test]
    fn status_as_str_matches_serde_values() {
        // 落库字符串必须与序列化取值一致，否则历史数据无法反序列化。
        for status in [
            PlanStatus::Pending,
            PlanStatus::Running,
            PlanStatus::Completed,
            PlanStatus::Failed,
            PlanStatus::Cancelled,
        ] {
            let serialized = serde_json::to_string(&status).expect("serialize plan status");
            assert_eq!(serialized, format!("\"{}\"", status.as_str()));
        }

        for status in [
            StepStatus::Pending,
            StepStatus::Running,
            StepStatus::Completed,
            StepStatus::Failed,
            StepStatus::Skipped,
        ] {
            let serialized = serde_json::to_string(&status).expect("serialize step status");
            assert_eq!(serialized, format!("\"{}\"", status.as_str()));
        }
    }
    // ── task 4：deep 路径的工具执行 ─────────────────────────────────────

    /// 一个会睡很久的工具，用来验证步骤级超时。
    #[derive(Debug, Clone)]
    struct SlowTool;

    #[derive(Debug, Clone, serde::Deserialize, schemars::JsonSchema)]
    struct SlowArgs {}

    impl rig::tool::Tool for SlowTool {
        const NAME: &'static str = "slow";
        type Args = SlowArgs;
        type Output = String;
        type Error = rig::tool::ToolExecutionError;

        fn description(&self) -> String {
            "Sleeps forever".to_string()
        }

        fn parameters(&self) -> serde_json::Value {
            rig::__core::tool::args_schema::<SlowArgs>()
        }

        async fn call(
            &self,
            _context: &mut rig::tool::ToolContext,
            _args: Self::Args,
        ) -> Result<Self::Output, Self::Error> {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            Ok("done".to_string())
        }
    }

    fn runtime_with_slow_tool() -> ExecutionRuntime {
        let providers = Arc::new(Mutex::new(ProviderRegistry::new(&[])));
        let mut registry = ToolRegistry::new();
        registry.register("slow", crate::tools::convert::into_dynamic(SlowTool), true);
        let tools = Arc::new(Mutex::new(registry));
        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        ExecutionRuntime::new(providers, tools, db)
    }

    #[tokio::test]
    async fn execute_tool_uses_registry_and_returns_output() {
        let (runtime, _db) = test_runtime();
        let dir = tempfile::tempdir().expect("临时目录");
        let path = dir.path().join("probe.txt");
        std::fs::write(&path, "hello from rig-tools").expect("写探针文件");

        let params = HashMap::from([(
            "path".to_string(),
            serde_json::json!(path.to_string_lossy()),
        )]);
        let (cf, _pf) = flags();

        let value = runtime
            .execute_tool("read", &params, &None, None, cf)
            .await
            .expect("read 应经注册表执行成功");

        assert!(
            value
                .as_str()
                .unwrap_or_default()
                .contains("hello from rig-tools"),
            "read 应返回文件内容: {:?}",
            value
        );
    }

    #[tokio::test]
    async fn execute_tool_fails_when_timeout_expires() {
        let runtime = runtime_with_slow_tool();
        let (cf, _pf) = flags();

        let error = runtime
            .execute_tool("slow", &HashMap::new(), &None, Some(1), cf)
            .await
            .expect_err("超时应让步骤失败");

        assert!(
            error.to_string().contains("timed out"),
            "错误应说明超时: {}",
            error
        );
    }

    #[tokio::test]
    async fn agent_task_without_whitelist_still_gets_tools() {
        let (runtime, _db) = test_runtime();

        // None 是「不限制」，运行级开关才是唯一的总闸。
        assert!(runtime.tools_enabled);
        assert_eq!(runtime.effective_allowed_tools(&None), None);
    }
}
