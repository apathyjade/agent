use std::collections::HashMap;
use std::path::PathBuf;

use chrono::Utc;

use crate::orchestrator::plan_error::ExecutionError;
use crate::orchestrator::plan_types::*;
use crate::workflow::models::{StepDef, WorkflowDef};
use agent_core::util::truncate_chars;

const LABEL_PREVIEW_CHARS: usize = 40;

pub struct PipelineAdapter;

impl PipelineAdapter {
    pub fn convert(
        workflow: &WorkflowDef,
        session_id: &str,
        vars: &HashMap<String, String>,
    ) -> ExecutionPlan {
        let steps: Vec<PlanStep> = workflow
            .steps
            .iter()
            .map(|step| Self::convert_step(step, vars))
            .collect();

        ExecutionPlan {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            source: PlanSource::Static {
                workflow_name: workflow.name.clone(),
            },
            steps,
            status: PlanStatus::Pending,
            created_at: Utc::now().to_rfc3339(),
            finished_at: None,
            rationale: Some(format!("compiled from plan template '{}'", workflow.name)),
            edges: Vec::new(),
        }
    }

    fn convert_step(step: &StepDef, vars: &HashMap<String, String>) -> PlanStep {
        let (id, label, execution) = match step {
            StepDef::ToolCall {
                id,
                tool,
                params,
                retry,
                timeout_seconds,
                ..
            } => {
                let rendered_params = Self::render_params(params, vars, &HashMap::new());
                (
                    id.clone(),
                    format!("工具调用: {}", tool),
                    ExecStep::ToolCall {
                        tool: tool.clone(),
                        params: rendered_params,
                        retry: retry.as_ref().map(|r| RetryConfig {
                            max: r.max,
                            delay_seconds: r.delay_seconds,
                        }),
                        timeout_seconds: *timeout_seconds,
                    },
                )
            }
            StepDef::LlmCall {
                id,
                prompt,
                model_id,
                system_prompt,
                max_tokens,
                temperature,
                ..
            } => {
                let rendered =
                    WorkflowDef::render_template(prompt, &HashMap::new(), vars, &HashMap::new());
                (
                    id.clone(),
                    format!("LLM: {}..", truncate_chars(&rendered, LABEL_PREVIEW_CHARS)),
                    ExecStep::LlmCall {
                        prompt: rendered,
                        system_prompt: system_prompt.clone(),
                        model_id: model_id.clone(),
                        temperature: *temperature,
                        max_tokens: *max_tokens,
                    },
                )
            }
            StepDef::Condition {
                id,
                condition,
                on_false,
            } => {
                let rendered =
                    WorkflowDef::render_template(condition, &HashMap::new(), vars, &HashMap::new());
                (
                    id.clone(),
                    format!("条件: {}", truncate_chars(&rendered, LABEL_PREVIEW_CHARS)),
                    ExecStep::Condition {
                        expression: rendered,
                        on_true: BranchTarget::Continue,
                        on_false: if on_false == "end" {
                            BranchTarget::End
                        } else {
                            BranchTarget::Continue
                        },
                    },
                )
            }
        };

        PlanStep {
            id,
            label,
            execution,
            status: StepStatus::Pending,
            result: None,
            error: None,
            started_at: None,
            duration_ms: None,
            confidence: None,
            uncertain: false,
            prompt_appendix: None,
            workflow: None,
        }
    }

    pub fn load_by_name(name: &str) -> Result<WorkflowDef, ExecutionError> {
        let pipelines = Self::scan_dirs()?;
        for (_, wf) in pipelines {
            if wf.name == name {
                return Ok(wf);
            }
        }
        Err(ExecutionError::PlanNotFound(format!(
            "Workflow '{}' not found in any workflow directory",
            name
        )))
    }

    pub fn list_workflow_names() -> Result<Vec<String>, ExecutionError> {
        let pipelines = Self::scan_dirs()?;
        Ok(pipelines.into_iter().map(|(_, wf)| wf.name).collect())
    }

    fn scan_dirs() -> Result<Vec<(PathBuf, WorkflowDef)>, ExecutionError> {
        let dirs = crate::workflow::scanner::scan_workflow_files()
            .map_err(|e| ExecutionError::Internal(format!("Failed to scan workflows: {}", e)))?;
        Ok(dirs)
    }

    fn render_params(
        params: &HashMap<String, serde_json::Value>,
        vars: &HashMap<String, String>,
        secrets: &HashMap<String, String>,
    ) -> HashMap<String, serde_json::Value> {
        let mut result = HashMap::new();
        for (key, val) in params {
            let rendered = match val {
                serde_json::Value::String(s) => serde_json::Value::String(
                    WorkflowDef::render_template(s, &HashMap::new(), vars, secrets),
                ),
                other => other.clone(),
            };
            result.insert(key.clone(), rendered);
        }
        result
    }
}
