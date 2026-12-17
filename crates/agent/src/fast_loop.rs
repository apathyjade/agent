//! 工具循环：把消息交给 LLM，执行其请求的工具调用，直到得到最终回答。
//!
//! 同时提供非流式与流式两个入口；流式入口会把文本增量、工具调用与工具结果
//! 封装成 [`StreamEvent`] 推给上层。

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

use futures::StreamExt;
use rig::agent::MultiTurnStreamItem;
use rig::completion::Message;

use crate::tools::registry::ToolRegistry;
use agent_core::error::Result;
use agent_core::llm_trace::TraceCtx;
use agent_llm::provider::{is_max_turns_error, ProviderRegistry, ToolRuntime, TurnOutcome};

// ================================================================
// IPC 类型 —— 结构保持不变以兼容 Tauri 前端。
// ================================================================

/// 工具循环向上层推送的流式事件。
#[derive(Clone, Serialize, Deserialize)]
pub enum StreamEvent {
    /// 文本增量。
    Content(String),
    /// 模型发起了一次工具调用。
    ToolCall(ToolCallInfo),
    /// 工具调用返回了结果。
    ToolResult(ToolResultInfo),
    /// 流式错误：上层应把它展示为失败，而不是当普通文本追加。
    Error(String),
    /// 工具循环触达最大回合上限（段结束，可由上层续跑）。
    TurnLimitReached,
    /// 流结束。
    Done,
}

/// 一段工具循环的结束原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentEnd {
    /// 模型正常结束本段。
    Completed,
    /// 触达工具循环最大回合上限。
    HitTurnLimit,
    /// 硬错误（provider、取消等）。
    Failed(String),
}

/// 一段工具循环的结果：输出文本 + 结束原因。
#[derive(Debug, Clone)]
pub struct SegmentResult {
    /// 本段累积的最终文本。
    pub output: String,
    /// 本段结束原因。
    pub end: SegmentEnd,
}

/// 把工具循环错误文本归类为段结束原因。
fn classify_loop_error(message: &str) -> SegmentEnd {
    if is_max_turns_error(message) {
        SegmentEnd::HitTurnLimit
    } else {
        SegmentEnd::Failed(message.to_string())
    }
}

/// 一次工具调用的标识信息。
#[derive(Clone, Serialize, Deserialize)]
pub struct ToolCallInfo {
    /// 工具调用 id。
    pub id: String,
    /// 工具名称。
    pub name: String,
    /// 模型给出的参数（用于前端展示与落库）。
    pub arguments: serde_json::Value,
}

/// 一次工具调用的返回结果。
#[derive(Clone, Serialize, Deserialize)]
pub struct ToolResultInfo {
    /// 对应的工具调用 id。
    pub call_id: String,
    /// 工具名称。
    pub name: String,
    /// 工具返回的文本内容。
    pub result: String,
    /// 工具是否执行失败。
    ///
    /// 直接透传 Rig 的 `ToolResult::is_error`。此前该字段被丢弃，
    /// 上层只能靠匹配没有生产者的字符串前缀来判断失败，导致工具失败
    /// 永远被当作成功上报给前端。
    pub is_error: bool,
}

/// 连续工具失败计数器：任一次成功即清零，驱动 fast→deep 升级阀。
///
/// 只负责计数与「刚好达到阈值」判定，升级动作由调用方决定。
#[derive(Debug, Clone, Copy)]
pub struct ToolFailureStreak {
    threshold: usize,
    current: usize,
}

impl ToolFailureStreak {
    /// `threshold == 0` 表示禁用升级，`record` 永远返回 `false`。
    pub fn new(threshold: usize) -> Self {
        Self {
            threshold,
            current: 0,
        }
    }

    /// 记录一次工具结果，返回是否「刚好」达到升级阈值。
    ///
    /// 只有连续失败才累加；一旦出现成功立即清零。
    pub fn record(&mut self, is_error: bool) -> bool {
        if is_error {
            self.current += 1;
        } else {
            self.current = 0;
        }
        self.threshold > 0 && self.current == self.threshold
    }

    /// 当前连续失败次数。
    pub fn count(&self) -> usize {
        self.current
    }
}


/// 把对话历史序列化成留痕里的 JSON；序列化失败时退化为空数组。
fn history_json(history: &[Message]) -> serde_json::Value {
    serde_json::to_value(history).unwrap_or(serde_json::Value::Null)
}

/// 结束当前轮次：投递一条重建记录，并把该轮追加进后续轮次的历史。
///
/// 空轮次（没有文本、没有工具调用、没有结果）直接跳过。
#[allow(clippy::too_many_arguments)]
fn flush_round(
    trace: Option<&TraceCtx>,
    model_id: &str,
    preamble: &str,
    prompt: &str,
    history: &[Message],
    transcript: &mut Vec<serde_json::Value>,
    round: &mut usize,
    text: &mut String,
    calls: &mut Vec<serde_json::Value>,
    results: &mut Vec<serde_json::Value>,
) {
    if text.is_empty() && calls.is_empty() && results.is_empty() {
        return;
    }
    let index = *round + 1;
    let request = serde_json::json!({
        "kind": "execute",
        "reconstructed": true,
        "round": index,
        "system": preamble,
        "user": prompt,
        "history": history_json(history),
        "prior_rounds": transcript,
    });
    let response = serde_json::json!({
        "kind": "execute",
        "reconstructed": true,
        "round": index,
        "assistant": text,
        "tool_calls": calls,
        "tool_results": results,
    });

    if let Some(ctx) = trace {
        ctx.record_round(index, Some(model_id), chrono::Utc::now(), &request, &response);
    }

    transcript.push(serde_json::json!({
        "round": index,
        "assistant": text,
        "tool_calls": calls,
        "tool_results": results,
    }));
    *round = index;
    text.clear();
    calls.clear();
    results.clear();
}

// ================================================================
// ToolLoop —— 内部使用 ProviderBox 的简化 agent 循环。
//
// 直接调用 ProviderBox::prompt() / chat() / prompt_with_tools()。
// 旧的 AgentLoop 及其依赖的 ChatRequest/ChatResponse 已一并移除。
// ================================================================

/// 简化版 agent 循环：在单次或多次迭代中驱动模型与工具。
pub struct ToolLoop {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
    max_iterations: usize,
    /// 本轮工作区根目录；`None` 时文件工具与 shell 使用进程 CWD。
    workspace: Option<std::path::PathBuf>,
    /// 原文留痕出口；`None` 时不记录（测试与后台内部调用）。
    trace: Option<TraceCtx>,
    /// 本回合所属会话 id；绑定后才会暴露 `subagent` 工具。
    session_id: Option<String>,
    /// 本回合的运行级权限策略；`None` 时沿用全局审批名单。
    policy: Option<crate::tools::policy::RunPolicy>,
    /// 本回合允许启动的子代理 `(id, description)`；`None` 表示不暴露该工具。
    subagent_agents: Option<Vec<(String, String)>>,
    /// 本回合的任务工具（`todo_write`）；`None` 表示不暴露。
    task_extras: Option<Vec<crate::tools::convert::ToolEntry>>,
}

impl ToolLoop {
    /// 用共享的 provider 与工具注册表构造循环，默认最多 10 轮。
    pub fn new(providers: Arc<Mutex<ProviderRegistry>>, tools: Arc<Mutex<ToolRegistry>>) -> Self {
        Self {
            providers,
            tools,
            max_iterations: 10,
            workspace: None,
            trace: None,
            session_id: None,
            policy: None,
            subagent_agents: None,
            task_extras: None,
        }
    }

    /// 绑定原文留痕出口：每次工具轮次都会投递一条重建记录。
    pub fn with_trace(mut self, trace: Option<TraceCtx>) -> Self {
        self.trace = trace;
        self
    }

    /// 设置最大迭代轮数（至少 1 轮）。
    pub fn with_max_iterations(mut self, max_iterations: usize) -> Self {
        self.max_iterations = max_iterations;
        self
    }

    /// 绑定工作区根目录：内置文件工具与 shell 以它为相对路径基准。
    pub fn with_workspace(mut self, workspace: Option<std::path::PathBuf>) -> Self {
        self.workspace = workspace;
        self
    }

    /// 绑定本回合的会话 id：只有绑定时才会向模型暴露 `subagent` 工具。
    pub fn with_session_id(mut self, session_id: Option<String>) -> Self {
        self.session_id = session_id;
        self
    }

    /// 绑定本回合的运行级权限策略。
    pub fn with_policy(mut self, policy: Option<crate::tools::policy::RunPolicy>) -> Self {
        self.policy = policy;
        self
    }

    /// 绑定本回合可启动的子代理列表（已按权限收窄）。
    pub fn with_subagent_agents(mut self, agents: Option<Vec<(String, String)>>) -> Self {
        self.subagent_agents = agents;
        self
    }

    /// 绑定本回合的任务工具条目（已按任务模式收窄）。
    pub fn with_task_extras(
        mut self,
        extras: Option<Vec<crate::tools::convert::ToolEntry>>,
    ) -> Self {
        self.task_extras = extras;
        self
    }

    /// 按会话、策略与临时工具组装本轮的工具集合。
    async fn build_runtime(
        &self,
        tools_enabled: bool,
        allowed_tools: Option<&[String]>,
    ) -> ToolRuntime {
        if !tools_enabled {
            return ToolRuntime::empty();
        }
        let registry = self.tools.lock().await;
        let mut extras = Vec::new();
        if let (Some(parent), Some(agents)) = (&self.session_id, &self.subagent_agents) {
            if let Some(entry) = registry.subagent_entry(parent, agents.clone()) {
                extras.push(entry);
            }
        }
        if let Some(entries) = &self.task_extras {
            extras.extend(entries.iter().cloned());
        }
        match &self.policy {
            Some(policy) => registry.tool_runtime_with_policy_extras(
                allowed_tools,
                self.workspace.as_deref(),
                policy,
                extras,
                self.session_id.as_deref(),
            ),
            None => registry.tool_runtime_with_extras(
                allowed_tools,
                self.workspace.as_deref(),
                extras,
                self.session_id.as_deref(),
            ),
        }
    }

    /// 非流式运行。
    ///
    /// 接收调用方已构造好的 `Vec<Message>`，拆出系统提示词与最后一条用户消息，
    /// 再交给 ProviderBox。启用工具时走 Rig 的 agent 工具循环
    /// （`prompt_with_tools` / `chat_with_tools`）。
    pub async fn run(
        &self,
        model_id: &str,
        messages: Vec<Message>,
        tools_enabled: bool,
        allowed_tools: Option<Vec<String>>,
    ) -> Result<TurnOutcome> {
        let provider = {
            let registry = self.providers.lock().await;
            registry.get(model_id)?
        };

        let (preamble, prompt, history) = extract_chat_params(messages);
        let tools = self.build_runtime(tools_enabled, allowed_tools.as_deref()).await;
        let max_turns = self.max_iterations.max(1);

        // 非流式入口拿不到逐轮事件，只能记一条整体调用（标注非重建）。
        let request = serde_json::json!({
            "kind": "execute",
            "mode": "non_streaming",
            "reconstructed": false,
            "system": preamble,
            "user": prompt,
            "history": history_json(&history),
            "tools_enabled": tools_enabled,
            "allowed_tools": allowed_tools,
        });
        let started_at = chrono::Utc::now();
        let clock = std::time::Instant::now();

        let outcome = if history.is_empty() {
            provider
                .prompt_with_tools(
                    &preamble,
                    &prompt,
                    tools,
                    max_turns,
                    self.session_id.as_deref(),
                )
                .await
        } else {
            provider
                .chat_with_tools(
                    &preamble,
                    &prompt,
                    &history,
                    tools,
                    max_turns,
                    self.session_id.as_deref(),
                )
                .await
        };

        if let Some(ctx) = self.trace.as_ref() {
            match &outcome {
                Ok(result) => ctx.record_ok(
                    Some(model_id),
                    started_at,
                    clock.elapsed().as_millis() as i64,
                    &request,
                    &serde_json::json!({ "kind": "execute", "output": result.output }),
                ),
                Err(error) => ctx.record_err(
                    Some(model_id),
                    started_at,
                    clock.elapsed().as_millis() as i64,
                    &request,
                    &error.to_string(),
                ),
            }
        }

        outcome
    }

    /// 非流式运行一段，并把 max turns 错误结构化为 [`SegmentEnd::HitTurnLimit`]。
    ///
    /// 与 [`Self::run`] 的唯一区别是错误不再向上抛出，而是归类为段结束原因，
    /// 供上层执行器决定续跑、验收或失败。
    pub async fn run_segment(
        &self,
        model_id: &str,
        messages: Vec<Message>,
        tools_enabled: bool,
        allowed_tools: Option<Vec<String>>,
    ) -> SegmentResult {
        match self
            .run(model_id, messages, tools_enabled, allowed_tools)
            .await
        {
            Ok(outcome) => SegmentResult {
                output: outcome.output,
                end: SegmentEnd::Completed,
            },
            Err(error) => SegmentResult {
                output: String::new(),
                end: classify_loop_error(&error.to_string()),
            },
        }
    }

    /// 流式运行，支持工具调用。
    ///
    /// 消费 Rig 的 agent 流，并通过返回通道把文本增量、工具调用、工具结果
    /// 与最终响应以 [`StreamEvent`] 的形式转发给调用方。
    pub async fn run_stream(
        &self,
        model_id: &str,
        messages: Vec<Message>,
        tools_enabled: bool,
        allowed_tools: Option<Vec<String>>,
        skill_appendix: Option<String>,
    ) -> Result<mpsc::Receiver<StreamEvent>> {
        let (tx, rx) = mpsc::channel(32);

        let provider = {
            let registry = self.providers.lock().await;
            registry.get(model_id)?
        };
        let (preamble, prompt, history) = extract_chat_params(messages);
        let preamble = merge_preamble(preamble, skill_appendix.as_deref());
        let tools = self.build_runtime(tools_enabled, allowed_tools.as_deref()).await;
        let max_turns = self.max_iterations.max(1);
        let trace = self.trace.clone();
        // 后台任务要求 `'static`：模型 id 与会话 id 先转成自有字符串。
        let model_id = model_id.to_string();
        let session_id = self.session_id.clone();

        tokio::spawn(async move {
            let mut stream = match provider
                .stream_with_tools(
                    &preamble,
                    &prompt,
                    &history,
                    tools,
                    max_turns,
                    session_id.as_deref(),
                )
                .await
            {
                Ok(stream) => stream,
                Err(e) => {
                    if let Some(ctx) = trace.as_ref() {
                        ctx.record_err(
                            Some(&model_id),
                            chrono::Utc::now(),
                            0,
                            &serde_json::json!({
                                "kind": "execute",
                                "system": preamble,
                                "user": prompt,
                                "history": history_json(&history),
                                "reconstructed": false,
                            }),
                            &e.to_string(),
                        );
                    }
                    let message = e.to_string();
                    if is_max_turns_error(&message) {
                        let _ = tx.send(StreamEvent::TurnLimitReached).await;
                    } else {
                        let _ = tx.send(StreamEvent::Error(message)).await;
                    }
                    let _ = tx.send(StreamEvent::Done).await;
                    return;
                }
            };

            // 逐轮重建：Rig 把内部多轮工具往返封装起来，拿不到原始字节，
            // 因此按「文本增量 / 工具调用 / 工具结果」重组每一轮的请求与响应。
            let mut transcript: Vec<serde_json::Value> = Vec::new();
            let mut round = 0usize;
            let mut text = String::new();
            let mut calls: Vec<serde_json::Value> = Vec::new();
            let mut results: Vec<serde_json::Value> = Vec::new();

            while let Some(item) = stream.next().await {
                let item = match item {
                    Ok(item) => item,
                    Err(e) => {
                        let message = e.to_string();
                        if is_max_turns_error(&message) {
                            let _ = tx.send(StreamEvent::TurnLimitReached).await;
                        } else {
                            let _ = tx.send(StreamEvent::Error(message)).await;
                        }
                        break;
                    }
                };

                match item {
                    MultiTurnStreamItem::FinalResponse(_) => {
                        // 文本已经通过增量发过；这里只结束流，避免最终回答重复。
                        break;
                    }
                    MultiTurnStreamItem::StreamAssistantItem(rig::streaming::Item::Event(
                        rig::streaming::StreamEvent::Text { text: delta, .. },
                    )) => {
                        // 上一轮的工具结果已回灌，新的文本意味着进入下一轮。
                        if !results.is_empty() {
                            flush_round(
                                trace.as_ref(),
                                &model_id,
                                &preamble,
                                &prompt,
                                &history,
                                &mut transcript,
                                &mut round,
                                &mut text,
                                &mut calls,
                                &mut results,
                            );
                        }
                        text.push_str(&delta);
                        let _ = tx.send(StreamEvent::Content(delta)).await;
                    }
                    MultiTurnStreamItem::StreamAssistantItem(rig::streaming::Item::Unknown(_)) => {}
                    MultiTurnStreamItem::ToolCall { tool_call } => {
                        if !results.is_empty() {
                            flush_round(
                                trace.as_ref(),
                                &model_id,
                                &preamble,
                                &prompt,
                                &history,
                                &mut transcript,
                                &mut round,
                                &mut text,
                                &mut calls,
                                &mut results,
                            );
                        }
                        let arguments = tool_call.function.arguments_value();
                        calls.push(serde_json::json!({
                            "id": tool_call.id.to_string(),
                            "name": tool_call.function.name.to_string(),
                            "arguments": arguments,
                        }));
                        let _ = tx
                            .send(StreamEvent::ToolCall(ToolCallInfo {
                                id: tool_call.id.to_string(),
                                name: tool_call.function.name.to_string(),
                                arguments,
                            }))
                            .await;
                    }
                    MultiTurnStreamItem::ToolResult { tool_result } => {
                        let result = tool_result
                            .content
                            .iter()
                            .filter_map(|c| c.as_text())
                            .collect::<Vec<&str>>()
                            .join("\n");
                        results.push(serde_json::json!({
                            "call_id": tool_result.call.to_string(),
                            "name": tool_result.name.to_string(),
                            "result": result,
                            "is_error": tool_result.is_error,
                        }));
                        let _ = tx
                            .send(StreamEvent::ToolResult(ToolResultInfo {
                                call_id: tool_result.call.to_string(),
                                name: tool_result.name.to_string(),
                                result,
                                is_error: tool_result.is_error,
                            }))
                            .await;
                    }
                    _ => {}
                }
            }

            // 收尾：把最后一轮（没有后续工具结果的那一轮）也落一条。
            flush_round(
                trace.as_ref(),
                &model_id,
                &preamble,
                &prompt,
                &history,
                &mut transcript,
                &mut round,
                &mut text,
                &mut calls,
                &mut results,
            );

            // 所有正常/异常退出路径都恰好发一次 Done。
            let _ = tx.send(StreamEvent::Done).await;
        });

        Ok(rx)
    }

    /// 构造一个带工具集的 Rig Agent 并运行。
    ///
    /// 工具通过 [`ProviderBox::prompt_with_tools()`] 与
    /// `ToolRegistry::to_rig_tools()` 注入；Rig 的 agent 会执行模型请求的
    /// 工具调用并回灌结果，直到模型停止。
    pub async fn run_with_agent(
        &self,
        model_id: &str,
        system_prompt: &str,
        user_message: &str,
        allowed_tools: Option<Vec<String>>,
    ) -> Result<TurnOutcome> {
        let provider = {
            let registry = self.providers.lock().await;
            registry.get(model_id)?
        };
        let tools = self.build_runtime(true, allowed_tools.as_deref()).await;
        let max_turns = self.max_iterations.max(1);

        provider
            .prompt_with_tools(
                system_prompt,
                user_message,
                tools,
                max_turns,
                self.session_id.as_deref(),
            )
            .await
    }
}

// ================================================================
// 辅助函数：把 Vec<Message> 拆成 (preamble, prompt, history)
// ================================================================

/// 从消息列表拆出系统提示词、最后一条用户消息与其余历史。
/// 把已解析的技能附录拼到系统提示词末尾；空附录原样返回。
pub(crate) fn merge_preamble(preamble: String, appendix: Option<&str>) -> String {
    match appendix {
        Some(text) if !text.trim().is_empty() => format!("{preamble}\n{text}"),
        _ => preamble,
    }
}

#[cfg(test)]
mod preamble_injection_tests {
    use super::merge_preamble;

    #[test]
    fn appends_skill_appendix_after_base() {
        let merged = merge_preamble("base".to_string(), Some("\n[skill: review]\nRULES"));
        assert!(merged.starts_with("base"));
        assert!(merged.contains("[skill: review]"));
    }

    #[test]
    fn empty_appendix_is_ignored() {
        assert_eq!(merge_preamble("base".to_string(), None), "base");
        assert_eq!(merge_preamble("base".to_string(), Some("   ")), "base");
    }
}

fn extract_chat_params(messages: Vec<Message>) -> (String, String, Vec<Message>) {
    // 所有 system 消息都并入 preamble：人设、意图上下文、任务协议与记忆都在
    // 独立的 system 消息里，丢掉除第一条外的任何一条都会让对应指令失效。
    let preamble = messages
        .iter()
        .filter_map(|m| match m {
            Message::System { content } if !content.trim().is_empty() => Some(content.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    let prompt = messages
        .iter()
        .rev()
        .find_map(|m| match m {
            Message::User { content } => match content.first() {
                Some(rig::message::UserContent::Text(t)) => Some(t.text.clone()),
                _ => None,
            },
            _ => None,
        })
        .unwrap_or_default();

    let mut history: Vec<Message> = messages
        .into_iter()
        .filter(|m| !matches!(m, Message::System { .. }))
        .collect();

    // 从历史中移除最后一条用户消息 —— 它就是本次的 prompt。
    if let Some(pos) = history
        .iter()
        .rposition(|m| matches!(m, Message::User { .. }))
    {
        history.remove(pos);
    }

    (preamble, prompt, history)
}

// ================================================================
// 工具函数：token 估算
//
// 保留为独立公共函数，summarizer 与 compactor 生命周期模块仍在使用。
// ================================================================

/// 估算一段文本的 token 数。
///
/// 规则：CJK 字符按 2 token、ASCII 按 4 字符 1 token、其他字符按 1 token 计。
/// 这是给上下文裁剪用的近似值，不追求与具体分词器一致。
pub fn estimate_tokens(content: &str) -> usize {
    let mut cjk_chars: usize = 0;
    let mut ascii_chars: usize = 0;
    let mut other_chars: usize = 0;

    for ch in content.chars() {
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch)
            || ('\u{3400}'..='\u{4DBF}').contains(&ch)
            || ('\u{F900}'..='\u{FAFF}').contains(&ch)
            || ('\u{2F800}'..='\u{2FA1F}').contains(&ch)
        {
            cjk_chars += 1;
        } else if ch.is_ascii() {
            ascii_chars += 1;
        } else {
            other_chars += 1;
        }
    }

    let cjk_tokens = cjk_chars * 2;
    let ascii_tokens = ascii_chars.div_ceil(4);
    let other_tokens = other_chars;

    let total = cjk_tokens + ascii_tokens + other_tokens;
    if total == 0 && !content.is_empty() {
        1
    } else {
        total
    }
}

// ================================================================
// 测试
// ================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_tokens() {
        assert_eq!(estimate_tokens("hello"), 2);
        assert_eq!(estimate_tokens("a"), 1);
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
    }

    #[test]
    fn tool_failure_streak_escalates_only_on_consecutive_failures() {
        let mut streak = ToolFailureStreak::new(3);
        assert!(!streak.record(true));
        assert!(!streak.record(true));
        // 成功清零，重新计数。
        assert!(!streak.record(false));
        assert_eq!(streak.count(), 0);
        assert!(!streak.record(true));
        assert!(!streak.record(true));
        // 第三次连续失败刚好触发。
        assert!(streak.record(true));
        assert_eq!(streak.count(), 3);
        // 已达阈值后继续失败不再重复触发。
        assert!(!streak.record(true));
    }

    #[test]
    fn tool_failure_streak_threshold_zero_disables_escalation() {
        let mut streak = ToolFailureStreak::new(0);
        for _ in 0..10 {
            assert!(!streak.record(true));
        }
    }

    #[test]
    fn test_extract_chat_params_system_and_user() {
        let msgs = vec![
            Message::system("You are a helpful assistant."),
            Message::user("Hello!"),
        ];
        let (preamble, prompt, history) = extract_chat_params(msgs);
        assert_eq!(preamble, "You are a helpful assistant.");
        assert_eq!(prompt, "Hello!");
        assert!(history.is_empty());
    }

    #[test]
    fn test_extract_chat_params_multi_turn() {
        let msgs = vec![
            Message::system("Be concise."),
            Message::user("What is Rust?"),
            Message::assistant("A systems language."),
            Message::user("Show me an example."),
        ];
        let (preamble, prompt, history) = extract_chat_params(msgs);
        assert_eq!(preamble, "Be concise.");
        assert_eq!(prompt, "Show me an example.");
        assert_eq!(history.len(), 2);
    }

    #[test]
    fn test_extract_chat_params_merges_extra_system_messages() {
        let msgs = vec![
            Message::system("base"),
            Message::system("persona"),
            Message::system("[Task protocol: dag]"),
            Message::user("实现登录功能"),
        ];
        let (preamble, prompt, history) = extract_chat_params(msgs);
        assert!(preamble.contains("base"));
        assert!(preamble.contains("persona"));
        assert!(preamble.contains("[Task protocol: dag]"));
        assert_eq!(prompt, "实现登录功能");
        assert!(history.is_empty());
    }

    #[test]
    fn test_extract_chat_params_no_system() {
        let msgs = vec![Message::user("Hi")];
        let (preamble, prompt, history) = extract_chat_params(msgs);
        assert_eq!(preamble, "");
        assert_eq!(prompt, "Hi");
        assert!(history.is_empty());
    }

    #[test]
    fn classify_loop_error_maps_max_turns_to_hit_turn_limit() {
        assert_eq!(
            classify_loop_error("Rig agent error: reached the max turns limit of 10"),
            SegmentEnd::HitTurnLimit
        );
        assert_eq!(
            classify_loop_error("connection refused"),
            SegmentEnd::Failed("connection refused".to_string())
        );
    }
}
