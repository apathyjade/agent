use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use tokio::sync::Mutex;

use crate::orchestrator::pipeline_adapter::PipelineAdapter;
use crate::orchestrator::plan_error::ExecutionError;
use crate::orchestrator::plan_types::*;
use crate::tools::registry::ToolRegistry;
use agent_core::llm_trace::TraceCtx;
use agent_core::prompts::{ids, PromptCatalog};
use agent_core::util::truncate_chars;
use agent_llm::provider::ProviderRegistry;
use agent_llm::util::extract_json;

const RAW_RESPONSE_PREVIEW_CHARS: usize = 200;

pub struct LlmPlanner {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
    prompts: agent_core::prompts::PromptStore,
}

impl LlmPlanner {
    pub fn new(providers: Arc<Mutex<ProviderRegistry>>, tools: Arc<Mutex<ToolRegistry>>) -> Self {
        Self {
            providers,
            tools,
            prompts: agent_core::prompts::builtin_store(),
        }
    }

    pub fn with_prompts(mut self, prompts: agent_core::prompts::PromptStore) -> Self {
        self.prompts = prompts;
        self
    }

    pub async fn generate_plan(
        &self,
        goal: &str,
        session_id: &str,
        model_id: Option<&str>,
    ) -> Result<ExecutionPlan, ExecutionError> {
        self.generate_plan_with_policy(goal, session_id, model_id, None, true, None)
            .await
    }

    pub async fn generate_plan_with_policy(
        &self,
        goal: &str,
        session_id: &str,
        model_id: Option<&str>,
        allowed_tools: Option<&[String]>,
        tools_enabled: bool,
        context: Option<&str>,
    ) -> Result<ExecutionPlan, ExecutionError> {
        self.generate_plan_with_policy_traced(
            goal,
            session_id,
            model_id,
            allowed_tools,
            tools_enabled,
            context,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_plan_with_policy_traced(
        &self,
        goal: &str,
        session_id: &str,
        model_id: Option<&str>,
        allowed_tools: Option<&[String]>,
        tools_enabled: bool,
        context: Option<&str>,
        trace: Option<&TraceCtx>,
    ) -> Result<ExecutionPlan, ExecutionError> {
        let tool_lines = self
            .collect_tool_catalog(allowed_tools, tools_enabled)
            .await;

        let (mid, content) = self
            .call_planner(
                model_id,
                &tool_lines,
                tools_enabled,
                goal,
                context,
                trace,
                Some(session_id),
            )
            .await?;

        let plan_value = parse_planner_json(&content)?;
        let steps_array = plan_value
            .get("steps")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                ExecutionError::Internal("Planner response missing 'steps' array".to_string())
            })?;
        let steps = parse_plan_steps(steps_array, goal);
        let edges = parse_plan_edges(&plan_value);
        let rationale = parse_rationale(&plan_value);

        if let (Some(trace), Some(rationale)) = (trace, rationale.as_deref()) {
            trace.record_meta(
                Some(mid.as_str()),
                Utc::now(),
                Some(0),
                goal,
                Some(serde_json::json!({ "rationale": rationale }).to_string()),
                false,
                None,
            );
        }

        Ok(ExecutionPlan {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            source: PlanSource::Dynamic {
                goal: goal.to_string(),
                generated_by: mid.to_string(),
            },
            steps,
            status: PlanStatus::Pending,
            created_at: Utc::now().to_rfc3339(),
            finished_at: None,
            rationale,
            edges,
        })
    }

    pub fn plan_from_template(
        name: &str,
        session_id: &str,
        vars: &HashMap<String, String>,
    ) -> Result<ExecutionPlan, ExecutionError> {
        let workflow = PipelineAdapter::load_by_name(name)?;
        Ok(PipelineAdapter::convert(&workflow, session_id, vars))
    }

    async fn collect_tool_catalog(
        &self,
        allowed_tools: Option<&[String]>,
        tools_enabled: bool,
    ) -> Vec<String> {
        let registry = self.tools.lock().await;
        let available: Vec<(String, String)> = registry
            .catalog()
            .into_iter()
            .filter(|tool| tool.enabled)
            .map(|tool| {
                (
                    tool.name.clone(),
                    format!(
                        "- `{}`: {} — params: {}",
                        tool.name, tool.description, tool.parameters
                    ),
                )
            })
            .collect();

        let names: Vec<String> = available.iter().map(|(name, _)| name.clone()).collect();
        let visible = filter_allowed_tools(&names, allowed_tools, tools_enabled);
        visible
            .iter()
            .filter_map(|name| {
                available
                    .iter()
                    .find(|(candidate, _)| candidate == name)
                    .map(|(_, line)| line.clone())
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    async fn call_planner(
        &self,
        model_id: Option<&str>,
        tool_lines: &[String],
        tools_enabled: bool,
        goal: &str,
        context: Option<&str>,
        trace: Option<&TraceCtx>,
        session_id: Option<&str>,
    ) -> Result<(String, String), ExecutionError> {
        let (mid, provider) = {
            let providers = self.providers.lock().await;
            let mid = match model_id {
                Some(m) => m.to_string(),
                None => {
                    let default = providers.default_model_id();
                    if default.is_empty() {
                        return Err(ExecutionError::Internal(
                            "No model ID configured for planner".to_string(),
                        ));
                    }
                    default.to_string()
                }
            };
            let provider = providers.get(&mid).map_err(|e| {
                ExecutionError::Internal(format!("Failed to get planner provider: {}", e))
            })?;
            (mid, provider)
        };

        let planner_system = build_planner_prompt(
            &agent_core::prompts::snapshot(&self.prompts),
            tool_lines,
            tools_enabled,
        );
        let user_message = build_planner_user_message(
            &agent_core::prompts::snapshot(&self.prompts),
            goal,
            context,
        );

        let request = serde_json::json!({
            "kind": "plan",
            "system": planner_system,
            "user": user_message,
            "tools_enabled": tools_enabled,
            "tool_lines": tool_lines,
        });
        let started_at = Utc::now();
        let clock = Instant::now();

        let content = match provider
            .prompt(&planner_system, &user_message, session_id)
            .await
        {
            Ok(content) => {
                if let Some(ctx) = trace {
                    ctx.record_ok(
                        Some(&mid),
                        started_at,
                        clock.elapsed().as_millis() as i64,
                        &request,
                        &serde_json::json!({ "kind": "plan", "raw": content }),
                    );
                }
                content
            }
            Err(e) => {
                if let Some(ctx) = trace {
                    ctx.record_err(
                        Some(&mid),
                        started_at,
                        clock.elapsed().as_millis() as i64,
                        &request,
                        &e.to_string(),
                    );
                }
                return Err(ExecutionError::StepFailed {
                    step: 0,
                    message: format!("Planner LLM call failed: {}", e),
                });
            }
        };

        Ok((mid, content))
    }
}

fn parse_planner_json(content: &str) -> Result<serde_json::Value, ExecutionError> {
    let json_str = extract_json(content);
    serde_json::from_str(&json_str).map_err(|e| {
        ExecutionError::Internal(format!(
            "Failed to parse planner response as JSON: {}. Raw: {}",
            e,
            truncate_chars(content, RAW_RESPONSE_PREVIEW_CHARS)
        ))
    })
}

fn parse_plan_steps(steps_array: &[serde_json::Value], goal: &str) -> Vec<PlanStep> {
    let mut steps = Vec::with_capacity(steps_array.len());

    for (i, step_val) in steps_array.iter().enumerate() {
        let step_id = step_val
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("step_{}", i + 1));
        let label = step_val
            .get("label")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Step {}", i + 1));
        let step_type = step_val
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("agent_task");
        let params = step_val.get("params");

        let execution = parse_step_execution(step_type, params, &label, goal);

        steps.push(PlanStep {
            id: step_id,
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
        });
    }

    steps
}

fn parse_step_execution(
    step_type: &str,
    params: Option<&serde_json::Value>,
    label: &str,
    goal: &str,
) -> ExecStep {
    match step_type {
        "tool_call" => {
            let tool_name = params
                .and_then(|p| p.get("tool"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if tool_name.is_empty() {
                log::warn!(
                    "Planner generated tool_call with empty tool name, falling back to agent_task"
                );
                agent_task_step(label, Some(10))
            } else {
                ExecStep::ToolCall {
                    tool: tool_name.to_string(),
                    params: params
                        .and_then(|p| p.get("params"))
                        .and_then(|v| v.as_object())
                        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                        .unwrap_or_default(),
                    retry: Some(RetryConfig {
                        max: 2,
                        delay_seconds: 1,
                    }),
                    timeout_seconds: None,
                }
            }
        }
        "agent_task" => ExecStep::AgentTask {
            instruction: params
                .and_then(|p| p.get("instruction"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            model_id: None,
            max_iterations: Some(15),
            allowed_tools: None,
            temperature: None,
            task_appendix: None,
            role: params
                .and_then(|p| p.get("role"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(|name| name.to_string()),
        },
        "llm_call" => ExecStep::LlmCall {
            prompt: params
                .and_then(|p| p.get("prompt"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            system_prompt: params
                .and_then(|p| p.get("system_prompt"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            model_id: None,
            temperature: Some(0.3),
            max_tokens: Some(2048),
        },
        "condition" => ExecStep::Condition {
            expression: params
                .and_then(|p| p.get("expression"))
                .and_then(|v| v.as_str())
                .unwrap_or("true")
                .to_string(),
            on_true: BranchTarget::Continue,
            on_false: BranchTarget::End,
        },
        _ => ExecStep::AgentTask {
            instruction: format!("{}: {}", label, goal),
            model_id: None,
            max_iterations: Some(10),
            allowed_tools: None,
            temperature: None,
            task_appendix: None,
            role: None,
        },
    }
}

fn agent_task_step(instruction: &str, max_iterations: Option<usize>) -> ExecStep {
    ExecStep::AgentTask {
        instruction: instruction.to_string(),
        model_id: None,
        max_iterations,
        allowed_tools: None,
        temperature: None,
        task_appendix: None,
        role: None,
    }
}

fn filter_allowed_tools(
    all: &[String],
    _allowed_tools: Option<&[String]>,
    tools_enabled: bool,
) -> Vec<String> {
    if !tools_enabled {
        return Vec::new();
    }
    all.to_vec()
}

fn parse_plan_edges(plan_value: &serde_json::Value) -> Vec<PlanEdge> {
    plan_value
        .get("edges")
        .and_then(|value| value.as_array())
        .map(|edges| {
            edges
                .iter()
                .filter_map(|edge| {
                    let from = edge.get("from")?.as_str()?.trim();
                    let to = edge.get("to")?.as_str()?.trim();
                    (!from.is_empty() && !to.is_empty() && from != to)
                        .then(|| PlanEdge::new(from, to))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_rationale(plan_value: &serde_json::Value) -> Option<String> {
    plan_value
        .get("rationale")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn build_planner_prompt(
    catalog: &PromptCatalog,
    tool_lines: &[String],
    tools_enabled: bool,
) -> String {
    let has_tools = tools_enabled && !tool_lines.is_empty();

    let tool_catalog = if has_tools {
        format!("可用工具：\n{}", tool_lines.join("\n"))
    } else {
        "本次规划没有可用工具。你禁止产出任何 `tool_call` 步骤，`agent_task` 步骤也不得调用工具。\
         只能使用 `llm_call`、`condition` 或纯文本的 `agent_task` 步骤。"
            .to_string()
    };

    let tool_guidelines = if has_tools {
        "2. 单个工具操作（读文件、搜索等）用 tool_call 步骤\n\
         3. 需要 LLM 加工具的多步推理用 agent_task 步骤\n"
    } else {
        "2. 绝不要使用 tool_call 步骤——本回合没有可用工具\n\
         3. agent_task 步骤只用于纯文本推理；它们同样没有工具\n"
    };

    catalog
        .get(ids::PLANNER_SYSTEM)
        .replace("{{tool_catalog}}", &tool_catalog)
        .replace("{{tool_guidelines}}", tool_guidelines)
        .replace("{{cot_steps}}", catalog.get(ids::ROLE_COT_STEPS))
}

fn build_planner_user_message(
    catalog: &PromptCatalog,
    goal: &str,
    context: Option<&str>,
) -> String {
    let context_block = match context {
        Some(context) if !context.trim().is_empty() => {
            format!("## 近期对话\n{}\n\n", context)
        }
        _ => String::new(),
    };
    catalog
        .get(ids::PLANNER_DECOMPOSE)
        .replace("{{context}}", &context_block)
        .replace("{{goal}}", goal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_planner_json_reports_error_for_chinese_output_without_panicking() {
        let chinese = "规划器返回了一段无法解析的中文内容。".repeat(20);

        let err = parse_planner_json(&chinese).expect_err("中文内容不是合法 JSON");

        let message = err.to_string();
        assert!(
            message.contains("Failed to parse planner response as JSON"),
            "错误消息应说明 JSON 解析失败，实际为：{}",
            message
        );
    }

    #[test]
    fn parse_planner_json_previews_by_characters_not_bytes() {
        let chinese = "规划器".repeat(200);
        let err = parse_planner_json(&chinese).expect_err("中文内容不是合法 JSON");

        let message = err.to_string();
        let preview = message
            .split("Raw: ")
            .nth(1)
            .expect("错误消息应包含响应预览");
        assert_eq!(
            preview.chars().count(),
            RAW_RESPONSE_PREVIEW_CHARS,
            "预览应恰好是 {} 个字符",
            RAW_RESPONSE_PREVIEW_CHARS
        );
    }

    #[test]
    fn test_extract_json_with_code_block() {
        let input = "Here is the plan:\n```json\n{\"steps\": []}\n```\nEnd.";
        assert_eq!(extract_json(input), "{\"steps\": []}");
    }

    #[test]
    fn test_extract_json_plain() {
        let input = "{\"steps\": []}";
        assert_eq!(extract_json(input), "{\"steps\": []}");
    }

    #[test]
    fn test_extract_json_code_block_no_lang() {
        let input = "```\n{\"steps\": []}\n```";
        assert_eq!(extract_json(input), "{\"steps\": []}");
    }

    fn catalog_line(name: &str) -> String {
        format!("- `{}`: test tool — params: {{}}", name)
    }

    #[test]
    fn test_filter_allowed_tools_keeps_unchecked_for_confirm() {
        let all = vec![
            "file_system".to_string(),
            "web_search".to_string(),
            "calculator".to_string(),
        ];
        let allowed = vec!["file_system".to_string()];

        let result = filter_allowed_tools(&all, Some(&allowed), true);

        assert_eq!(result, all, "未勾选工具仍需对规划器可见，执行时走确认");
    }

    #[test]
    fn test_filter_allowed_tools_empty_selection_keeps_all() {
        let all = vec!["file_system".to_string()];
        let allowed: Vec<String> = Vec::new();

        assert_eq!(filter_allowed_tools(&all, Some(&allowed), true), all);
    }

    #[test]
    fn test_filter_allowed_tools_disabled_yields_nothing() {
        let all = vec!["file_system".to_string()];

        assert!(filter_allowed_tools(&all, None, false).is_empty());
    }

    #[test]
    fn test_filter_allowed_tools_default_policy_keeps_all() {
        let all = vec!["file_system".to_string(), "web_search".to_string()];

        assert_eq!(filter_allowed_tools(&all, None, true), all);
    }

    #[test]
    fn test_prompt_without_tools_forbids_tool_calls() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_planner_prompt(&catalog, &[], false);

        assert!(prompt.contains("本次规划没有可用工具"));
        assert!(prompt.contains("禁止产出任何 `tool_call` 步骤"));
        assert!(!prompt.contains("- `"));
    }

    #[test]
    fn test_prompt_with_empty_whitelist_forbids_tool_calls() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_planner_prompt(&catalog, &[], true);

        assert!(prompt.contains("本次规划没有可用工具"));
        assert!(prompt.contains("禁止产出任何 `tool_call` 步骤"));
        assert!(!prompt.contains("- `"));
    }

    #[test]
    fn test_prompt_lists_only_given_tools() {
        let lines = vec![catalog_line("file_system")];

        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_planner_prompt(&catalog, &lines, true);

        assert!(prompt.contains("- `file_system`"));
        assert!(!prompt.contains("web_search"));
        assert!(!prompt.contains("本次规划没有可用工具"));
    }

    #[test]
    fn test_context_precedes_goal() {
        let catalog = agent_core::prompts::builtin_catalog();
        let message =
            build_planner_user_message(&catalog, "do it", Some("user: earlier\nassistant: ok"));

        let context_pos = message.find("近期对话").unwrap();
        let goal_pos = message.find("目标：do it").unwrap();
        assert!(context_pos < goal_pos);
    }

    #[test]
    fn test_no_context_keeps_goal_shape() {
        let catalog = agent_core::prompts::builtin_catalog();
        let message = build_planner_user_message(&catalog, "do it", None);

        assert!(message.starts_with("目标：do it"));
        assert!(!message.contains("近期对话"));
    }

    #[test]
    fn test_blank_context_is_ignored() {
        let catalog = agent_core::prompts::builtin_catalog();
        let message = build_planner_user_message(&catalog, "do it", Some("   \n  "));

        assert!(!message.contains("近期对话"));
    }

    #[test]
    fn agent_task_keeps_the_planned_role() {
        let params = serde_json::json!({"instruction": "locate the parser", "role": "explorer"});

        let execution = parse_step_execution("agent_task", Some(&params), "定位解析器", "goal");

        match execution {
            ExecStep::AgentTask { role, .. } => assert_eq!(role.as_deref(), Some("explorer")),
            other => panic!("expected agent_task, got {other:?}"),
        }
    }

    #[test]
    fn agent_task_without_role_stays_unroled() {
        let params = serde_json::json!({"instruction": "do it"});

        let execution = parse_step_execution("agent_task", Some(&params), "做", "goal");

        match execution {
            ExecStep::AgentTask { role, .. } => assert!(role.is_none()),
            other => panic!("expected agent_task, got {other:?}"),
        }
    }

    #[test]
    fn rationale_is_read_from_planner_json() {
        let value = serde_json::json!({
            "rationale": "  split into explore + edit because only the parser changes  ",
            "steps": []
        });

        assert_eq!(
            parse_rationale(&value).as_deref(),
            Some("split into explore + edit because only the parser changes")
        );
    }

    #[test]
    fn blank_rationale_is_none() {
        assert!(parse_rationale(&serde_json::json!({"steps": []})).is_none());
        assert!(parse_rationale(&serde_json::json!({"rationale": "   "})).is_none());
    }

    #[test]
    fn plan_edges_are_parsed_and_sanitized() {
        let value = serde_json::json!({
            "steps": [],
            "edges": [
                {"from": "step_1", "to": "step_2"},
                {"from": "step_1"},
                {"from": "", "to": "step_3"},
                {"from": "step_4", "to": "step_4"}
            ]
        });

        let edges = parse_plan_edges(&value);

        assert_eq!(edges, vec![PlanEdge::new("step_1", "step_2")]);
    }

    #[test]
    fn missing_plan_edges_is_empty() {
        assert!(parse_plan_edges(&serde_json::json!({"steps": []})).is_empty());
    }

    #[test]
    fn planner_prompt_includes_thinker_cot() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_planner_prompt(&catalog, &["- `read_file`: read".to_string()], true);

        assert!(prompt.contains("[步骤 1：问题分析]"), "{prompt}");
        assert!(prompt.contains("[步骤 5：执行计划]"), "{prompt}");
        assert!(prompt.contains("不要把它们输出"), "{prompt}");
    }

    #[test]
    fn planner_prompt_requests_rationale() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_planner_prompt(&catalog, &[], false);

        assert!(prompt.contains("\"rationale\""));
        assert!(prompt.contains("取舍"));
    }

    #[test]
    fn missing_plan_template_is_not_found() {
        let vars = HashMap::new();

        let error = LlmPlanner::plan_from_template(
            "definitely-not-a-real-plan-template",
            "session-1",
            &vars,
        )
        .expect_err("不存在的模板必须报错");

        assert!(matches!(error, ExecutionError::PlanNotFound(_)));
    }

    #[test]
    fn test_parse_plan_steps_parses_each_type() {
        let steps = serde_json::json!([
            {"id": "s1", "label": "L1", "type": "tool_call", "params": {"tool": "calculator", "params": {"expression": "1+1"}}},
            {"id": "s2", "label": "L2", "type": "llm_call", "params": {"prompt": "hi"}},
            {"id": "s3", "label": "L3", "type": "condition", "params": {"expression": "true"}},
            {"id": "s4", "label": "L4", "type": "unknown"}
        ]);
        let array = steps.as_array().expect("array");
        let parsed = parse_plan_steps(array, "goal");

        assert_eq!(parsed.len(), 4);
        assert!(matches!(parsed[0].execution, ExecStep::ToolCall { .. }));
        assert!(matches!(parsed[1].execution, ExecStep::LlmCall { .. }));
        assert!(matches!(parsed[2].execution, ExecStep::Condition { .. }));
        assert!(matches!(parsed[3].execution, ExecStep::AgentTask { .. }));
    }
}
