//! 执行计划的类型定义：会话模式、步骤类型、计划状态、进度事件与执行句柄。
//!
//! 本模块只描述数据结构与状态迁移的取值，不包含任何执行逻辑。
//! 约束：所有会写入 SQLite 的枚举必须保持 `serde` 的序列化取值不变，
//! 否则历史数据将无法反序列化；需要字符串形式时使用各枚举的 `as_str()`。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::orchestrator::plan_error::ExecutionError;

// ── 会话模式与状态 ──

/// Session 执行模式
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum SessionMode {
    #[default]
    Chat,
    Autonomous,
}

/// 一次计划运行的执行范围。
///
/// `Autonomous` 保留原有行为：运行时接管会话执行状态
/// （`sessions.mode`、`active_plan_id`、`execution_status`）。
/// `Interactive` 用于聊天轮次：计划仍会被持久化，但不触碰会话状态，
/// 会话因此保持普通的 `chat` 模式。
/// `Planned` 用于用户确认后的会话级计划：持久化计划、写入
/// `active_plan_id` 与 `execution_status`，但**不改** `sessions.mode`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanRunMode {
    Autonomous,
    Interactive,
    Planned,
}

impl PlanRunMode {
    /// 是否接管 `sessions.mode`（只有自主模式会把它改成 `autonomous`）。
    pub fn writes_session_mode(self) -> bool {
        matches!(self, PlanRunMode::Autonomous)
    }

    /// 是否写会话执行状态（`active_plan_id` 与 `execution_status`）。
    pub fn writes_session_state(self) -> bool {
        !matches!(self, PlanRunMode::Interactive)
    }
}

/// Session 执行状态（序列化为 JSON 存储在 DB）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ExecStatus {
    #[default]
    Idle,
    Running {
        step_index: usize,
        started_at: String,
    },
    Paused {
        step_index: usize,
        reason: String,
    },
    Completed {
        finished_at: String,
    },
    Failed {
        step_index: usize,
        error: String,
    },
    Cancelled,
}

// ── 执行步骤类型 ──

/// 统一执行步骤
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExecStep {
    AgentTask {
        instruction: String,
        #[serde(default)]
        model_id: Option<String>,
        #[serde(default)]
        max_iterations: Option<usize>,
        #[serde(default)]
        allowed_tools: Option<Vec<String>>,
        #[serde(default)]
        temperature: Option<f32>,
        /// 该步骤的任务补充说明；执行时并入任务上下文，不进入角色 system 提示。
        ///
        /// 旧计划把同一内容写在 `system_prompt_appendix` 里，别名保证仍可读取。
        #[serde(default, rename = "task_appendix", alias = "system_prompt_appendix")]
        task_appendix: Option<String>,
        /// 该步骤承担的内置角色名（如 `explorer`、`editor`）。
        ///
        /// 执行时按角色注入身份提示、轮数上限与工具边界；旧计划没有该字段，
        /// 缺省时按无角色执行。
        #[serde(default)]
        role: Option<String>,
    },
    LlmCall {
        prompt: String,
        #[serde(default)]
        system_prompt: Option<String>,
        #[serde(default)]
        model_id: Option<String>,
        #[serde(default)]
        temperature: Option<f32>,
        #[serde(default)]
        max_tokens: Option<u32>,
    },
    ToolCall {
        tool: String,
        #[serde(default)]
        params: HashMap<String, Value>,
        #[serde(default)]
        retry: Option<RetryConfig>,
        #[serde(default)]
        timeout_seconds: Option<u64>,
    },
    Condition {
        expression: String,
        #[serde(default)]
        on_true: BranchTarget,
        #[serde(default)]
        on_false: BranchTarget,
    },
    /// 执行一个预定义的 YAML 工作流作为子 Plan
    Pipeline {
        name: String,
        #[serde(default)]
        params: HashMap<String, String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum BranchTarget {
    #[default]
    Continue,
    End,
    Goto(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryConfig {
    pub max: u32,
    #[serde(default = "default_retry_delay")]
    pub delay_seconds: u64,
}

fn default_retry_delay() -> u64 {
    3
}

/// 将 ExecStep 变体映射为类型字符串（用于 checkpoint）
pub fn exec_step_type_name(step: &ExecStep) -> &'static str {
    match step {
        ExecStep::AgentTask { .. } => "agent_task",
        ExecStep::LlmCall { .. } => "llm_call",
        ExecStep::ToolCall { .. } => "tool_call",
        ExecStep::Condition { .. } => "condition",
        ExecStep::Pipeline { .. } => "pipeline",
    }
}

// ── 计划（Plan） ──

/// Plan 来源
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlanSource {
    Dynamic { goal: String, generated_by: String },
    Static { workflow_name: String },
}

/// 两个计划步骤之间的依赖边：`to` 依赖 `from`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanEdge {
    pub from: String,
    pub to: String,
}

impl PlanEdge {
    /// 创建一条从 `from` 指向 `to` 的依赖边。
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
        }
    }
}

/// 执行计划
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPlan {
    pub id: String,
    pub session_id: String,
    pub source: PlanSource,
    pub steps: Vec<PlanStep>,
    pub status: PlanStatus,
    pub created_at: String,
    #[serde(default)]
    pub finished_at: Option<String>,
    /// 计划拆解的取舍理由；旧计划没有该字段。
    #[serde(default)]
    pub rationale: Option<String>,
    /// 步骤依赖边；空表示按数组顺序执行（旧计划与旧 `plan_json`）。
    #[serde(default)]
    pub edges: Vec<PlanEdge>,
}

/// 计划级预算：节点数、重规划次数与 LLM 型步骤上限。
///
/// `max_llm_calls` 按「计划的 LLM 型步骤数 + 1 次规划调用」估算，不统计
/// `ToolLoop` 内部的每轮调用。
#[derive(Debug, Clone, Copy)]
pub struct PlanBudget {
    pub max_nodes: usize,
    pub max_replans: usize,
    pub max_llm_calls: Option<usize>,
}

impl Default for PlanBudget {
    fn default() -> Self {
        Self {
            max_nodes: 5,
            max_replans: 1,
            max_llm_calls: Some(12),
        }
    }
}

impl PlanBudget {
    /// 校验计划是否在预算内；返回可读的超限原因。
    pub fn check(&self, plan: &ExecutionPlan) -> Result<(), String> {
        if plan.steps.len() > self.max_nodes {
            return Err(format!(
                "plan has {} steps, budget allows at most {}",
                plan.steps.len(),
                self.max_nodes
            ));
        }
        if let Some(max) = self.max_llm_calls {
            let llm_steps = plan
                .steps
                .iter()
                .filter(|step| {
                    matches!(
                        step.execution,
                        ExecStep::AgentTask { .. } | ExecStep::LlmCall { .. }
                    )
                })
                .count();
            let estimated = llm_steps + 1;
            if estimated > max {
                return Err(format!(
                    "plan needs about {} LLM calls, budget allows at most {}",
                    estimated, max
                ));
            }
        }
        Ok(())
    }
}

/// 计划末尾自动附加的验证步骤 id（幂等标记）。
pub const VERIFY_STEP_ID: &str = "step_verify";

/// 在计划末尾追加一个 `reviewer` 角色的验证步骤。
///
/// 返回是否追加：计划为空、已存在验证步骤或会超出 `max_nodes` 时不追加。
/// 计划带依赖边时，把所有没有后继的终端步骤连到验证步骤，确保它最后执行；
/// 没有依赖边时保持数组顺序，验证步骤天然在末尾。
pub fn append_verify_step(plan: &mut ExecutionPlan, max_nodes: usize) -> bool {
    if plan.steps.is_empty()
        || plan.steps.len() >= max_nodes
        || plan.steps.iter().any(|step| step.id == VERIFY_STEP_ID)
    {
        return false;
    }

    let goal = match &plan.source {
        PlanSource::Dynamic { goal, .. } => goal.as_str(),
        _ => "",
    };
    let instruction = if goal.is_empty() {
        "Verify the whole result against the original request. Report concrete gaps as a list; \
         reply with `PASS` only when every requirement is met."
            .to_string()
    } else {
        format!(
            "Verify the whole result against the original goal: {goal}\n\
             Report concrete gaps as a list; reply with `PASS` only when every requirement is met."
        )
    };

    let terminal_ids: Vec<String> = if plan.edges.is_empty() {
        Vec::new()
    } else {
        let sources: Vec<&str> = plan.edges.iter().map(|edge| edge.from.as_str()).collect();
        plan.steps
            .iter()
            .filter(|step| !sources.iter().any(|source| *source == step.id))
            .map(|step| step.id.clone())
            .collect()
    };

    plan.steps.push(PlanStep {
        id: VERIFY_STEP_ID.to_string(),
        label: "验证结果".to_string(),
        execution: ExecStep::AgentTask {
            instruction,
            model_id: None,
            max_iterations: None,
            allowed_tools: None,
            temperature: None,
            task_appendix: None,
            role: Some("reviewer".to_string()),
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
    });
    for terminal in terminal_ids {
        plan.edges.push(PlanEdge::new(terminal, VERIFY_STEP_ID));
    }
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl PlanStatus {
    /// 返回写入 `execution_plans.status` 的字符串。
    ///
    /// 取值与 `serde` 的 `snake_case` 序列化结果完全一致，改动会破坏
    /// 已落库的历史数据，因此这里集中定义，调用点不再硬编码字面量。
    pub fn as_str(&self) -> &'static str {
        match self {
            PlanStatus::Pending => "pending",
            PlanStatus::Running => "running",
            PlanStatus::Completed => "completed",
            PlanStatus::Failed => "failed",
            PlanStatus::Cancelled => "cancelled",
        }
    }
}

/// Plan 中的单个步骤
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: String,
    pub label: String,
    pub execution: ExecStep,
    #[serde(default)]
    pub status: StepStatus,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    /// 产生该步骤的意图 id；计划由 planner 生成（而非拆解）时为空。
    #[serde(default)]
    pub intent_id: Option<String>,
    /// 拆解时该意图的置信度。
    #[serde(default)]
    pub confidence: Option<f32>,
    /// 置信度低于意图阈值；只影响展示，不放宽任何配方。
    #[serde(default)]
    pub uncertain: bool,
    /// 该步骤推导出的意图作用域快照（工具/提示词等收窄轴）。
    ///
    /// 旧计划没有这一段，反序列化为 `None` 表示「不额外收窄」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<agent_llm::intent::scope::IntentScopeV1>,
    /// 意图的提示词补充，随步骤持久化以便确认卡与执行时都能看到。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_appendix: Option<String>,
    /// 意图绑定的工作流名；空表示该意图不使用工作流。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum StepStatus {
    #[default]
    Pending,
    Running,
    Completed,
    Failed,
    Skipped,
}

impl StepStatus {
    /// 返回写入 `plan_steps.status` 的字符串。
    ///
    /// 与 [`PlanStatus::as_str`] 相同，取值必须与 `serde` 序列化结果一致。
    pub fn as_str(&self) -> &'static str {
        match self {
            StepStatus::Pending => "pending",
            StepStatus::Running => "running",
            StepStatus::Completed => "completed",
            StepStatus::Failed => "failed",
            StepStatus::Skipped => "skipped",
        }
    }
}

// ── 运行结果 ──

/// 计划运行期间成功完成的单个步骤。
#[derive(Debug, Clone)]
pub struct CompletedStep {
    pub index: usize,
    pub id: String,
    pub label: String,
    pub result: Value,
}

/// 所有步骤均成功完成时的运行结果。
#[derive(Debug, Clone, Default)]
pub struct PlanOutcome {
    pub plan_id: String,
    pub session_id: String,
    pub completed: Vec<CompletedStep>,
}

impl PlanOutcome {
    /// 把已完成步骤中非空的文本结果拼接起来。
    pub fn combined_result(&self) -> Option<String> {
        combine_step_results(&self.completed)
    }
}

/// 计划被接受且执行已经开始之后的失败。
///
/// 携带失败前已完成步骤的结果，让调用方可以展示部分产出，
/// 而不是丢弃已经发生的副作用。
#[derive(Debug, Clone)]
pub struct PlanFailure {
    pub completed: Vec<CompletedStep>,
    pub failed_step: String,
    pub message: String,
}

impl PlanFailure {
    /// 把已完成步骤中非空的文本结果拼接起来。
    pub fn combined_result(&self) -> Option<String> {
        combine_step_results(&self.completed)
    }

    /// 转换回旧版错误类型，使既有调用方无需改动。
    pub fn to_execution_error(&self) -> ExecutionError {
        if self.message == ExecutionError::Cancelled.to_string() {
            ExecutionError::Cancelled
        } else {
            ExecutionError::StepFailed {
                step: self.completed.len(),
                message: self.message.clone(),
            }
        }
    }
}

fn combine_step_results(steps: &[CompletedStep]) -> Option<String> {
    let parts: Vec<String> = steps
        .iter()
        .filter_map(|step| match &step.result {
            Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
            Value::Null => None,
            other => Some(other.to_string()),
        })
        .collect();

    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

// ── 事件 ──
//
// 负载类型已下沉到 `agent-protocol`，这里只做转出，保持既有路径不变。
pub use agent_protocol::events::{ExecutionLogEntry, PlanProgressEvent};

// ── 数据库记录 ──

pub use agent_core::db::models::{ExecutionPlanRecord, PlanStepRecord};

// ── 执行句柄 ──

/// 运行时执行句柄，用于外部控制暂停/取消
pub struct ExecutionHandle {
    pub cancel_flag: Arc<AtomicBool>,
    pub pause_flag: Arc<AtomicBool>,
    pub session_id: String,
    pub plan_id: String,
}

impl ExecutionHandle {
    /// 为一次计划运行创建句柄，初始状态为「未取消、未暂停」。
    pub fn new(session_id: String, plan_id: String) -> Self {
        Self {
            cancel_flag: Arc::new(AtomicBool::new(false)),
            pause_flag: Arc::new(AtomicBool::new(false)),
            session_id,
            plan_id,
        }
    }

    /// 请求取消：运行循环在下一个检查点退出。
    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    /// 请求暂停：运行循环在步骤之间自旋等待，直到 [`Self::resume`]。
    pub fn pause(&self) {
        self.pause_flag.store(true, Ordering::Relaxed);
    }

    /// 解除暂停。
    pub fn resume(&self) {
        self.pause_flag.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 历史计划（没有 intent 元数据与提示词附录）必须仍能反序列化。
    #[test]
    fn legacy_plan_step_deserializes_with_defaults() {
        let legacy = r#"{
            "id": "step-1",
            "label": "Step 1",
            "execution": {
                "type": "agent_task",
                "instruction": "do the thing",
                "model_id": "m"
            },
            "status": "pending"
        }"#;

        let step: PlanStep = serde_json::from_str(legacy).expect("legacy plan step");
        assert!(step.intent_id.is_none());
        assert!(step.confidence.is_none());
        assert!(!step.uncertain);

        match step.execution {
            ExecStep::AgentTask { task_appendix, .. } => assert!(task_appendix.is_none()),
            other => panic!("expected agent task, got {other:?}"),
        }
    }

    /// 新字段必须随计划一起持久化，才能在确认卡上展示。
    #[test]
    fn plan_step_round_trips_intent_metadata() {
        let step = PlanStep {
            id: "step-1".to_string(),
            label: "实现功能".to_string(),
            execution: ExecStep::AgentTask {
                instruction: "实现 CSV 导出".to_string(),
                model_id: Some("model-a".to_string()),
                max_iterations: Some(5),
                allowed_tools: Some(vec!["read".to_string()]),
                temperature: None,
                task_appendix: Some("be strict".to_string()),
                role: Some("editor".to_string()),
            },
            status: StepStatus::Pending,
            result: None,
            error: None,
            started_at: None,
            duration_ms: None,
            intent_id: Some("builtin.software_dev.implement".to_string()),
            confidence: Some(0.82),
            uncertain: true,
            scope: Some(agent_llm::intent::scope::IntentScopeV1::allow_exact(&[
                "read_file".to_string(),
            ])),
            prompt_appendix: Some("只改路由".to_string()),
            workflow: Some("tool_execute".to_string()),
        };

        let json = serde_json::to_string(&step).expect("serialize");
        let restored: PlanStep = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(
            restored.intent_id.as_deref(),
            Some("builtin.software_dev.implement")
        );
        assert_eq!(restored.confidence, Some(0.82));
        assert!(restored.uncertain);
        assert_eq!(restored.scope, step.scope);
        assert_eq!(restored.prompt_appendix.as_deref(), Some("只改路由"));
        assert_eq!(restored.workflow.as_deref(), Some("tool_execute"));
        match restored.execution {
            ExecStep::AgentTask { task_appendix, .. } => {
                assert_eq!(task_appendix.as_deref(), Some("be strict"))
            }
            other => panic!("expected agent task, got {other:?}"),
        }
    }

    fn plan_with_llm_steps(total: usize, llm_steps: usize) -> ExecutionPlan {
        ExecutionPlan {
            id: "plan-budget".to_string(),
            session_id: "s1".to_string(),
            source: PlanSource::Dynamic {
                goal: "g".to_string(),
                generated_by: "test".to_string(),
            },
            steps: (0..total)
                .map(|i| PlanStep {
                    id: format!("step-{i}"),
                    label: format!("Step {i}"),
                    execution: if i < llm_steps {
                        ExecStep::LlmCall {
                            prompt: "p".to_string(),
                            system_prompt: None,
                            model_id: None,
                            temperature: None,
                            max_tokens: None,
                        }
                    } else {
                        ExecStep::Condition {
                            expression: "true".to_string(),
                            on_true: BranchTarget::Continue,
                            on_false: BranchTarget::End,
                        }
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
                .collect(),
            status: PlanStatus::Pending,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            finished_at: None,
            rationale: None,
            edges: Vec::new(),
        }
    }

    #[test]
    fn budget_rejects_too_many_nodes() {
        let budget = PlanBudget::default();

        assert!(budget.check(&plan_with_llm_steps(5, 1)).is_ok());
        let error = budget.check(&plan_with_llm_steps(6, 1)).expect_err("超节点必须拒绝");
        assert!(error.contains("steps"), "{error}");
    }

    #[test]
    fn budget_rejects_too_many_llm_steps() {
        let budget = PlanBudget {
            max_nodes: 10,
            max_replans: 1,
            max_llm_calls: Some(2),
        };

        // 2 个 LLM 型步骤 + 1 次规划调用 = 3 > 2。
        let error = budget
            .check(&plan_with_llm_steps(3, 2))
            .expect_err("超 LLM 预算必须拒绝");
        assert!(error.contains("LLM"), "{error}");

        let unlimited = PlanBudget {
            max_llm_calls: None,
            ..budget
        };
        assert!(unlimited.check(&plan_with_llm_steps(3, 3)).is_ok());
    }

    #[test]
    fn append_verify_step_adds_reviewer_at_tail() {
        let mut plan = plan_with_llm_steps(2, 1);

        assert!(append_verify_step(&mut plan, 5));

        assert_eq!(plan.steps.len(), 3);
        let verify = plan.steps.last().expect("应追加验证步骤");
        assert_eq!(verify.id, VERIFY_STEP_ID);
        match &verify.execution {
            ExecStep::AgentTask { role, instruction, .. } => {
                assert_eq!(role.as_deref(), Some("reviewer"));
                assert!(instruction.contains("original goal: g"), "{instruction}");
            }
            other => panic!("验证步骤应为 agent_task，实际 {other:?}"),
        }
        // 无依赖边的旧计划保持顺序语义。
        assert!(plan.edges.is_empty());
    }

    #[test]
    fn append_verify_step_respects_node_budget() {
        let mut plan = plan_with_llm_steps(5, 0);

        assert!(!append_verify_step(&mut plan, 5));
        assert_eq!(plan.steps.len(), 5);
    }

    #[test]
    fn append_verify_step_is_idempotent() {
        let mut plan = plan_with_llm_steps(2, 1);

        assert!(append_verify_step(&mut plan, 5));
        assert!(!append_verify_step(&mut plan, 5));
        assert_eq!(plan.steps.len(), 3);
    }

    #[test]
    fn append_verify_step_links_terminal_steps_into_dag() {
        let mut plan = plan_with_llm_steps(3, 1);
        // 0 → 1，2 独立：两个终端都要连到验证步骤，否则验证会提前并发运行。
        plan.edges = vec![PlanEdge::new("step-0", "step-1")];

        assert!(append_verify_step(&mut plan, 5));

        let to_verify: Vec<&str> = plan
            .edges
            .iter()
            .filter(|edge| edge.to == VERIFY_STEP_ID)
            .map(|edge| edge.from.as_str())
            .collect();
        assert_eq!(to_verify, vec!["step-1", "step-2"]);
    }

    /// 旧 `plan_json` 没有 rationale 时必须能反序列化，字段为 `None`。
    #[test]
    fn legacy_plan_without_rationale_deserializes() {
        let json = serde_json::json!({
            "id": "plan-1",
            "session_id": "s1",
            "source": {"type": "dynamic", "goal": "g", "generated_by": "test"},
            "steps": [],
            "status": "pending",
            "created_at": "2026-01-01T00:00:00Z"
        });

        let plan: ExecutionPlan = serde_json::from_value(json).expect("deserialize");

        assert!(plan.rationale.is_none());
    }

    #[test]
    fn plan_run_mode_exposes_its_session_writes() {
        assert!(PlanRunMode::Autonomous.writes_session_mode());
        assert!(!PlanRunMode::Interactive.writes_session_mode());
        assert!(!PlanRunMode::Planned.writes_session_mode());

        assert!(!PlanRunMode::Interactive.writes_session_state());
        assert!(PlanRunMode::Autonomous.writes_session_state());
        assert!(PlanRunMode::Planned.writes_session_state());
    }
}
