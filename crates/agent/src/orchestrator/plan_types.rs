use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::orchestrator::plan_error::ExecutionError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum SessionMode {
    #[default]
    Chat,
    Autonomous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanRunMode {
    Autonomous,
    Interactive,
    Planned,
}

impl PlanRunMode {
    pub fn writes_session_mode(self) -> bool {
        matches!(self, PlanRunMode::Autonomous)
    }

    pub fn writes_session_state(self) -> bool {
        !matches!(self, PlanRunMode::Interactive)
    }
}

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
        #[serde(default, rename = "task_appendix", alias = "system_prompt_appendix")]
        task_appendix: Option<String>,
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

pub fn exec_step_type_name(step: &ExecStep) -> &'static str {
    match step {
        ExecStep::AgentTask { .. } => "agent_task",
        ExecStep::LlmCall { .. } => "llm_call",
        ExecStep::ToolCall { .. } => "tool_call",
        ExecStep::Condition { .. } => "condition",
        ExecStep::Pipeline { .. } => "pipeline",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlanSource {
    Dynamic { goal: String, generated_by: String },
    Static { workflow_name: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanEdge {
    pub from: String,
    pub to: String,
}

impl PlanEdge {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
        }
    }
}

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
    #[serde(default)]
    pub rationale: Option<String>,
    #[serde(default)]
    pub edges: Vec<PlanEdge>,
}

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

pub const VERIFY_STEP_ID: &str = "step_verify";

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
        confidence: None,
        uncertain: false,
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
    #[serde(default)]
    pub confidence: Option<f32>,
    #[serde(default)]
    pub uncertain: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_appendix: Option<String>,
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

#[derive(Debug, Clone)]
pub struct CompletedStep {
    pub index: usize,
    pub id: String,
    pub label: String,
    pub result: Value,
}

#[derive(Debug, Clone, Default)]
pub struct PlanOutcome {
    pub plan_id: String,
    pub session_id: String,
    pub completed: Vec<CompletedStep>,
}

impl PlanOutcome {
    pub fn combined_result(&self) -> Option<String> {
        combine_step_results(&self.completed)
    }
}

#[derive(Debug, Clone)]
pub struct PlanFailure {
    pub completed: Vec<CompletedStep>,
    pub failed_step: String,
    pub message: String,
}

impl PlanFailure {
    pub fn combined_result(&self) -> Option<String> {
        combine_step_results(&self.completed)
    }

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

pub use agent_protocol::events::ExecutionLogEntry;

pub struct ExecutionHandle {
    pub cancel_flag: Arc<AtomicBool>,
    pub pause_flag: Arc<AtomicBool>,
    pub session_id: String,
    pub plan_id: String,
}

impl ExecutionHandle {
    pub fn new(session_id: String, plan_id: String) -> Self {
        Self {
            cancel_flag: Arc::new(AtomicBool::new(false)),
            pause_flag: Arc::new(AtomicBool::new(false)),
            session_id,
            plan_id,
        }
    }

    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.pause_flag.store(true, Ordering::Relaxed);
    }

    pub fn resume(&self) {
        self.pause_flag.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(step.confidence.is_none());
        assert!(!step.uncertain);

        match step.execution {
            ExecStep::AgentTask { task_appendix, .. } => assert!(task_appendix.is_none()),
            other => panic!("expected agent task, got {other:?}"),
        }
    }

    #[test]
    fn plan_step_round_trips_plan_metadata() {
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
            confidence: Some(0.82),
            uncertain: true,
            prompt_appendix: Some("补充提示".to_string()),
            workflow: Some("tool_execute".to_string()),
        };

        let json = serde_json::to_string(&step).expect("serialize");
        let restored: PlanStep = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(restored.confidence, Some(0.82));
        assert!(restored.uncertain);
        assert_eq!(restored.prompt_appendix.as_deref(), Some("补充提示"));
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
                    confidence: None,
                    uncertain: false,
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
        let error = budget
            .check(&plan_with_llm_steps(6, 1))
            .expect_err("超节点必须拒绝");
        assert!(error.contains("steps"), "{error}");
    }

    #[test]
    fn budget_rejects_too_many_llm_steps() {
        let budget = PlanBudget {
            max_nodes: 10,
            max_replans: 1,
            max_llm_calls: Some(2),
        };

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
            ExecStep::AgentTask {
                role, instruction, ..
            } => {
                assert_eq!(role.as_deref(), Some("reviewer"));
                assert!(instruction.contains("original goal: g"), "{instruction}");
            }
            other => panic!("验证步骤应为 agent_task，实际 {other:?}"),
        }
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
