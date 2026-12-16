//! 会话级计划：拆解结果 → 执行计划 → 用户确认 → 顺序执行。
//!
//! 本模块负责确认卡所需的后端能力：
//! - [`decompose_message`]：拆解一条消息并落一条 `pending` 计划；用户消息在拆解前落库；
//! - [`update_plan_step`] / [`remove_plan_step`] / [`cancel_plan`]：确认卡编辑操作；
//! - 把拆解结果组装成 [`ExecutionPlan`]（工具白名单取交集，deep 意图展开为子步骤）。
//!
//! 「确认前不执行」是硬约束：本模块只落用户消息、写计划与步骤记录，从不执行步骤。

use serde::Serialize;

use crate::session::{emit_intent_resolved, session_enabled_tools, zero_decomposition};
use crate::state::AppState;
use crate::turn_intent::TurnIntentOutcome;
use agent_core::db::models::{ExecutionPlanRecord, PlanStepRecord};
use agent_core::db::repository::Database;
use agent_core::error::{AppError, Result};
use agent_engine::orchestrator::plan_types::{
    exec_step_type_name, ExecStep, ExecutionPlan, PlanSource, PlanStatus, PlanStep, StepStatus,
};
use agent_engine::orchestrator::planner::LlmPlanner;
use agent_llm::intent::scope::IntentScopeV1;
use agent_llm::intent::router::{intersect_tools, IntentRouter};
use agent_llm::intent::{
    DecisionEvidence, DecisionSource, DecomposedIntent, Decomposition, IntentPolicy, IntentResult,
    PathSelection, ScopeStatus,
};

/// 深意图展开为子步骤的边界；可在测试中注入替身。
#[async_trait::async_trait]
pub trait DeepExpander: Send + Sync {
    async fn expand(
        &self,
        instruction: &str,
        session_id: &str,
        model_id: Option<&str>,
        allowed_tools: Option<&[String]>,
        tools_enabled: bool,
    ) -> std::result::Result<ExecutionPlan, String>;
}

#[async_trait::async_trait]
impl DeepExpander for LlmPlanner {
    async fn expand(
        &self,
        instruction: &str,
        session_id: &str,
        model_id: Option<&str>,
        allowed_tools: Option<&[String]>,
        tools_enabled: bool,
    ) -> std::result::Result<ExecutionPlan, String> {
        self.generate_plan_with_policy(
            instruction,
            session_id,
            model_id,
            allowed_tools,
            tools_enabled,
            None,
        )
        .await
        .map_err(|error| error.to_string())
    }
}

/// 组装计划所需的会话级输入。
pub struct PlanAssemblyContext<'a> {
    pub session_id: &'a str,
    /// 会话当前模型；意图与步骤都没指定模型时用它，避免退回全局默认模型
    /// （否则选了本地模型也会去调 OpenAI）。
    pub model_id: Option<&'a str>,
    /// 会话工具白名单；步骤白名单与它取交集。
    pub session_tools: Option<Vec<String>>,
    pub tools_enabled: bool,
}

/// 把拆解结果组装成执行计划：一个意图 = 一个顺序步骤。
///
/// - `instruction` / `model_id` / `max_iterations` / `task_appendix` 取自意图；
/// - 工具白名单 = `session_tools ∩ intent.allowed_tools`，**不放宽**；
/// - `path = deep` 的意图先经 planner 展开，失败时退化为单个步骤。
pub async fn assemble_plan(
    decomposition: &Decomposition,
    ctx: &PlanAssemblyContext<'_>,
    expander: &dyn DeepExpander,
) -> ExecutionPlan {
    let mut steps: Vec<PlanStep> = Vec::new();

    for item in &decomposition.intents {
        let policy = IntentPolicy::from(item);
        // 意图自己的白名单 = 会话白名单 ∩ 意图白名单；`None` 表示不限制。
        let intent_tools = intersect_tools(
            ctx.session_tools.clone(),
            policy.intent.config.enabled_tools.as_ref(),
        );
        // 路由器已解析出本回合作用域时，再与它求交：作用域只收窄，不会把
        // 某个意图不该有的工具放回来。
        let allowed_tools = match decomposition.resolved.as_ref() {
            Some(resolved) => intersect_tools(Some(resolved.tools.clone()), intent_tools.as_ref()),
            None => intent_tools,
        };

        if policy.intent.path == PathSelection::Deep {
            // 意图自己没指定模型时沿用会话模型，避免展开时退回全局默认模型。
            let model_id = policy
                .intent
                .config
                .model_id
                .as_deref()
                .or(ctx.model_id);
            match expander
                .expand(
                    &policy.instruction,
                    ctx.session_id,
                    model_id,
                    allowed_tools.as_deref(),
                    ctx.tools_enabled,
                )
                .await
            {
                Ok(sub_plan) if !sub_plan.steps.is_empty() => {
                    steps.extend(deep_sub_steps(&policy, sub_plan, allowed_tools.clone()));
                }
                Ok(_) => {
                    log::warn!(
                        "deep intent '{}' expanded to an empty plan, falling back to a single step",
                        policy.intent.id
                    );
                    steps.push(single_step(&policy, allowed_tools));
                }
                Err(error) => {
                    log::warn!(
                        "deep intent '{}' failed to expand, falling back to a single step: {}",
                        policy.intent.id,
                        error
                    );
                    steps.push(single_step(&policy, allowed_tools));
                }
            }
        } else {
            steps.push(single_step(&policy, allowed_tools));
        }
    }

    // 步骤没指定模型时统一补成会话模型：执行器会优先用步骤模型，但旧计划
    // 和模型生成的计划常常不带 `model_id`，缺了它就会退回全局默认模型。
    if let Some(model_id) = ctx.model_id {
        for step in &mut steps {
            match &mut step.execution {
                ExecStep::AgentTask {
                    model_id: step_model,
                    ..
                }
                | ExecStep::LlmCall {
                    model_id: step_model,
                    ..
                } => {
                    step_model.get_or_insert_with(|| model_id.to_string());
                }
                _ => {}
            }
        }
    }

    let goal = steps
        .first()
        .map(|step| step.label.clone())
        .unwrap_or_default();

    let rationale = if decomposition.intents.is_empty() {
        "zero-intent turn: nothing to execute".to_string()
    } else {
        let names: Vec<&str> = decomposition
            .intents
            .iter()
            .map(|item| item.intent.name.as_str())
            .collect();
        format!(
            "decomposed into {} intent(s): {}",
            names.len(),
            names.join(", ")
        )
    };

    ExecutionPlan {
        id: uuid::Uuid::new_v4().to_string(),
        session_id: ctx.session_id.to_string(),
        source: PlanSource::Dynamic {
            goal,
            generated_by: "intent_decomposition".to_string(),
        },
        steps,
        status: PlanStatus::Pending,
        created_at: chrono::Utc::now().to_rfc3339(),
        finished_at: None,
        rationale: Some(rationale),
        // 意图装配保持数组顺序执行。
        edges: Vec::new(),
    }
}

/// 展开出的子步骤：保留 planner 给的执行体，但把意图的配方叠加回去。
///
/// 工具白名单只会更窄：子步骤声明的工具必须落在意图白名单内，否则该步骤被
/// 丢弃（绝不放宽）。模型优先级为 intent > planner > registry default。
fn deep_sub_steps(
    policy: &IntentPolicy,
    sub_plan: ExecutionPlan,
    intent_tools: Option<Vec<String>>,
) -> Vec<PlanStep> {
    let mut out = Vec::new();

    for (index, step) in sub_plan.steps.into_iter().enumerate() {
        let agent_engine::orchestrator::plan_types::PlanStep {
            label, execution, ..
        } = step;

        // 意图白名单是硬约束：越界的工具调用步骤直接丢弃。
        if let ExecStep::ToolCall { tool, .. } = &execution {
            if let Some(intent) = intent_tools.as_ref() {
                if !intent.iter().any(|allowed| allowed == tool) {
                    log::warn!(
                        "dropping deep sub-step '{}' because tool '{}' is outside the intent whitelist",
                        label,
                        tool
                    );
                    continue;
                }
            }
        }

        // Pipeline 内部不受步骤白名单约束，无法安全收窄，直接丢弃。
        if matches!(execution, ExecStep::Pipeline { .. }) {
            log::warn!(
                "dropping deep sub-step '{}': pipeline steps cannot be constrained",
                label
            );
            continue;
        }

        let execution = match execution {
            ExecStep::AgentTask {
                instruction,
                model_id,
                max_iterations,
                allowed_tools,
                temperature,
                task_appendix,
                role,
            } => {
                let narrowed = match (intent_tools.as_ref(), allowed_tools.as_ref()) {
                    (Some(intent), Some(step_tools)) => {
                        intersect_tools(Some(intent.clone()), Some(step_tools))
                    }
                    (Some(intent), None) => Some(intent.clone()),
                    (None, _) => allowed_tools,
                };
                let model_id = policy.intent.config.model_id.clone().or(model_id);
                // 意图附录只是任务上下文，落到节点的 `task_appendix`，不进 system 提示。
                let task_appendix = policy
                    .intent
                    .config
                    .system_prompt_appendix
                    .clone()
                    .or(task_appendix);
                ExecStep::AgentTask {
                    instruction,
                    model_id,
                    max_iterations,
                    allowed_tools: narrowed,
                    temperature,
                    task_appendix,
                    role,
                }
            }
            other => other,
        };

        out.push(PlanStep {
            id: format!("{}-{}", policy.intent.id, index + 1),
            label,
            execution,
            status: StepStatus::Pending,
            result: None,
            error: None,
            started_at: None,
            duration_ms: None,
            intent_id: Some(policy.intent.id.clone()),
            confidence: Some(policy.confidence),
            uncertain: policy.uncertain,
            scope: intent_tools.as_deref().map(IntentScopeV1::allow_exact),
            prompt_appendix: policy.intent.config.system_prompt_appendix.clone(),
            workflow: policy.intent.config.workflow.clone(),
        });
    }

    out
}

/// 单个意图 → 单个 `AgentTask` 步骤。
fn single_step(policy: &IntentPolicy, allowed_tools: Option<Vec<String>>) -> PlanStep {
    let scope = allowed_tools.as_deref().map(IntentScopeV1::allow_exact);
    PlanStep {
        id: uuid::Uuid::new_v4().to_string(),
        label: policy.intent.name.clone(),
        execution: ExecStep::AgentTask {
            instruction: policy.instruction.clone(),
            model_id: policy.intent.config.model_id.clone(),
            max_iterations: policy.intent.config.max_iterations,
            allowed_tools,
            temperature: None,
            task_appendix: policy.intent.config.system_prompt_appendix.clone(),
            role: policy.intent.config.preferred_roles.first().cloned(),
        },
        status: StepStatus::Pending,
        result: None,
        error: None,
        started_at: None,
        duration_ms: None,
        intent_id: Some(policy.intent.id.clone()),
        confidence: Some(policy.confidence),
        uncertain: policy.uncertain,
        scope,
        prompt_appendix: policy.intent.config.system_prompt_appendix.clone(),
        workflow: policy.intent.config.workflow.clone(),
    }
}

// ── 持久化辅助 ──

/// 从已持久化的计划重建拆解结果（不调用模型）。
///
/// 每个带 `intent_id` 的步骤折算成一个意图项；同一意图只保留第一次出现
/// （deep 意图展开出的子步骤会重复同一 id）。
///
/// 返回值刻意用 `Option` 区分两种「空」：
/// - `None`：计划不可用（不存在 / 不属于该会话 / JSON 不可解析 / 有步骤但
///   映射不出任何意图），调用方应当重新拆解；
/// - `Some(d)`：计划可用，`d` 可能为空——0 步计划是合法的零意图会话，
///   调用方应当直接复用，不得再发起拆解。
pub(crate) fn decomposition_from_plan(
    db: &Database,
    session_id: &str,
    plan_id: &str,
) -> Option<Decomposition> {
    let record = match db.get_execution_plan(plan_id) {
        Ok(Some(record)) if record.session_id == session_id => record,
        Ok(_) => return None,
        Err(error) => {
            log::warn!("failed to read cached plan '{}': {error}", plan_id);
            return None;
        }
    };
    let plan: ExecutionPlan = match serde_json::from_str(&record.plan_json) {
        Ok(plan) => plan,
        Err(error) => {
            log::warn!("cached plan '{}' is not parseable: {error}", plan_id);
            return None;
        }
    };

    // 0 步计划是合法的零意图会话；有步骤却映射不出意图说明数据异常。
    if plan.steps.is_empty() {
        return Some(zero_decomposition());
    }

    let mut intents: Vec<DecomposedIntent> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for step in &plan.steps {
        let Some(intent_id) = step.intent_id.as_deref() else {
            continue;
        };
        if seen.iter().any(|id| id == intent_id) {
            continue;
        }
        let ExecStep::AgentTask { instruction, .. } = &step.execution else {
            continue;
        };
        seen.push(intent_id.to_string());
        intents.push(DecomposedIntent::new(
            projected_intent(db, intent_id, step),
            instruction.clone(),
            step.confidence.unwrap_or(0.0),
            step.uncertain,
        ));
    }

    if intents.is_empty() {
        log::warn!(
            "cached plan '{}' has steps but none map to an intent",
            plan_id
        );
        return None;
    }

    Some(Decomposition::from_intents(
        intents,
        DecisionSource::Llm,
        Vec::new(),
        DecisionEvidence::default(),
    ))
}

/// 优先用意图库里的现行记录投影；意图已被删除时退回计划步骤上的快照字段。
fn projected_intent(db: &Database, intent_id: &str, step: &PlanStep) -> IntentResult {
    if let Ok(Some(record)) = db.get_intent(intent_id) {
        return IntentRouter::project(&record, "", step.confidence.unwrap_or(0.0));
    }

    let (allowed_tools, model_id, max_iterations, appendix) = match &step.execution {
        ExecStep::AgentTask {
            allowed_tools,
            model_id,
            max_iterations,
            task_appendix,
            ..
        } => (
            allowed_tools.clone(),
            model_id.clone(),
            *max_iterations,
            task_appendix.clone(),
        ),
        _ => (None, None, None, None),
    };

    IntentResult {
        id: intent_id.to_string(),
        name: step.label.clone(),
        description: String::new(),
        domain_id: String::new(),
        domain_name: String::new(),
        config: agent_llm::intent::IntentConfig {
            system_prompt_appendix: appendix,
            enabled_tools: allowed_tools,
            model_id,
            max_iterations,
            auto_escalate: false,
            workflow: step.workflow.clone(),
            preferred_roles: Vec::new(),
            allowed_subagents: Vec::new(),
            budget_cap: None,
        },
        path: PathSelection::Fast,
        confidence: step.confidence.unwrap_or(0.0),
    }
}

/// 把计划序列化成数据库记录。
pub(crate) fn plan_record(plan: &ExecutionPlan, status: &str) -> ExecutionPlanRecord {
    ExecutionPlanRecord {
        id: plan.id.clone(),
        session_id: plan.session_id.clone(),
        source: serde_json::to_string(&plan.source).unwrap_or_default(),
        goal: match &plan.source {
            PlanSource::Dynamic { goal, .. } => Some(goal.clone()),
            PlanSource::Static { .. } => None,
        },
        plan_json: serde_json::to_string(plan).unwrap_or_default(),
        status: status.to_string(),
        created_at: plan.created_at.clone(),
        finished_at: plan.finished_at.clone(),
    }
}

/// 把计划步骤展开成数据库记录，`step_index` 按当前顺序连续编号。
pub(crate) fn plan_step_records(plan: &ExecutionPlan) -> Vec<PlanStepRecord> {
    plan.steps
        .iter()
        .enumerate()
        .map(|(index, step)| PlanStepRecord {
            id: step.id.clone(),
            plan_id: plan.id.clone(),
            step_index: index as i32,
            label: step.label.clone(),
            step_type: exec_step_type_name(&step.execution).to_string(),
            status: step.status.as_str().to_string(),
            result_json: step.result.as_ref().map(|value| value.to_string()),
            error: step.error.clone(),
            started_at: step.started_at.clone(),
            duration_ms: step.duration_ms.map(|value| value as i64),
        })
        .collect()
}

/// 落一条 `pending` 计划 + 对应步骤。**不执行任何步骤**。
pub fn persist_pending_plan(db: &Database, plan: &ExecutionPlan) -> Result<()> {
    let record = plan_record(plan, PlanStatus::Pending.as_str());
    db.upsert_execution_plan(&record)?;
    db.replace_plan_steps(&plan.id, &plan_step_records(plan))?;
    Ok(())
}

/// 把一次拆解结果落成会话缓存计划，并把会话指向它。
///
/// - **合法零意图**（模型明确返回空数组）→ 落一条 0 步计划。它是缓存标记，
///   让后续消息直接复用、不再重复发起拆解调用（每条消息原本会烧 2 次 LLM）。
/// - **不可用**（超时 / 调用失败）→ `Ok(None)`：不落计划、不动
///   `active_plan_id`，后续消息可以重试；一次的瞬时失败不能被固化成
///   「这个会话永远零意图」。
///
/// 计划组装可能在 deep 意图上调用模型，因此先组装、后加锁落库。
pub(crate) async fn cache_decomposition_plan(
    db: &std::sync::Arc<tokio::sync::Mutex<Database>>,
    session_id: &str,
    model_id: Option<&str>,
    decomposition: &Decomposition,
    session_tools: Option<Vec<String>>,
    expander: &dyn DeepExpander,
) -> Result<Option<ExecutionPlan>> {
    if decomposition.source == DecisionSource::Unavailable {
        return Ok(None);
    }

    let plan = persist_preview_plan(db, session_id, model_id, decomposition, session_tools, expander)
        .await?;

    {
        let db = db.lock().await;
        db.set_session_active_plan(session_id, Some(&plan.id))?;
    }

    Ok(Some(plan))
}

/// 组装一份待确认计划并落成 `pending`，**不改 `sessions.active_plan_id`**。
///
/// 发送路径用它产出预览：真正的执行绑定要等用户确认（`execute_plan`）。
pub(crate) async fn persist_preview_plan(
    db: &std::sync::Arc<tokio::sync::Mutex<Database>>,
    session_id: &str,
    model_id: Option<&str>,
    decomposition: &Decomposition,
    session_tools: Option<Vec<String>>,
    expander: &dyn DeepExpander,
) -> Result<ExecutionPlan> {
    let plan = assemble_plan(
        decomposition,
        &PlanAssemblyContext {
            session_id,
            model_id,
            session_tools,
            tools_enabled: true,
        },
        expander,
    )
    .await;

    {
        let db = db.lock().await;
        persist_pending_plan(&db, &plan)?;
    }

    Ok(plan)
}

/// 把本轮任务意图投影成前端可直接分发的回合产物。
pub(crate) fn task_outcome(
    decomposition: &Decomposition,
    plan_id: &str,
    session_tools: Option<&[String]>,
) -> TurnIntentOutcome {
    TurnIntentOutcome::Task {
        plan_id: plan_id.to_string(),
        intents: decomposition
            .intents
            .iter()
            .map(|item| intent_payload(session_tools, item))
            .collect(),
        scope: scope_payload(decomposition),
    }
}

/// 读回一个仍处于 `pending`（未确认）的计划；其它状态一律拒绝执行。
pub(crate) fn load_pending_plan(db: &Database, plan_id: &str) -> Result<ExecutionPlan> {
    let record = db
        .get_execution_plan(plan_id)?
        .ok_or_else(|| AppError::NotFound(format!("计划不存在: {plan_id}")))?;
    if record.status != PlanStatus::Pending.as_str() {
        return Err(AppError::InvalidInput(format!(
            "计划当前状态为「{}」，只有待确认的计划可编辑或执行",
            record.status
        )));
    }
    let plan: ExecutionPlan = serde_json::from_str(&record.plan_json)?;
    Ok(plan)
}

/// 校验一个计划可以被该会话执行。
pub(crate) fn load_confirmable_plan(
    db: &Database,
    session_id: &str,
    plan_id: &str,
) -> Result<ExecutionPlan> {
    let plan = load_pending_plan(db, plan_id)?;
    if plan.session_id != session_id {
        return Err(AppError::InvalidInput("该计划不属于当前会话".to_string()));
    }
    if plan.steps.is_empty() {
        return Err(AppError::InvalidInput("计划没有可执行步骤".to_string()));
    }
    Ok(plan)
}

/// 改写一个待确认步骤的指令。
pub(crate) fn apply_step_instruction(
    plan: &mut ExecutionPlan,
    step_id: &str,
    instruction: &str,
) -> Result<()> {
    let instruction = instruction.trim();
    if instruction.is_empty() {
        return Err(AppError::InvalidInput("步骤指令不能为空".to_string()));
    }
    let step = plan
        .steps
        .iter_mut()
        .find(|step| step.id == step_id)
        .ok_or_else(|| AppError::NotFound(format!("步骤不存在: {step_id}")))?;
    match &mut step.execution {
        ExecStep::AgentTask {
            instruction: current,
            ..
        } => {
            *current = instruction.to_string();
            Ok(())
        }
        _ => Err(AppError::InvalidInput(
            "只有 agent 任务步骤可以改写指令".to_string(),
        )),
    }
}

/// 从待确认计划里移除一个步骤；`step_index` 由 [`plan_step_records`] 重排。
pub(crate) fn remove_step(plan: &mut ExecutionPlan, step_id: &str) -> Result<()> {
    let before = plan.steps.len();
    plan.steps.retain(|step| step.id != step_id);
    if plan.steps.len() == before {
        return Err(AppError::NotFound(format!("步骤不存在: {step_id}")));
    }
    if plan.steps.is_empty() {
        return Err(AppError::InvalidInput(
            "不能移除计划的最后一个步骤".to_string(),
        ));
    }
    Ok(())
}

/// 写回编辑后的计划（确认卡操作）。
pub(crate) fn persist_edited_plan(db: &Database, plan: &ExecutionPlan) -> Result<()> {
    let plan_json = serde_json::to_string(plan)?;
    db.update_execution_plan_json(&plan.id, &plan_json)?;
    db.replace_plan_steps(&plan.id, &plan_step_records(plan))?;
    Ok(())
}

/// 丢弃一个待确认计划：标记 `cancelled` 并解除会话指向；历史记录保留。
pub(crate) fn cancel_pending_plan(db: &Database, plan_id: &str) -> Result<()> {
    let record = db
        .get_execution_plan(plan_id)?
        .ok_or_else(|| AppError::NotFound(format!("计划不存在: {plan_id}")))?;
    if record.status == PlanStatus::Cancelled.as_str() {
        return Ok(());
    }
    if record.status != PlanStatus::Pending.as_str() {
        return Err(AppError::InvalidInput(format!(
            "计划当前状态为「{}」，不能取消",
            record.status
        )));
    }

    let finished_at = chrono::Utc::now().to_rfc3339();
    db.update_execution_plan_status(plan_id, PlanStatus::Cancelled.as_str(), Some(&finished_at))?;

    if let Some(session) = db.get_session(&record.session_id)? {
        if session.active_plan_id.as_deref() == Some(plan_id) {
            db.clear_session_active_plan(&record.session_id)?;
        }
    }
    Ok(())
}

// ── IPC ──

/// 拆解结果里的单个意图，供确认卡展示与执行配方回显。
#[derive(Debug, Clone, Serialize)]
pub struct DecomposedIntentPayload {
    pub intent_id: String,
    pub intent_name: String,
    pub instruction: String,
    pub confidence: f32,
    pub uncertain: bool,
    pub allowed_tools: Vec<String>,
    pub model_id: Option<String>,
    pub max_iterations: Option<usize>,
    pub path: String,
    pub probe_evidence: Option<String>,
}

/// 本回合资源作用域的可展示快照（只读，供确认卡说明「这次会用哪些资源」）。
#[derive(Debug, Clone, Serialize)]
pub struct ScopePayload {
    /// 稳定英文标签：`not_requested` / `skipped_*` / `applied`。
    pub status: String,
    /// 第二级收窄是否命中缓存（仅 `applied` 时有意义）。
    pub cached: bool,
    /// 最终允许的工具 id（已按 `(source, id)` 排序）。
    pub tools: Vec<String>,
    /// 最终注入的提示词片段 id。
    pub prompts: Vec<String>,
    /// 记忆条数上限；`None` 表示沿用默认。
    pub memory_limit: Option<usize>,
    /// 是否因预算被截断。
    pub truncated: bool,
}

/// `decompose_message` 的返回值。
#[derive(Debug, Clone, Serialize)]
pub struct DecomposeMessageResult {
    /// 零意图时为空：调用方应走普通聊天，不发送计划。
    ///
    /// 注意：合法零意图也会落一条 0 步缓存计划，此时 `plan_id` 仍是 `Some`，
    /// 但 `intents` 为空——前端不应因此弹出确认卡，只同步会话缓存指向。
    pub plan_id: Option<String>,
    pub intents: Vec<DecomposedIntentPayload>,
    pub confidence: f32,
    pub uncertain: bool,
    /// 分解器不可用（超时 / 调用失败）：本条消息按普通聊天处理，且未落缓存，
    /// 前端可以提示用户，并在下一条消息重试。
    #[serde(default)]
    pub unavailable: bool,
    /// 本回合资源作用域；`resolved` 为 `None` 时工具/提示词为空，`status` 说明原因。
    pub scope: ScopePayload,
    /// 本条已落库的用户消息；前端用它替换本地乐观显示的消息。
    pub user_message: agent_core::db::models::Message,
}

fn intent_payload(
    session_tools: Option<&[String]>,
    item: &DecomposedIntent,
) -> DecomposedIntentPayload {
    let allowed_tools = intersect_tools(
        session_tools.map(|tools| tools.to_vec()),
        item.intent.config.enabled_tools.as_ref(),
    )
    .unwrap_or_default();

    DecomposedIntentPayload {
        intent_id: item.intent.id.clone(),
        intent_name: item.intent.name.clone(),
        instruction: item.instruction.clone(),
        confidence: item.confidence,
        uncertain: item.uncertain,
        allowed_tools,
        model_id: item.intent.config.model_id.clone(),
        max_iterations: item.intent.config.max_iterations,
        path: match item.intent.path {
            PathSelection::Deep => "deep".to_string(),
            PathSelection::Fast => "fast".to_string(),
            PathSelection::Orchestrate => "orchestrate".to_string(),
        },
        probe_evidence: item.probe_evidence.clone(),
    }
}

/// 把拆解结果的作用域投影成只读快照；未解析时只给出状态标签。
pub(crate) fn scope_payload(decomposition: &Decomposition) -> ScopePayload {
    let cached = match decomposition.scope_status {
        ScopeStatus::Applied { cached, .. } => cached,
        _ => false,
    };
    let resolved = decomposition.resolved.as_ref();
    ScopePayload {
        status: decomposition.scope_status.label().to_string(),
        cached,
        tools: resolved.map(|r| r.tools.clone()).unwrap_or_default(),
        prompts: resolved.map(|r| r.prompts.clone()).unwrap_or_default(),
        memory_limit: resolved.and_then(|r| r.memory_limit),
        truncated: resolved.map(|r| r.truncated).unwrap_or(false),
    }
}

/// 确保本回合的用户消息已经落库；同一回合或已存在消息时复用。
///
/// 幂等键优先用回合缓冲里记录的 id（同一 turn 重复调用），其次是调用方显式
/// 传入的已有消息 id（重新规划）。都找不到时才新插一条。
async fn ensure_user_message(
    state: &AppState,
    session_id: &str,
    content: &str,
    turn_id: &str,
    existing_user_message_id: Option<&str>,
) -> Result<agent_core::db::models::Message> {
    let reuse_id = state
        .turn_logs
        .user_message_for_turn(turn_id)
        .or_else(|| existing_user_message_id.map(str::to_string));

    let db = state.db.lock().await;
    if let Some(id) = reuse_id {
        if let Some(message) = db
            .get_messages(session_id)?
            .into_iter()
            .find(|message| message.id == id && message.role == "user")
        {
            drop(db);
            state.turn_logs.set_user_message(turn_id, &message.id);
            return Ok(message);
        }
    }

    let row = crate::session::user_row(session_id, content);
    db.insert_message(&row)?;
    drop(db);
    state.turn_logs.set_user_message(turn_id, &row.id);
    Ok(row)
}

/// 拆解一条消息并落一条待确认计划。
///
/// 发送即落库：用户消息在拆解前写入（重复调用复用同一条），所以确认卡
/// 期间页面上和库里都能看到这条消息。合法零意图也会落一条 0 步计划并挂到
/// 会话上作为拆解缓存；只有分解器不可用（超时 / 调用失败）时结果标记
/// `unavailable`，但消息仍然保留。
pub async fn decompose_message(
    state: &AppState,
    session_id: String,
    content: String,
    turn_id: Option<String>,
    existing_user_message_id: Option<String>,
) -> Result<DecomposeMessageResult> {
    let (session, mut messages) = {
        let db = state.db.lock().await;
        let session = db
            .get_session(&session_id)?
            .ok_or_else(|| AppError::NotFound(format!("会话不存在: {session_id}")))?;
        let messages = db.get_messages(&session_id)?;
        (session, messages)
    };

    // 领域必须在首条消息前选定，与发送入口保持同一约束（否则先落库再失败）。
    // 这一步放在建回合之前，避免一次失败留下永不结束的回合。
    if session.intent_domain_id.is_none() && messages.is_empty() {
        return Err(AppError::InvalidInput(
            "intent domain must be selected before the first message".to_string(),
        ));
    }

    // 前端提交时生成 turn_id 并贯穿确认流程；缺省时后端自建。
    let turn_id = state
        .turn_logs
        .begin(&session_id, turn_id.as_deref(), &content, true);

    // 拆解中途失败也必须收尾，否则残留回合会让这个会话永久 busy。
    let outcome: Result<DecomposeMessageResult> = async {

    // 发送即落库：拆解只决定回合产物，不改变消息是否已经发出。
    let user_message = ensure_user_message(
        state,
        &session_id,
        &content,
        &turn_id,
        existing_user_message_id.as_deref(),
    )
    .await?;
    // 拆解用的是「本条之前」的历史；本轮消息已单独落库，不能重复当上下文。
    messages.retain(|message| message.id != user_message.id);

    // 拆解只决定回合产物；本轮用户消息已经在上面落库，不再参与历史上下文。
    let decomposition = crate::session::resolve_decomposition(
        state.intent_router.as_ref(),
        &state.db,
        &session_id,
        &session,
        &messages,
        None,
        &content,
        None,
    )
    .await?
    .decomposition;
    emit_intent_resolved(state, &session_id, &decomposition);

    // understand：把拆解结论写成一条人话摘要（零意图与降级分开表述）。
    let intent_count = decomposition.intents.len();
    if decomposition.source == DecisionSource::Unavailable {
        crate::session::log_turn(
            state,
            Some(&turn_id),
            "understand",
            "warn",
            "理解与拆解",
            "意图拆解不可用，按普通对话处理",
            Some(serde_json::json!({
                "llm_calls": decomposition.evidence.llm_calls,
                "elapsed_ms": decomposition.evidence.elapsed_ms,
            })),
        );
    } else if intent_count == 0 {
        crate::session::log_turn(
            state,
            Some(&turn_id),
            "understand",
            "info",
            "理解与拆解",
            "未识别到明确意图，按普通对话处理",
            Some(serde_json::json!({
                "candidates": decomposition
                    .candidates
                    .iter()
                    .map(|candidate| serde_json::json!({
                        "intent_id": candidate.intent_id,
                        "score": candidate.score,
                    }))
                    .collect::<Vec<_>>(),
            })),
        );
    } else {
        crate::session::log_turn(
            state,
            Some(&turn_id),
            "understand",
            "info",
            "理解与拆解",
            format!(
                "识别到 {} 个意图 · {}ms",
                intent_count, decomposition.evidence.elapsed_ms
            ),
            Some(serde_json::json!({
                "intents": decomposition.intents.iter().map(|item| serde_json::json!({
                    "id": item.intent.id,
                    "name": item.intent.name,
                    "confidence": item.confidence,
                })).collect::<Vec<_>>(),
                "confidence": decomposition.confidence,
                "uncertain": decomposition.uncertain,
                "scope": decomposition.scope_status.label(),
            })),
        );
    }

    let session_tools = session_enabled_tools(&session);
    let intents: Vec<DecomposedIntentPayload> = decomposition
        .intents
        .iter()
        .map(|item| intent_payload(session_tools.as_deref(), item))
        .collect();

    let planner = LlmPlanner::new(state.providers.clone(), state.tools.clone())
        .with_prompts(state.prompts.clone());
    let cached = cache_decomposition_plan(
        &state.db,
        &session_id,
        Some(session.model_id.as_str()),
        &decomposition,
        session_tools,
        &planner,
    )
    .await?;

    // plan：有步骤时记录并绑定到回合；`cancel_plan` 据此结束本回合。
    if let Some(plan) = &cached {
        state.turn_logs.bind_plan(&turn_id, &plan.id);
        crate::session::log_turn(
            state,
            Some(&turn_id),
            "plan",
            "info",
            "生成执行计划",
            format!("{} 步，等待确认", plan.steps.len()),
            Some(serde_json::json!({
                "plan_id": plan.id,
                "steps": plan.steps.iter().map(|step| serde_json::json!({
                    "label": step.label,
                    "intent": step.intent_id,
                })).collect::<Vec<_>>(),
            })),
        );
    }

        Ok(DecomposeMessageResult {
            plan_id: cached.as_ref().map(|plan| plan.id.clone()),
            intents,
            confidence: decomposition.confidence,
            uncertain: decomposition.uncertain,
            unavailable: decomposition.source == DecisionSource::Unavailable,
            scope: scope_payload(&decomposition),
            user_message,
        })
    }
    .await;

    if outcome.is_err() {
        state
            .turn_logs
            .finish(&state.db, &turn_id, "failed", "planned")
            .await;
    }
    outcome
}

/// 改写某个待确认步骤的指令。
pub async fn update_plan_step(
    state: &AppState,
    plan_id: String,
    step_id: String,
    instruction: String,
) -> Result<ExecutionPlan> {
    let db = state.db.lock().await;
    let mut plan = load_pending_plan(&db, &plan_id)?;
    apply_step_instruction(&mut plan, &step_id, &instruction)?;
    persist_edited_plan(&db, &plan)?;
    Ok(plan)
}

/// 移除某个待确认步骤，并重排其余步骤的 `step_index`。
pub async fn remove_plan_step(
    state: &AppState,
    plan_id: String,
    step_id: String,
) -> Result<ExecutionPlan> {
    let db = state.db.lock().await;
    let mut plan = load_pending_plan(&db, &plan_id)?;
    remove_step(&mut plan, &step_id)?;
    persist_edited_plan(&db, &plan)?;
    Ok(plan)
}

/// 丢弃一个待确认计划（取消 = 该条消息不发送）。
pub async fn cancel_plan(state: &AppState, plan_id: String) -> Result<()> {
    // 先按 plan_id 找到关联回合（不存在则只在库上取消，日志静默跳过）。
    let turn_id = state.turn_logs.turn_for_plan(&plan_id);
    {
        let db = state.db.lock().await;
        cancel_pending_plan(&db, &plan_id)?;
    }

    if let Some(turn_id) = turn_id {
        crate::session::log_turn(
            state,
            Some(&turn_id),
            "notice",
            "warn",
            "确认计划时取消",
            "用户取消了计划，本条消息未发送",
            None,
        );
        state
            .turn_logs
            .finish(&state.db, &turn_id, "cancelled", "planned")
            .await;
    }
    Ok(())
}

/// 执行一份用户已确认的计划（`status == pending`）。
///
/// 与 [`crate::session::send_message_stream`] 的区别：这里**没有新的用户输入**
/// ——消息在拆解那一轮就已经落库，确认不是一次发送。因此本入口只校验计划
/// 归属、绑定 `active_plan_id`，然后按计划步骤跑完这一回合，绝不写第二条
/// 用户消息；执行结果由 `execute_planned_turn` 落成 assistant 消息。
pub async fn execute_plan(state: &AppState, session_id: &str, plan_id: &str) -> Result<String> {
    // 疑似异常退出残留的回合先清理，避免会话永久 busy。
    if state.turn_logs.turn_for_session(session_id).is_some() {
        crate::session::settle_stale_turn(state, session_id).await;
    }
    // 拆解回合仍在会话上等待确认；确认执行的正是这一轮，不能当成并发冲突。
    // 仅当活跃回合不是本计划的拆解回合时才拒绝。
    let existing_turn = state.turn_logs.turn_for_session(session_id);
    if let Some(active) = existing_turn.as_deref() {
        if state.turn_logs.turn_for_plan(plan_id).as_deref() != Some(active) {
            return Err(AppError::Busy(
                "这个会话有另一个任务正在运行，请等它结束后再确认计划。".to_string(),
            ));
        }
    }

    let result =
        execute_plan_inner(state, session_id, plan_id, existing_turn.as_deref()).await;
    // 准备阶段失败时也必须收尾，否则这个回合会一直占着会话。
    if result.is_err() {
        if let Some(turn_id) = state.turn_logs.turn_for_session(session_id) {
            state
                .turn_logs
                .finish(&state.db, &turn_id, "failed", "planned")
                .await;
        }
    }
    result
}

/// [`execute_plan`] 的回合体；内容与原来一致，便于外层统一在错误时收尾。
async fn execute_plan_inner(
    state: &AppState,
    session_id: &str,
    plan_id: &str,
    existing_turn: Option<&str>,
) -> Result<String> {
    {
        let db = state.db.lock().await;
        load_confirmable_plan(&db, session_id, plan_id)?;
        db.set_session_active_plan(session_id, Some(plan_id))?;
    }

    let turn =
        crate::session::prepare_planned_turn(state, session_id, plan_id, existing_turn).await?;
    let turn_id = turn.turn_id.clone();
    let ui = crate::ui::Ui::from_state(state);
    let result = crate::session::execute_planned_turn(state, &ui, &turn, plan_id).await;

    match &result {
        Ok(content) => {
            let row = crate::session::assistant_row(session_id, content.clone());
            let db = state.db.lock().await;
            db.insert_message(&row)?;
            db.update_execution_plan_status(
                plan_id,
                PlanStatus::Completed.as_str(),
                Some(&chrono::Utc::now().to_rfc3339()),
            )?;
            drop(db);
            state
                .turn_logs
                .finish(&state.db, &turn_id, "completed", "planned")
                .await;
        }
        Err(error) => {
            {
                let db = state.db.lock().await;
                let _ = db.update_execution_plan_status(
                    plan_id,
                    PlanStatus::Failed.as_str(),
                    Some(&chrono::Utc::now().to_rfc3339()),
                );
            }
            crate::session::log_turn(
                state,
                Some(&turn_id),
                "notice",
                "error",
                "回合失败",
                error.to_string(),
                Some(serde_json::json!({ "error": error.to_string() })),
            );
            state
                .turn_logs
                .finish(&state.db, &turn_id, "failed", "planned")
                .await;
        }
    }

    result
}

/// 用户「跳过」失败步骤：标记为 `Skipped`，再从后续第一个待执行步骤继续。
pub async fn skip_plan_step(
    state: &AppState,
    session_id: &str,
    plan_id: &str,
    step_id: &str,
) -> Result<()> {
    resume_plan_after(state, session_id, plan_id, step_id, StepStatus::Skipped).await
}

/// 用户「重试」失败步骤：把该步退回 `Pending`，连同其后步骤重新执行。
pub async fn retry_plan_step(
    state: &AppState,
    session_id: &str,
    plan_id: &str,
    step_id: &str,
) -> Result<()> {
    resume_plan_after(state, session_id, plan_id, step_id, StepStatus::Pending).await
}

/// 把某个步骤置成指定状态，并把计划退回 `pending` 后继续执行。
///
/// 已完成的步骤状态先与步骤记录对齐；构造计划回合时会排除 `Completed` / `Skipped`
/// 的步骤，因此续跑不会重复做已经做完的工作。
async fn resume_plan_after(
    state: &AppState,
    session_id: &str,
    plan_id: &str,
    step_id: &str,
    target: StepStatus,
) -> Result<()> {
    {
        let db = state.db.lock().await;
        let record = db
            .get_execution_plan(plan_id)?
            .ok_or_else(|| AppError::NotFound(format!("计划不存在: {plan_id}")))?;
        if record.status == PlanStatus::Running.as_str() {
            return Err(AppError::Busy("计划正在执行，请等它结束后再跳过或重试步骤。".to_string()));
        }

        let mut plan: ExecutionPlan = serde_json::from_str(&record.plan_json)?;
        if plan.session_id != session_id {
            return Err(AppError::InvalidInput("该计划不属于当前会话".to_string()));
        }

        // 步骤表是执行结果的权威来源；先回灌，避免把已完成的步骤重跑一遍。
        let records = db.get_plan_steps(plan_id)?;
        for step in plan.steps.iter_mut() {
            if let Some(record) = records.iter().find(|record| record.id == step.id) {
                if let Some(status) = step_status_from_db(&record.status) {
                    step.status = status;
                }
            }
        }

        mark_step_for_resume(&mut plan, step_id, &target)?;

        db.update_execution_plan_json(plan_id, &serde_json::to_string(&plan)?)?;
        db.update_execution_plan_status(plan_id, PlanStatus::Pending.as_str(), None)?;
        if let Some(mut record) = records.into_iter().find(|record| record.id == step_id) {
            record.status = target.as_str().to_string();
            if target != StepStatus::Failed {
                record.error = None;
            }
            db.upsert_plan_step(&record)?;
        }
    }

    // 计划已退回 `pending`：复用确认入口的执行链路，避免两套执行逻辑漂移。
    execute_plan(state, session_id, plan_id).await?;
    Ok(())
}

/// 在计划里把目标步骤改写成 `target`；已完成的步骤不允许再改。
fn mark_step_for_resume(
    plan: &mut ExecutionPlan,
    step_id: &str,
    target: &StepStatus,
) -> Result<()> {
    let step = plan
        .steps
        .iter_mut()
        .find(|step| step.id == step_id)
        .ok_or_else(|| AppError::NotFound(format!("步骤不存在: {step_id}")))?;
    if step.status == StepStatus::Completed {
        return Err(AppError::InvalidInput(
            "已完成的步骤不能跳过或重试".to_string(),
        ));
    }
    step.status = target.clone();
    Ok(())
}

/// 把落库的状态字符串还原成枚举；无法识别时返回 `None`（按原状态保留）。
fn step_status_from_db(value: &str) -> Option<StepStatus> {
    match value {
        "pending" => Some(StepStatus::Pending),
        "running" => Some(StepStatus::Running),
        "completed" => Some(StepStatus::Completed),
        "failed" => Some(StepStatus::Failed),
        "skipped" => Some(StepStatus::Skipped),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::db::models::Session;
    use agent_llm::intent::{DecomposedIntent, IntentConfig, IntentResult};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn intent(id: &str, path: PathSelection) -> IntentResult {
        IntentResult {
            id: id.to_string(),
            name: format!("意图 {id}"),
            description: format!("{id} 的说明"),
            domain_id: "test.domain".to_string(),
            domain_name: "程序开发".to_string(),
            config: IntentConfig {
                system_prompt_appendix: Some("be strict".to_string()),
                enabled_tools: Some(vec!["read".to_string(), "shell".to_string()]),
                model_id: Some("model-a".to_string()),
                max_iterations: Some(5),
                auto_escalate: false,
                workflow: Some("tool_execute".to_string()),
                preferred_roles: Vec::new(),
                allowed_subagents: Vec::new(),
                budget_cap: None,
            },
            path,
            confidence: 0.8,
        }
    }

    fn intent_with_tools(id: &str, tools: &[&str]) -> IntentResult {
        let mut result = intent(id, PathSelection::Fast);
        result.config.enabled_tools = Some(tools.iter().map(|tool| tool.to_string()).collect());
        result
    }

    fn decomposition(items: Vec<DecomposedIntent>) -> Decomposition {
        Decomposition::from_intents(
            items,
            DecisionSource::Llm,
            Vec::new(),
            DecisionEvidence::default(),
        )
    }

    fn ctx<'a>(session_tools: Option<Vec<String>>) -> PlanAssemblyContext<'a> {
        PlanAssemblyContext {
            session_id: "session-1",
            model_id: None,
            session_tools,
            tools_enabled: true,
        }
    }

    struct FixedExpander {
        steps: Vec<PlanStep>,
        fail: bool,
        calls: AtomicUsize,
    }

    impl FixedExpander {
        fn ok(steps: Vec<PlanStep>) -> Self {
            Self {
                steps,
                fail: false,
                calls: AtomicUsize::new(0),
            }
        }

        fn failing() -> Self {
            Self {
                steps: Vec::new(),
                fail: true,
                calls: AtomicUsize::new(0),
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait::async_trait]
    impl DeepExpander for FixedExpander {
        async fn expand(
            &self,
            _instruction: &str,
            _session_id: &str,
            _model_id: Option<&str>,
            _allowed_tools: Option<&[String]>,
            _tools_enabled: bool,
        ) -> std::result::Result<ExecutionPlan, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err("planner unavailable".to_string());
            }
            Ok(ExecutionPlan {
                id: "sub".to_string(),
                session_id: "session-1".to_string(),
                source: PlanSource::Dynamic {
                    goal: "sub".to_string(),
                    generated_by: "test".to_string(),
                },
                steps: self.steps.clone(),
                status: PlanStatus::Pending,
                created_at: "2026-11-09T00:00:00Z".to_string(),
                finished_at: None,
                rationale: None,
                edges: Vec::new(),
            })
        }
    }

    fn sub_step(id: &str, execution: ExecStep) -> PlanStep {
        PlanStep {
            id: id.to_string(),
            label: format!("Sub {id}"),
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
        }
    }

    fn sub_agent(instruction: &str, allowed_tools: Option<Vec<String>>) -> ExecStep {
        ExecStep::AgentTask {
            instruction: instruction.to_string(),
            model_id: Some("planner-model".to_string()),
            max_iterations: Some(3),
            allowed_tools,
            temperature: None,
            task_appendix: None,
            role: None,
        }
    }

    #[tokio::test]
    async fn intent_maps_to_an_agent_task_with_its_recipe() {
        let decomposition = decomposition(vec![DecomposedIntent::new(
            intent("test.a", PathSelection::Fast),
            "实现 CSV 导出",
            0.8,
            true,
        )]);
        let expander = FixedExpander::failing();

        let plan = assemble_plan(
            &decomposition,
            &ctx(Some(vec![
                "read".to_string(),
                "shell".to_string(),
                "write".to_string(),
            ])),
            &expander,
        )
        .await;

        assert_eq!(plan.steps.len(), 1);
        let step = &plan.steps[0];
        assert_eq!(step.label, "意图 test.a");
        assert_eq!(step.intent_id.as_deref(), Some("test.a"));
        assert_eq!(step.confidence, Some(0.8));
        assert!(step.uncertain);
        match &step.execution {
            ExecStep::AgentTask {
                instruction,
                model_id,
                max_iterations,
                allowed_tools,
                task_appendix,
                ..
            } => {
                assert_eq!(instruction, "实现 CSV 导出");
                assert_eq!(model_id.as_deref(), Some("model-a"));
                assert_eq!(*max_iterations, Some(5));
                assert_eq!(
                    allowed_tools.clone().unwrap_or_default(),
                    vec!["read".to_string(), "shell".to_string()]
                );
                assert_eq!(task_appendix.as_deref(), Some("be strict"));
            }
            other => panic!("expected an agent task, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn plan_steps_inherit_session_model_when_unspecified() {
        // 意图本身没指定模型（本地模型会话常见情况），应继承会话模型。
        let mut item = intent("test.a", PathSelection::Fast);
        item.config.model_id = None;
        let decomposition = decomposition(vec![DecomposedIntent::new(
            item,
            "实现 CSV 导出",
            0.9,
            false,
        )]);
        let expander = FixedExpander::failing();

        let plan = assemble_plan(
            &decomposition,
            &PlanAssemblyContext {
                session_id: "session-1",
                model_id: Some("local-model"),
                session_tools: None,
                tools_enabled: true,
            },
            &expander,
        )
        .await;

        match &plan.steps[0].execution {
            ExecStep::AgentTask { model_id, .. } => {
                assert_eq!(model_id.as_deref(), Some("local-model"));
            }
            other => panic!("expected an agent task, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn assemble_plan_attaches_intent_bundle() {
        let decomposition = decomposition(vec![DecomposedIntent::new(
            intent("test.a", PathSelection::Fast),
            "实现 CSV 导出",
            0.9,
            false,
        )]);
        let expander = FixedExpander::failing();

        let plan = assemble_plan(&decomposition, &ctx(None), &expander).await;

        let step = &plan.steps[0];
        assert_eq!(
            step.scope
                .as_ref()
                .map(|scope| scope.tools.selectors.clone()),
            Some(vec!["read".to_string(), "shell".to_string()])
        );
        assert_eq!(step.prompt_appendix.as_deref(), Some("be strict"));
        assert_eq!(step.workflow.as_deref(), Some("tool_execute"));
    }

    #[tokio::test]
    async fn multi_intent_steps_hold_their_own_tools() {
        let decomposition = decomposition(vec![
            DecomposedIntent::new(
                intent_with_tools("test.review", &["read"]),
                "先看",
                0.9,
                false,
            ),
            DecomposedIntent::new(
                intent_with_tools("test.implement", &["read", "write"]),
                "再改",
                0.9,
                false,
            ),
        ]);
        let expander = FixedExpander::failing();

        let plan = assemble_plan(
            &decomposition,
            &ctx(Some(vec![
                "read".to_string(),
                "write".to_string(),
                "shell".to_string(),
            ])),
            &expander,
        )
        .await;

        assert_eq!(plan.steps.len(), 2);
        assert_eq!(
            plan.steps[0]
                .scope
                .as_ref()
                .expect("scope")
                .tools
                .selectors,
            vec!["read".to_string()]
        );
        assert_eq!(
            plan.steps[1]
                .scope
                .as_ref()
                .expect("scope")
                .tools
                .selectors,
            vec!["read".to_string(), "write".to_string()]
        );
    }

    #[tokio::test]
    async fn intent_tools_never_widen_session_tools() {
        let decomposition = decomposition(vec![DecomposedIntent::new(
            intent_with_tools("test.implement", &["read", "write"]),
            "改",
            0.9,
            false,
        )]);
        let expander = FixedExpander::failing();

        let plan = assemble_plan(
            &decomposition,
            &ctx(Some(vec!["read".to_string()])),
            &expander,
        )
        .await;

        assert_eq!(
            plan.steps[0]
                .scope
                .as_ref()
                .expect("scope")
                .tools
                .selectors,
            vec!["read".to_string()]
        );
    }

    #[tokio::test]
    async fn resolved_scope_still_narrows_per_intent() {
        let mut decomposition = decomposition(vec![
            DecomposedIntent::new(
                intent_with_tools("test.review", &["read"]),
                "先看",
                0.9,
                false,
            ),
            DecomposedIntent::new(
                intent_with_tools("test.implement", &["read", "write"]),
                "再改",
                0.9,
                false,
            ),
        ]);
        decomposition.resolved = Some(agent_llm::intent::scope::ResolvedScope {
            tools: vec!["read".to_string(), "write".to_string()],
            prompts: Vec::new(),
            skills: Vec::new(),
            memory_limit: None,
            truncated: false,
            removals: Vec::new(),
        });
        let expander = FixedExpander::failing();

        let plan = assemble_plan(&decomposition, &ctx(None), &expander).await;

        assert_eq!(
            plan.steps[0]
                .scope
                .as_ref()
                .expect("scope")
                .tools
                .selectors,
            vec!["read".to_string()]
        );
        assert_eq!(
            plan.steps[1]
                .scope
                .as_ref()
                .expect("scope")
                .tools
                .selectors,
            vec!["read".to_string(), "write".to_string()]
        );
    }

    #[tokio::test]
    async fn step_tools_are_the_intersection_and_never_widened() {
        let decomposition = decomposition(vec![DecomposedIntent::new(
            intent("test.a", PathSelection::Fast),
            "只读任务",
            0.9,
            false,
        )]);
        let expander = FixedExpander::failing();

        let plan = assemble_plan(
            &decomposition,
            &ctx(Some(vec!["shell".to_string(), "read".to_string()])),
            &expander,
        )
        .await;

        let ExecStep::AgentTask { allowed_tools, .. } = &plan.steps[0].execution else {
            panic!("expected an agent task");
        };
        assert_eq!(
            allowed_tools.clone().unwrap_or_default(),
            vec!["shell".to_string(), "read".to_string()]
        );

        // 会话没有 shell 时，意图也不能凭空引入它。
        let plan = assemble_plan(
            &decomposition,
            &ctx(Some(vec!["read".to_string()])),
            &expander,
        )
        .await;
        let ExecStep::AgentTask { allowed_tools, .. } = &plan.steps[0].execution else {
            panic!("expected an agent task");
        };
        assert_eq!(
            allowed_tools.clone().unwrap_or_default(),
            vec!["read".to_string()]
        );
    }

    #[tokio::test]
    async fn uncertainty_does_not_widen_the_step_tools() {
        let certain = decomposition(vec![DecomposedIntent::new(
            intent("test.a", PathSelection::Fast),
            "do it",
            0.9,
            false,
        )]);
        let uncertain = decomposition(vec![DecomposedIntent::new(
            intent("test.a", PathSelection::Fast),
            "do it",
            0.1,
            true,
        )]);
        let expander = FixedExpander::failing();
        let session_tools = Some(vec!["read".to_string()]);

        let certain_plan = assemble_plan(&certain, &ctx(session_tools.clone()), &expander).await;
        let uncertain_plan = assemble_plan(&uncertain, &ctx(session_tools), &expander).await;

        let ExecStep::AgentTask {
            allowed_tools: a, ..
        } = &certain_plan.steps[0].execution
        else {
            panic!("expected an agent task");
        };
        let ExecStep::AgentTask {
            allowed_tools: b, ..
        } = &uncertain_plan.steps[0].execution
        else {
            panic!("expected an agent task");
        };
        assert_eq!(a, b);
    }

    #[tokio::test]
    async fn deep_intent_expands_into_sub_steps_with_narrowed_tools() {
        let mut deep = intent("test.deep", PathSelection::Deep);
        deep.config.enabled_tools = Some(vec!["read".to_string()]);
        let decomposition =
            decomposition(vec![DecomposedIntent::new(deep, "重构模块", 0.7, false)]);

        let expander = FixedExpander::ok(vec![
            sub_step(
                "1",
                sub_agent(
                    "先读文件",
                    Some(vec!["read".to_string(), "write".to_string()]),
                ),
            ),
            sub_step(
                "2",
                ExecStep::ToolCall {
                    tool: "shell".to_string(),
                    params: Default::default(),
                    retry: None,
                    timeout_seconds: None,
                },
            ),
            sub_step("3", sub_agent("再改代码", None)),
        ]);

        let plan = assemble_plan(
            &decomposition,
            &ctx(Some(vec!["read".to_string(), "shell".to_string()])),
            &expander,
        )
        .await;

        assert_eq!(expander.calls(), 1);
        // 越界的 shell 工具步骤被丢弃，剩下两个 agent 步骤。
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(plan.steps[0].intent_id.as_deref(), Some("test.deep"));
        assert_eq!(plan.steps[0].id, "test.deep-1");
        match &plan.steps[0].execution {
            ExecStep::AgentTask {
                instruction,
                model_id,
                allowed_tools,
                task_appendix,
                ..
            } => {
                assert_eq!(instruction, "先读文件");
                assert_eq!(model_id.as_deref(), Some("model-a"), "意图模型优先");
                assert_eq!(
                    allowed_tools.clone().unwrap_or_default(),
                    vec!["read".to_string()]
                );
                assert_eq!(task_appendix.as_deref(), Some("be strict"));
            }
            other => panic!("expected an agent task, got {other:?}"),
        }
        match &plan.steps[1].execution {
            ExecStep::AgentTask { allowed_tools, .. } => assert_eq!(
                allowed_tools.clone().unwrap_or_default(),
                vec!["read".to_string()]
            ),
            other => panic!("expected an agent task, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn deep_expansion_failure_falls_back_to_a_single_step() {
        let decomposition = decomposition(vec![DecomposedIntent::new(
            intent("test.deep", PathSelection::Deep),
            "重构模块",
            0.7,
            false,
        )]);
        let expander = FixedExpander::failing();

        let plan = assemble_plan(&decomposition, &ctx(None), &expander).await;

        assert_eq!(plan.steps.len(), 1);
        let ExecStep::AgentTask { instruction, .. } = &plan.steps[0].execution else {
            panic!("expected an agent task");
        };
        assert_eq!(instruction, "重构模块");
    }

    // ── 计划持久化与确认 ──

    fn test_db() -> Database {
        Database::new_test().expect("in-memory db")
    }

    fn insert_session(db: &Database, id: &str) {
        let now = "2026-11-09T00:00:00Z".to_string();
        db.create_session(&Session {
            id: id.to_string(),
            title: id.to_string(),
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
            intent_domain_mode: "none".to_string(),
            parent_session_id: None,
            agent_id: None,
            kind: "primary".to_string(),
            task_mode: "auto".to_string(),
            subagent_brief: None,
        })
        .expect("create session");
    }

    async fn sample_plan(session_id: &str, count: usize) -> ExecutionPlan {
        let items: Vec<DecomposedIntent> = (0..count)
            .map(|index| {
                DecomposedIntent::new(
                    intent(&format!("test.{index}"), PathSelection::Fast),
                    format!("do {index}"),
                    0.9,
                    false,
                )
            })
            .collect();
        assemble_plan(
            &decomposition(items),
            &PlanAssemblyContext {
                session_id,
                model_id: None,
                session_tools: None,
                tools_enabled: true,
            },
            &FixedExpander::failing(),
        )
        .await
    }

    #[tokio::test]
    async fn skip_marks_only_the_target_step() {
        let mut plan = sample_plan("session-1", 3).await;
        plan.steps[1].status = StepStatus::Failed;
        let step_id = plan.steps[1].id.clone();

        mark_step_for_resume(&mut plan, &step_id, &StepStatus::Skipped).expect("skip");

        assert!(matches!(plan.steps[0].status, StepStatus::Pending));
        assert!(matches!(plan.steps[1].status, StepStatus::Skipped));
        assert!(matches!(plan.steps[2].status, StepStatus::Pending));
    }

    #[tokio::test]
    async fn completed_step_cannot_be_skipped_or_retried() {
        let mut plan = sample_plan("session-1", 2).await;
        plan.steps[0].status = StepStatus::Completed;
        let step_id = plan.steps[0].id.clone();

        let error = mark_step_for_resume(&mut plan, &step_id, &StepStatus::Pending)
            .expect_err("已完成的步骤必须拒绝跳过或重试");

        assert!(error.to_string().contains("已完成"));
    }

    #[tokio::test]
    async fn pending_plan_has_no_side_effects_until_confirmed() {
        let db = test_db();
        insert_session(&db, "session-1");
        let plan = sample_plan("session-1", 2).await;

        persist_pending_plan(&db, &plan).expect("persist pending plan");

        let record = db.get_execution_plan(&plan.id).unwrap().expect("plan row");
        assert_eq!(record.status, PlanStatus::Pending.as_str());
        let steps = db.get_plan_steps(&plan.id).unwrap();
        assert_eq!(steps.len(), 2);
        assert!(steps.iter().all(|step| step.status == "pending"));
        assert!(steps.iter().all(|step| step.result_json.is_none()));
        assert!(
            db.get_messages("session-1").unwrap().is_empty(),
            "确认前不得产生任何消息（也就没有步骤副作用）"
        );

        // 未确认的计划可以被执行入口读取；取消后则不行。
        assert!(load_confirmable_plan(&db, "session-1", &plan.id).is_ok());
        cancel_pending_plan(&db, &plan.id).expect("cancel");
        assert!(load_confirmable_plan(&db, "session-1", &plan.id).is_err());
    }

    #[tokio::test]
    async fn preview_plan_is_pending_and_does_not_bind_active_plan() {
        let db = std::sync::Arc::new(tokio::sync::Mutex::new(test_db()));
        {
            let guard = db.lock().await;
            insert_session(&guard, "session-preview");
        }
        let decomposition = decomposition(vec![DecomposedIntent::new(
            intent("test.one", PathSelection::Fast),
            "改代码",
            0.9,
            false,
        )]);

        let plan = persist_preview_plan(
            &db,
            "session-preview",
            None,
            &decomposition,
            None,
            &FixedExpander::failing(),
        )
        .await
        .expect("preview plan");

        let guard = db.lock().await;
        assert_eq!(
            guard
                .get_execution_plan(&plan.id)
                .unwrap()
                .expect("plan row")
                .status,
            PlanStatus::Pending.as_str()
        );
        assert_eq!(
            guard
                .get_session("session-preview")
                .unwrap()
                .expect("session row")
                .active_plan_id,
            None,
            "预览不能提前绑定 active_plan_id"
        );

        match task_outcome(&decomposition, &plan.id, None) {
            TurnIntentOutcome::Task {
                plan_id, intents, ..
            } => {
                assert_eq!(plan_id, plan.id);
                assert_eq!(intents.len(), 1);
                assert_eq!(intents[0].intent_id, "test.one");
            }
            other => panic!("expected a task outcome, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn confirmable_plan_rejects_a_foreign_session() {
        let db = test_db();
        insert_session(&db, "session-1");
        insert_session(&db, "session-2");
        let plan = sample_plan("session-1", 1).await;
        persist_pending_plan(&db, &plan).unwrap();

        assert!(load_confirmable_plan(&db, "session-2", &plan.id).is_err());
    }

    #[tokio::test]
    async fn editing_a_step_rewrites_only_that_instruction() {
        let db = test_db();
        insert_session(&db, "session-1");
        let mut plan = sample_plan("session-1", 2).await;
        persist_pending_plan(&db, &plan).unwrap();
        let step_id = plan.steps[0].id.clone();

        apply_step_instruction(&mut plan, &step_id, "改写成新指令").expect("rewrite instruction");
        persist_edited_plan(&db, &plan).expect("persist edit");

        let reloaded = load_pending_plan(&db, &plan.id).unwrap();
        let ExecStep::AgentTask { instruction, .. } = &reloaded.steps[0].execution else {
            panic!("expected an agent task");
        };
        assert_eq!(instruction, "改写成新指令");
        let ExecStep::AgentTask {
            instruction: untouched,
            ..
        } = &reloaded.steps[1].execution
        else {
            panic!("expected an agent task");
        };
        assert_eq!(untouched, "do 1");
    }

    #[tokio::test]
    async fn removing_a_step_reindexes_the_rest() {
        let db = test_db();
        insert_session(&db, "session-1");
        let mut plan = sample_plan("session-1", 3).await;
        persist_pending_plan(&db, &plan).unwrap();
        let removed = plan.steps[1].id.clone();

        remove_step(&mut plan, &removed).expect("remove step");
        persist_edited_plan(&db, &plan).expect("persist edit");

        let steps = db.get_plan_steps(&plan.id).unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].step_index, 0);
        assert_eq!(steps[1].step_index, 1);
        assert!(steps.iter().all(|step| step.id != removed));
    }

    #[tokio::test]
    async fn the_last_step_cannot_be_removed() {
        let mut plan = sample_plan("session-1", 1).await;
        let step_id = plan.steps[0].id.clone();

        assert!(remove_step(&mut plan, &step_id).is_err());
    }

    #[tokio::test]
    async fn cancelling_a_plan_keeps_history_and_clears_the_cache_pointer() {
        let db = test_db();
        insert_session(&db, "session-1");
        let plan = sample_plan("session-1", 1).await;
        persist_pending_plan(&db, &plan).unwrap();
        db.set_session_active_plan("session-1", Some(&plan.id))
            .unwrap();

        cancel_pending_plan(&db, &plan.id).unwrap();

        let record = db
            .get_execution_plan(&plan.id)
            .unwrap()
            .expect("history kept");
        assert_eq!(record.status, PlanStatus::Cancelled.as_str());
        let session = db.get_session("session-1").unwrap().expect("session");
        assert!(session.active_plan_id.is_none());
    }

    #[tokio::test]
    async fn cached_plan_rebuilds_the_intent_list_without_a_model_call() {
        let db = test_db();
        insert_session(&db, "session-1");
        let plan = sample_plan("session-1", 2).await;
        persist_pending_plan(&db, &plan).unwrap();

        let rebuilt = decomposition_from_plan(&db, "session-1", &plan.id).expect("plan available");

        assert_eq!(rebuilt.intents.len(), 2);
        assert_eq!(rebuilt.intents[0].instruction, "do 0");
        assert_eq!(rebuilt.intents[1].instruction, "do 1");
        assert_eq!(rebuilt.intents[0].intent.name, "意图 test.0");
    }

    #[tokio::test]
    async fn a_missing_or_foreign_plan_is_unavailable() {
        let db = test_db();
        insert_session(&db, "session-1");
        insert_session(&db, "session-2");
        let plan = sample_plan("session-1", 1).await;
        persist_pending_plan(&db, &plan).unwrap();

        assert!(decomposition_from_plan(&db, "session-1", "no-such-plan").is_none());
        assert!(
            decomposition_from_plan(&db, "session-2", &plan.id).is_none(),
            "别人的计划不算本会话的缓存"
        );
    }

    #[tokio::test]
    async fn a_zero_step_plan_rebuilds_to_an_available_empty_decomposition() {
        let db = test_db();
        insert_session(&db, "session-1");
        let mut plan = sample_plan("session-1", 1).await;
        plan.steps.clear();
        persist_pending_plan(&db, &plan).unwrap();

        let rebuilt =
            decomposition_from_plan(&db, "session-1", &plan.id).expect("0 步计划仍是可用的缓存");

        assert!(rebuilt.is_empty());
    }

    #[tokio::test]
    async fn intent_library_change_invalidates_every_session_cache() {
        let db = test_db();
        insert_session(&db, "session-1");
        insert_session(&db, "session-2");
        let first = sample_plan("session-1", 1).await;
        let second = sample_plan("session-2", 1).await;
        persist_pending_plan(&db, &first).unwrap();
        persist_pending_plan(&db, &second).unwrap();
        db.set_session_active_plan("session-1", Some(&first.id))
            .unwrap();
        db.set_session_active_plan("session-2", Some(&second.id))
            .unwrap();

        db.clear_all_active_plans().unwrap();

        for id in ["session-1", "session-2"] {
            let session = db.get_session(id).unwrap().expect("session");
            assert!(session.active_plan_id.is_none());
        }
        // 计划历史记录保留。
        assert!(db.get_execution_plan(&first.id).unwrap().is_some());
        assert!(db.get_execution_plan(&second.id).unwrap().is_some());
    }

    #[tokio::test]
    async fn switching_domain_invalidates_only_that_session() {
        let db = test_db();
        insert_session(&db, "session-1");
        insert_session(&db, "session-2");
        let first = sample_plan("session-1", 1).await;
        let second = sample_plan("session-2", 1).await;
        persist_pending_plan(&db, &first).unwrap();
        persist_pending_plan(&db, &second).unwrap();
        db.set_session_active_plan("session-1", Some(&first.id))
            .unwrap();
        db.set_session_active_plan("session-2", Some(&second.id))
            .unwrap();

        db.clear_session_active_plan("session-1").unwrap();

        assert!(db
            .get_session("session-1")
            .unwrap()
            .expect("session")
            .active_plan_id
            .is_none());
        assert_eq!(
            db.get_session("session-2")
                .unwrap()
                .expect("session")
                .active_plan_id
                .as_deref(),
            Some(second.id.as_str())
        );
    }

    // ── 拆解缓存：合法零意图 vs 分解器不可用 ──

    #[tokio::test]
    async fn unavailable_decomposition_is_not_cached_as_a_plan() {
        let db = Arc::new(tokio::sync::Mutex::new(test_db()));
        {
            let guard = db.lock().await;
            insert_session(&guard, "session-1");
        }
        let unavailable = Decomposition::zero_intent(
            DecisionSource::Unavailable,
            Vec::new(),
            DecisionEvidence::default(),
        );

        let cached = cache_decomposition_plan(
            &db,
            "session-1",
            None,
            &unavailable,
            None,
            &FixedExpander::failing(),
        )
        .await
        .expect("cache attempt");

        assert!(cached.is_none(), "不可用不得落计划");
        let guard = db.lock().await;
        assert!(guard.list_execution_plans("session-1").unwrap().is_empty());
        assert!(
            guard
                .get_session("session-1")
                .unwrap()
                .expect("session")
                .active_plan_id
                .is_none(),
            "不可用时不得设 active_plan_id，否则瞬时失败会被永久固化"
        );
    }

    #[tokio::test]
    async fn legal_zero_intent_is_cached_as_a_zero_step_plan() {
        let db = Arc::new(tokio::sync::Mutex::new(test_db()));
        {
            let guard = db.lock().await;
            insert_session(&guard, "session-1");
        }
        let zero = Decomposition::zero_intent(
            DecisionSource::Fallback,
            Vec::new(),
            DecisionEvidence::default(),
        );

        let cached =
            cache_decomposition_plan(&db, "session-1", None, &zero, None, &FixedExpander::failing())
                .await
                .expect("cache zero intent")
                .expect("合法零意图必须落缓存");

        assert!(cached.steps.is_empty(), "零意图缓存是 0 步计划");
        let guard = db.lock().await;
        assert_eq!(
            guard
                .get_session("session-1")
                .unwrap()
                .expect("session")
                .active_plan_id
                .as_deref(),
            Some(cached.id.as_str()),
            "零意图缓存必须挂到会话上，后续消息才能复用"
        );
        let rebuilt = decomposition_from_plan(&guard, "session-1", &cached.id)
            .expect("0 步计划仍是可用的缓存");
        assert!(rebuilt.is_empty());
    }

    fn resolved_scope() -> agent_llm::intent::scope::ResolvedScope {
        agent_llm::intent::scope::ResolvedScope {
            tools: vec!["builtin:read".to_string(), "builtin:shell".to_string()],
            prompts: vec!["intent.dev".to_string()],
            skills: Vec::new(),
            memory_limit: Some(5),
            truncated: true,
            removals: Vec::new(),
        }
    }

    #[test]
    fn scope_payload_is_empty_when_not_resolved() {
        let mut decomposition = decomposition(Vec::new());
        decomposition.scope_status = ScopeStatus::SkippedSmallCatalog;

        let payload = scope_payload(&decomposition);

        assert_eq!(payload.status, "skipped_small_catalog");
        assert!(!payload.cached);
        assert!(payload.tools.is_empty());
        assert!(payload.prompts.is_empty());
        assert_eq!(payload.memory_limit, None);
        assert!(!payload.truncated);
    }

    #[test]
    fn scope_payload_mirrors_resolved_scope() {
        let mut decomposition = decomposition(Vec::new());
        decomposition.scope_status = ScopeStatus::Applied {
            selected: 2,
            catalog_size: 9,
            cached: true,
        };
        decomposition.resolved = Some(resolved_scope());

        let payload = scope_payload(&decomposition);

        assert_eq!(payload.status, "applied");
        assert!(payload.cached);
        assert_eq!(payload.tools, vec!["builtin:read", "builtin:shell"]);
        assert_eq!(payload.prompts, vec!["intent.dev"]);
        assert_eq!(payload.memory_limit, Some(5));
        assert!(payload.truncated);
    }
}
