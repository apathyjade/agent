//! LLM 规划器：把自然语言目标拆解为可执行的 [`ExecutionPlan`]。
//!
//! 规划器只负责「目标 → 计划」；计划如何执行、如何落库由 `runtime` 负责。
//! 约束：规划器可见的工具目录必须与本次运行的策略一致，否则会生成
//! 运行时必然拒绝的 `tool_call` 步骤。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use tokio::sync::Mutex;

use crate::orchestrator::pipeline_adapter::PipelineAdapter;
use crate::orchestrator::plan_error::ExecutionError;
use crate::orchestrator::plan_types::*;
use crate::tools::registry::ToolRegistry;
use agent_core::llm_trace::TraceCtx;
use agent_core::util::truncate_chars;
use agent_llm::provider::ProviderRegistry;
use agent_llm::util::extract_json;

/// 规划器失败时回显的原始响应长度上限（按字符计）。
const RAW_RESPONSE_PREVIEW_CHARS: usize = 200;

/// LLM Planner — 将用户自然语言目标转为 ExecutionPlan
pub struct LlmPlanner {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
}

impl LlmPlanner {
    /// 用共享的 provider 与工具注册表构造规划器。
    pub fn new(providers: Arc<Mutex<ProviderRegistry>>, tools: Arc<Mutex<ToolRegistry>>) -> Self {
        Self { providers, tools }
    }

    /// 用默认策略生成执行计划（不限制工具、启用工具、无对话上下文）。
    pub async fn generate_plan(
        &self,
        goal: &str,
        session_id: &str,
        model_id: Option<&str>,
    ) -> Result<ExecutionPlan, ExecutionError> {
        self.generate_plan_with_policy(goal, session_id, model_id, None, true, None)
            .await
    }

    /// 在轮次工具策略约束下生成执行计划。
    ///
    /// `allowed_tools` 把工具目录收窄到白名单；空切片表示「不允许任何工具」。
    /// `tools_enabled == false` 时完全禁用工具。`context` 是调用方已截断的
    /// 近期对话片段，会拼接在目标之前。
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

    /// 同 [`Self::generate_plan_with_policy`]，并把规划调用的请求/响应原文
    /// 投递给留痕出口。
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

        // 计划理由必须可回溯：除原始响应外，再写一条只含 rationale 的留痕。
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

    /// 用命名计划模板（工作流 YAML）编译计划，不调用模型。
    ///
    /// 模板不存在时返回 `PlanNotFound`，调用方据此回落到 LLM 生成。
    pub fn plan_from_template(
        name: &str,
        session_id: &str,
        vars: &HashMap<String, String>,
    ) -> Result<ExecutionPlan, ExecutionError> {
        let workflow = PipelineAdapter::load_by_name(name)?;
        Ok(PipelineAdapter::convert(&workflow, session_id, vars))
    }

    /// 收集规划器可见的工具目录（在获取 provider 锁之前完成）。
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

    /// 解析模型并调用规划器，返回 `(模型 id, 原始响应)`。
    ///
    /// 拿到 provider 后立即释放注册表锁，避免 LLM 调用期间阻塞其他使用者。
    async fn call_planner(
        &self,
        model_id: Option<&str>,
        tool_lines: &[String],
        tools_enabled: bool,
        goal: &str,
        context: Option<&str>,
        trace: Option<&TraceCtx>,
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

        let planner_system = build_planner_prompt(tool_lines, tools_enabled);
        let user_message = build_planner_user_message(goal, context);

        let request = serde_json::json!({
            "kind": "plan",
            "system": planner_system,
            "user": user_message,
            "tools_enabled": tools_enabled,
            "tool_lines": tool_lines,
        });
        let started_at = Utc::now();
        let clock = Instant::now();

        let content = match provider.prompt(&planner_system, &user_message).await {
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

/// 从规划器响应中提取并解析 JSON 对象。
///
/// 响应可能被 ```json 代码块包裹，因此先走 [`extract_json`]；
/// 解析失败时回显响应前 200 个字符，便于定位模型输出问题。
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

/// 把 JSON 中的 `steps` 数组解析为 `PlanStep` 列表。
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
            intent_id: None,
            confidence: None,
            uncertain: false,
            scope: None,
            prompt_appendix: None,
            workflow: None,
        });
    }

    steps
}

/// 按 `type` 与 `params` 解析单个步骤的执行体。
///
/// 未知类型统一回落到 `AgentTask`，保证计划始终可执行。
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
                // 工具名为空时回落到 AgentTask，避免生成无法执行的步骤。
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

/// 构造一个使用默认参数的 agent 任务步骤。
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

/// 把完整工具列表收窄到规划器可见的工具。
///
/// 工具被禁用或白名单为空时返回空列表。
fn filter_allowed_tools(
    all: &[String],
    allowed_tools: Option<&[String]>,
    tools_enabled: bool,
) -> Vec<String> {
    if !tools_enabled {
        return Vec::new();
    }

    match allowed_tools {
        Some(allowed) => {
            let allowed: HashSet<&str> = allowed.iter().map(String::as_str).collect();
            all.iter()
                .filter(|name| allowed.contains(name.as_str()))
                .cloned()
                .collect()
        }
        None => all.to_vec(),
    }
}

/// 从规划器 JSON 顶层取依赖边；缺失或字段不全的边被忽略。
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

/// 从规划器 JSON 顶层取 `rationale`；缺失或空白视为没有理由。
fn parse_rationale(plan_value: &serde_json::Value) -> Option<String> {
    plan_value
        .get("rationale")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// 构造规划器的系统提示词。
///
/// `tool_lines` 是预渲染的工具目录条目（`- \`name\`: ...`）。工具被禁用或
/// 目录为空时，提示词会明确禁止生成 `tool_call` 步骤，而不是留空。
fn build_planner_prompt(tool_lines: &[String], tools_enabled: bool) -> String {
    let has_tools = tools_enabled && !tool_lines.is_empty();

    let catalog = if has_tools {
        format!("Available tools:\n{}", tool_lines.join("\n"))
    } else {
        "No tools are available for this plan. You MUST NOT produce any `tool_call` steps, \
         and `agent_task` steps must not call tools. Use only `llm_call`, `condition`, \
         or purely textual `agent_task` steps."
            .to_string()
    };

    let tool_guidelines = if has_tools {
        "2. Use tool_call steps for single tool operations (read file, search, etc.)\n\
         3. Use agent_task steps for multi-step reasoning that requires LLM + tools\n"
    } else {
        "2. Never use tool_call steps — no tools are available this turn\n\
         3. Use agent_task steps only for purely textual reasoning; they have no tools either\n"
    };

    // FR-5.4：规划器复用 Thinker 的 5 步推理骨架，先想清楚再输出 JSON。
    let cot_steps = crate::workers::thinker::COT_STEPS;

    format!(
        r#"You are a planning expert. Your job is to decompose a user's goal into a structured execution plan.

{}

## Output Format

Respond with a JSON object ONLY, no other text:

```json
{{
  "rationale": "Why this decomposition: what you split, why these roles, what you skipped",
  "steps": [
    {{
      "id": "step_1",
      "label": "Human-readable step description",
      "type": "tool_call | agent_task | llm_call | condition",
      "params": {{
        // type-specific parameters:
        // for tool_call: {{"tool": "tool_name", "params": {{...}}}}
        // for agent_task: {{"instruction": "what the agent should do", "role": "explorer"}}
        // for llm_call: {{"prompt": "prompt text"}}
        // for condition: {{"expression": "template expression"}}
      }}
    }}
  ],
  "edges": [
    // `to` depends on `from`. Only add edges for real dependencies; steps with
    // no incoming edge may run in parallel with other ready steps.
    {{"from": "step_1", "to": "step_2"}}
  ]
}}
```

## Roles

Every `agent_task` MUST carry a `params.role` from this list. The role decides the
executor's system prompt, tool boundary and round budget:

planner: decompose the goal; no file or shell access
explorer: locate code and read evidence (read/search/list); never modifies files
editor: change files (read/write/edit/move/delete); make the smallest diff
runner: execute commands (shell) and report exit codes faithfully
reviewer: review what was done (read/search/list); never modifies files
researcher: fetch external references and quote sources (fetch)

## Reasoning Checklist

Think through these phases internally before writing the JSON. Do not output them:

{cot_steps}

## Guidelines
1. Each step should be atomic and focused
{tool_guidelines}4. Use llm_call for pure text generation (no tools needed)
5. Use condition for branching logic
6. Keep the plan focused — minimum steps needed to achieve the goal
7. Label each step with a clear Chinese label describing what it does
8. Always fill the top-level `rationale` with the trade-offs behind this decomposition
9. Add `edges` for real dependencies only; independent read steps should have no edge
   between them so they can run in parallel"#,
        catalog
    )
}

/// 构造规划器的用户消息。
///
/// `context` 是调用方已截断的近期对话片段；本函数只负责把它渲染在目标之前。
fn build_planner_user_message(goal: &str, context: Option<&str>) -> String {
    match context {
        Some(context) if !context.trim().is_empty() => format!(
            "## Recent conversation\n{}\n\nGoal: {}\n\nGenerate a plan to accomplish this goal.",
            context, goal
        ),
        _ => format!("Goal: {}\n\nGenerate a plan to accomplish this goal.", goal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 回归测试：规划器返回非 JSON 的中文内容时，错误路径上的响应预览
    /// 不能 panic（按字节切片会切在多字节字符中间）。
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

    /// 回归测试：响应预览按字符（而非字节）截断，中文不会被切成半个字符。
    #[test]
    fn parse_planner_json_previews_by_characters_not_bytes() {
        let chinese = "规划器".repeat(200); // 600 字节 / 400 字符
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
    fn test_filter_allowed_tools_excludes_non_whitelisted() {
        let all = vec![
            "file_system".to_string(),
            "web_search".to_string(),
            "calculator".to_string(),
        ];
        let allowed = vec!["file_system".to_string()];

        let result = filter_allowed_tools(&all, Some(&allowed), true);

        assert_eq!(result, vec!["file_system".to_string()]);
        assert!(!result.contains(&"web_search".to_string()));
        assert!(!result.contains(&"calculator".to_string()));
    }

    #[test]
    fn test_filter_allowed_tools_empty_whitelist_yields_nothing() {
        let all = vec!["file_system".to_string()];
        let allowed: Vec<String> = Vec::new();

        assert!(filter_allowed_tools(&all, Some(&allowed), true).is_empty());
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
        let prompt = build_planner_prompt(&[], false);

        assert!(prompt.contains("No tools are available"));
        assert!(prompt.contains("MUST NOT produce any `tool_call` steps"));
        assert!(!prompt.contains("- `"));
    }

    #[test]
    fn test_prompt_with_empty_whitelist_forbids_tool_calls() {
        let prompt = build_planner_prompt(&[], true);

        assert!(prompt.contains("No tools are available"));
        assert!(prompt.contains("MUST NOT produce any `tool_call` steps"));
        assert!(!prompt.contains("- `"));
    }

    #[test]
    fn test_prompt_lists_only_given_tools() {
        let lines = vec![catalog_line("file_system")];

        let prompt = build_planner_prompt(&lines, true);

        assert!(prompt.contains("- `file_system`"));
        assert!(!prompt.contains("web_search"));
        assert!(!prompt.contains("No tools are available"));
    }

    #[test]
    fn test_context_precedes_goal() {
        let message = build_planner_user_message("do it", Some("user: earlier\nassistant: ok"));

        let context_pos = message.find("Recent conversation").unwrap();
        let goal_pos = message.find("Goal: do it").unwrap();
        assert!(context_pos < goal_pos);
    }

    #[test]
    fn test_no_context_keeps_goal_shape() {
        let message = build_planner_user_message("do it", None);

        assert!(message.starts_with("Goal: do it"));
        assert!(!message.contains("Recent conversation"));
    }

    #[test]
    fn test_blank_context_is_ignored() {
        let message = build_planner_user_message("do it", Some("   \n  "));

        assert!(!message.contains("Recent conversation"));
    }

    /// 规划器给出的角色名必须原样落到执行步骤上，执行器才能按角色注入约束。
    #[test]
    fn agent_task_keeps_the_planned_role() {
        let params = serde_json::json!({"instruction": "locate the parser", "role": "explorer"});

        let execution = parse_step_execution("agent_task", Some(&params), "定位解析器", "goal");

        match execution {
            ExecStep::AgentTask { role, .. } => assert_eq!(role.as_deref(), Some("explorer")),
            other => panic!("expected agent_task, got {other:?}"),
        }
    }

    /// 没有角色时保持 `None`，旧计划与不支持角色的调用方不受影响。
    #[test]
    fn agent_task_without_role_stays_unroled() {
        let params = serde_json::json!({"instruction": "do it"});

        let execution = parse_step_execution("agent_task", Some(&params), "做", "goal");

        match execution {
            ExecStep::AgentTask { role, .. } => assert!(role.is_none()),
            other => panic!("expected agent_task, got {other:?}"),
        }
    }

    /// 顶层 rationale 必须原样进入计划，供 trace 与前端展示。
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

    /// 缺失或空白 rationale 视为没有，不写一条空留痕。
    #[test]
    fn blank_rationale_is_none() {
        assert!(parse_rationale(&serde_json::json!({"steps": []})).is_none());
        assert!(parse_rationale(&serde_json::json!({"rationale": "   "})).is_none());
    }

    /// 依赖边按 from/to 解析，残缺或自环的边被丢弃。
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

    /// 没有 edges 字段时是空边，旧计划走顺序路径。
    #[test]
    fn missing_plan_edges_is_empty() {
        assert!(parse_plan_edges(&serde_json::json!({"steps": []})).is_empty());
    }

    /// FR-5.4：规划提示复用 Thinker 的 5 步推理骨架。
    #[test]
    fn planner_prompt_includes_thinker_cot() {
        let prompt = build_planner_prompt(&["- `read_file`: read".to_string()], true);

        assert!(prompt.contains("[STEP 1: Problem Analysis]"), "{prompt}");
        assert!(prompt.contains("[STEP 5: Execution Plan]"), "{prompt}");
        assert!(prompt.contains("Do not output them"), "{prompt}");
    }

    /// 规划提示必须显式要求 rationale，否则模型不会主动给。
    #[test]
    fn planner_prompt_requests_rationale() {
        let prompt = build_planner_prompt(&[], false);

        assert!(prompt.contains("\"rationale\""));
        assert!(prompt.contains("trade-offs"));
    }

    /// 模板名不存在时返回 `PlanNotFound`，调用方据此回落 LLM。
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
