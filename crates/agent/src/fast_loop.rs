use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

use futures::StreamExt;
use rig::agent::MultiTurnStreamItem;
use rig::completion::Message;

use crate::tools::registry::ToolRegistry;
use agent_core::error::{AppError, Result};
use agent_core::llm_trace::TraceCtx;
use agent_llm::provider::{ProviderRegistry, ToolRuntime, TurnOutcome};

#[derive(Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<tokio::sync::Notify>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.is_cancelled() {
                return;
            }
            notified.await;
            if self.is_cancelled() {
                return;
            }
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub enum StreamEvent {
    Content(String),
    ToolCall(ToolCallInfo),
    ToolResult(ToolResultInfo),
    Error(String),
    TurnLimitReached,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentEnd {
    Completed,
    HitTurnLimit,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct SegmentResult {
    pub output: String,
    pub end: SegmentEnd,
}

fn classify_loop_error(error: &AppError) -> SegmentEnd {
    match error {
        AppError::TurnLimitReached(_) => SegmentEnd::HitTurnLimit,
        other => SegmentEnd::Failed(other.to_string()),
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ToolCallInfo {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ToolResultInfo {
    pub call_id: String,
    pub name: String,
    pub result: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolFailureStreak {
    threshold: usize,
    current: usize,
}

impl ToolFailureStreak {
    pub fn new(threshold: usize) -> Self {
        Self {
            threshold,
            current: 0,
        }
    }

    pub fn record(&mut self, is_error: bool) -> bool {
        if is_error {
            self.current += 1;
        } else {
            self.current = 0;
        }
        self.threshold > 0 && self.current == self.threshold
    }

    pub fn count(&self) -> usize {
        self.current
    }
}

fn history_json(history: &[Message]) -> serde_json::Value {
    serde_json::to_value(history).unwrap_or(serde_json::Value::Null)
}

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
        ctx.record_round(
            index,
            Some(model_id),
            chrono::Utc::now(),
            &request,
            &response,
        );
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

pub struct ToolLoop {
    providers: Arc<Mutex<ProviderRegistry>>,
    tools: Arc<Mutex<ToolRegistry>>,
    max_iterations: usize,
    workspace: Option<std::path::PathBuf>,
    trace: Option<TraceCtx>,
    session_id: Option<String>,
    policy: Option<crate::tools::policy::RunPolicy>,
    subagent_agents: Option<Vec<(String, String)>>,
    task_extras: Option<Vec<crate::tools::convert::ToolEntry>>,
    linked_mcp: Vec<String>,
    cancel: CancelToken,
    temperature: Option<f64>,
}

impl ToolLoop {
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
            linked_mcp: Vec::new(),
            cancel: CancelToken::new(),
            temperature: None,
        }
    }

    pub fn with_temperature(mut self, temperature: Option<f64>) -> Self {
        self.temperature = temperature;
        self
    }

    pub fn with_cancel(mut self, cancel: CancelToken) -> Self {
        self.cancel = cancel;
        self
    }

    pub fn with_trace(mut self, trace: Option<TraceCtx>) -> Self {
        self.trace = trace;
        self
    }

    pub fn with_max_iterations(mut self, max_iterations: usize) -> Self {
        self.max_iterations = max_iterations;
        self
    }

    pub fn with_workspace(mut self, workspace: Option<std::path::PathBuf>) -> Self {
        self.workspace = workspace;
        self
    }

    pub fn with_session_id(mut self, session_id: Option<String>) -> Self {
        self.session_id = session_id;
        self
    }

    pub fn with_policy(mut self, policy: Option<crate::tools::policy::RunPolicy>) -> Self {
        self.policy = policy;
        self
    }

    pub fn with_subagent_agents(mut self, agents: Option<Vec<(String, String)>>) -> Self {
        self.subagent_agents = agents;
        self
    }

    pub fn with_task_extras(
        mut self,
        extras: Option<Vec<crate::tools::convert::ToolEntry>>,
    ) -> Self {
        self.task_extras = extras;
        self
    }

    pub fn with_linked_mcp(mut self, linked_mcp: Vec<String>) -> Self {
        self.linked_mcp = linked_mcp;
        self
    }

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
        let linked = self.linked_mcp.as_slice();
        match &self.policy {
            Some(policy) => registry.tool_runtime_with_policy_extras_linked(
                allowed_tools,
                self.workspace.as_deref(),
                policy,
                extras,
                self.session_id.as_deref(),
                Some(linked),
            ),
            None => registry.tool_runtime_with_extras_linked(
                allowed_tools,
                self.workspace.as_deref(),
                extras,
                self.session_id.as_deref(),
                Some(linked),
            ),
        }
    }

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
        let tools = self
            .build_runtime(tools_enabled, allowed_tools.as_deref())
            .await;
        let max_turns = self.max_iterations.max(1);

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
                    self.temperature,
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
                    self.temperature,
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
                end: classify_loop_error(&error),
            },
        }
    }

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
        let tools = self
            .build_runtime(tools_enabled, allowed_tools.as_deref())
            .await;
        let max_turns = self.max_iterations.max(1);
        let trace = self.trace.clone();
        let model_id = model_id.to_string();
        let session_id = self.session_id.clone();
        let temperature = self.temperature;

        let cancel = self.cancel.clone();
        tokio::spawn(async move {
            let mut stream = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    let _ = tx
                        .send(StreamEvent::Error("turn cancelled".to_string()))
                        .await;
                    let _ = tx.send(StreamEvent::Done).await;
                    return;
                }
                result = provider.stream_with_tools(
                    &preamble,
                    &prompt,
                    &history,
                    tools,
                    max_turns,
                    session_id.as_deref(),
                    temperature,
                ) => match result {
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
                        if matches!(e, AppError::TurnLimitReached(_)) {
                            if tx.send(StreamEvent::TurnLimitReached).await.is_err() {
                                return;
                            }
                        } else if tx.send(StreamEvent::Error(message)).await.is_err() {
                            return;
                        }
                        let _ = tx.send(StreamEvent::Done).await;
                        return;
                    }
                },
            };

            let mut transcript: Vec<serde_json::Value> = Vec::new();
            let mut round = 0usize;
            let mut text = String::new();
            let mut calls: Vec<serde_json::Value> = Vec::new();
            let mut results: Vec<serde_json::Value> = Vec::new();
            let mut cancelled = false;

            loop {
                let next = tokio::select! {
                    biased;
                    _ = cancel.cancelled() => {
                        cancelled = true;
                        break;
                    }
                    item = stream.next() => item,
                };
                let Some(item) = next else {
                    break;
                };
                let item = match item {
                    Ok(item) => item,
                    Err(e) => {
                        let message = e.to_string();
                        if matches!(&e, rig::completion::PromptError::MaxTurns { .. }) {
                            if tx.send(StreamEvent::TurnLimitReached).await.is_err() {
                                return;
                            }
                        } else if tx.send(StreamEvent::Error(message)).await.is_err() {
                            return;
                        }
                        break;
                    }
                };

                match item {
                    MultiTurnStreamItem::FinalResponse(_) => {
                        break;
                    }
                    MultiTurnStreamItem::StreamAssistantItem(rig::streaming::Item::Event(
                        rig::streaming::StreamEvent::Text { text: delta, .. },
                    )) => {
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
                        if tx.send(StreamEvent::Content(delta)).await.is_err() {
                            return;
                        }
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
                        if tx
                            .send(StreamEvent::ToolCall(ToolCallInfo {
                                id: tool_call.id.to_string(),
                                name: tool_call.function.name.to_string(),
                                arguments,
                            }))
                            .await
                            .is_err()
                        {
                            return;
                        }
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
                        if tx
                            .send(StreamEvent::ToolResult(ToolResultInfo {
                                call_id: tool_result.call.to_string(),
                                name: tool_result.name.to_string(),
                                result,
                                is_error: tool_result.is_error,
                            }))
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    _ => {}
                }
            }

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

            if cancelled {
                let _ = tx
                    .send(StreamEvent::Error("turn cancelled".to_string()))
                    .await;
            }

            let _ = tx.send(StreamEvent::Done).await;
        });

        Ok(rx)
    }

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
                self.temperature,
            )
            .await
    }
}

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

    if let Some(pos) = history
        .iter()
        .rposition(|m| matches!(m, Message::User { .. }))
    {
        history.remove(pos);
    }

    (preamble, prompt, history)
}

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
        assert!(!streak.record(false));
        assert_eq!(streak.count(), 0);
        assert!(!streak.record(true));
        assert!(!streak.record(true));
        assert!(streak.record(true));
        assert_eq!(streak.count(), 3);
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
    fn classify_loop_error_maps_turn_limit_variant_to_hit_turn_limit() {
        assert_eq!(
            classify_loop_error(&AppError::TurnLimitReached("10".to_string())),
            SegmentEnd::HitTurnLimit
        );
        assert!(matches!(
            classify_loop_error(&AppError::Provider("connection refused".to_string())),
            SegmentEnd::Failed(_)
        ));
    }
}

#[cfg(test)]
mod temperature_tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use futures::stream::BoxStream;
    use rig::agent::StreamingResult;

    use super::*;
    use agent_llm::provider::ProviderBox;

    struct RecordingProvider {
        seen: Arc<Mutex<Vec<Option<f64>>>>,
    }

    #[async_trait::async_trait]
    impl ProviderBox for RecordingProvider {
        fn model_id(&self) -> &str {
            "temperature-model"
        }

        async fn prompt(
            &self,
            _preamble: &str,
            _prompt: &str,
            _session_id: Option<&str>,
        ) -> Result<String> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        async fn call_tool(
            &self,
            _preamble: &str,
            _prompt: &str,
            _tool_name: &str,
            _parameters: serde_json::Value,
            _force: bool,
            _session_id: Option<&str>,
        ) -> Result<serde_json::Value> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        async fn chat(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &mut Vec<Message>,
            _session_id: Option<&str>,
        ) -> Result<String> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        #[allow(clippy::too_many_arguments)]
        async fn prompt_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
            temperature: Option<f64>,
        ) -> Result<TurnOutcome> {
            self.seen.lock().await.push(temperature);
            Ok(TurnOutcome::text("ok".to_string()))
        }

        #[allow(clippy::too_many_arguments)]
        async fn chat_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &[Message],
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
            _temperature: Option<f64>,
        ) -> Result<TurnOutcome> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        async fn stream_prompt(
            &self,
            _preamble: &str,
            _prompt: &str,
            _session_id: Option<&str>,
        ) -> Result<BoxStream<'static, Result<String>>> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        #[allow(clippy::too_many_arguments)]
        async fn stream_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &[Message],
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
            _temperature: Option<f64>,
        ) -> Result<StreamingResult> {
            Err(AppError::Provider("not used in test".to_string()))
        }
    }

    #[tokio::test]
    async fn tool_loop_passes_temperature_to_provider() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let provider = Arc::new(RecordingProvider { seen: seen.clone() });
        let mut map: HashMap<String, Arc<dyn ProviderBox>> = HashMap::new();
        map.insert("temperature-model".to_string(), provider);
        let registry = ProviderRegistry::from_providers(map, None);
        let tool_loop = ToolLoop::new(
            Arc::new(Mutex::new(registry)),
            Arc::new(Mutex::new(ToolRegistry::new())),
        )
        .with_temperature(Some(0.4));

        let outcome = tool_loop
            .run("temperature-model", vec![Message::user("hi")], false, None)
            .await
            .expect("run");
        assert_eq!(outcome.output, "ok");
        assert_eq!(seen.lock().await.clone(), vec![Some(0.4)]);
    }
}

#[cfg(test)]
mod cancel_stream_tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use futures::stream::BoxStream;
    use rig::agent::StreamingResult;
    use rig::completion::PromptError;

    use super::*;
    use crate::tools::registry::ToolRegistry;
    use agent_llm::provider::ProviderBox;

    struct DropGuard(Arc<AtomicBool>);

    impl Drop for DropGuard {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    struct SlowStreamProvider {
        calls: Arc<AtomicUsize>,
        produced: Arc<AtomicUsize>,
        stream_dropped: Arc<AtomicBool>,
    }

    fn text_item(delta: &str) -> MultiTurnStreamItem {
        MultiTurnStreamItem::StreamAssistantItem(rig::streaming::Item::Event(
            rig::streaming::StreamEvent::Text {
                part: rig::streaming::Part::new(0),
                text: delta.to_string(),
            },
        ))
    }

    #[async_trait::async_trait]
    impl ProviderBox for SlowStreamProvider {
        fn model_id(&self) -> &str {
            "slow-stream-model"
        }

        async fn prompt(
            &self,
            _preamble: &str,
            _prompt: &str,
            _session_id: Option<&str>,
        ) -> Result<String> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        async fn call_tool(
            &self,
            _preamble: &str,
            _prompt: &str,
            _tool_name: &str,
            _parameters: serde_json::Value,
            _force: bool,
            _session_id: Option<&str>,
        ) -> Result<serde_json::Value> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        async fn chat(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &mut Vec<Message>,
            _session_id: Option<&str>,
        ) -> Result<String> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        #[allow(clippy::too_many_arguments)]
        async fn prompt_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
            _temperature: Option<f64>,
        ) -> Result<TurnOutcome> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        #[allow(clippy::too_many_arguments)]
        async fn chat_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &[Message],
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
            _temperature: Option<f64>,
        ) -> Result<TurnOutcome> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        async fn stream_prompt(
            &self,
            _preamble: &str,
            _prompt: &str,
            _session_id: Option<&str>,
        ) -> Result<BoxStream<'static, Result<String>>> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        #[allow(clippy::too_many_arguments)]
        async fn stream_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &[Message],
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
            _temperature: Option<f64>,
        ) -> Result<StreamingResult> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let produced = self.produced.clone();
            let guard = DropGuard(self.stream_dropped.clone());
            let stream = futures::stream::unfold(
                (produced, guard, 0usize),
                |(produced, guard, seq)| async move {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    produced.fetch_add(1, Ordering::SeqCst);
                    let delta = format!("chunk-{seq}");
                    let item: std::result::Result<MultiTurnStreamItem, PromptError> =
                        Ok(text_item(&delta));
                    Some((item, (produced, guard, seq + 1)))
                },
            );
            Ok(Box::pin(stream))
        }
    }

    struct Harness {
        tool_loop: ToolLoop,
        calls: Arc<AtomicUsize>,
        produced: Arc<AtomicUsize>,
        stream_dropped: Arc<AtomicBool>,
    }

    fn slow_harness() -> Harness {
        let calls = Arc::new(AtomicUsize::new(0));
        let produced = Arc::new(AtomicUsize::new(0));
        let stream_dropped = Arc::new(AtomicBool::new(false));
        let provider = Arc::new(SlowStreamProvider {
            calls: calls.clone(),
            produced: produced.clone(),
            stream_dropped: stream_dropped.clone(),
        });
        let mut map: HashMap<String, Arc<dyn ProviderBox>> = HashMap::new();
        map.insert("slow-stream-model".to_string(), provider);
        let registry = ProviderRegistry::from_providers(map, None);
        let tool_loop = ToolLoop::new(
            Arc::new(Mutex::new(registry)),
            Arc::new(Mutex::new(ToolRegistry::new())),
        );
        Harness {
            tool_loop,
            calls,
            produced,
            stream_dropped,
        }
    }

    async fn wait_until(flag: &AtomicBool) -> bool {
        tokio::time::timeout(Duration::from_secs(2), async {
            while !flag.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .is_ok()
    }

    #[tokio::test]
    async fn run_stream_stops_when_cancel_token_fires() {
        let mut harness = slow_harness();
        let cancel = CancelToken::new();
        harness.tool_loop = harness.tool_loop.with_cancel(cancel.clone());
        let mut rx = harness
            .tool_loop
            .run_stream(
                "slow-stream-model",
                vec![Message::user("hi")],
                false,
                None,
                None,
            )
            .await
            .expect("stream should start");

        let first = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("first event in time")
            .expect("channel open");
        assert!(matches!(first, StreamEvent::Content(_)));

        cancel.cancel();

        let finished = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match rx.recv().await {
                    Some(StreamEvent::Done) | None => break true,
                    Some(_) => continue,
                }
            }
        })
        .await
        .expect("stream should finish after cancel");
        assert!(finished);

        assert!(
            wait_until(&harness.stream_dropped).await,
            "underlying provider stream must be dropped after cancel"
        );
        let snapshot = harness.produced.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            harness.produced.load(Ordering::SeqCst),
            snapshot,
            "no new model rounds after cancel"
        );
        assert_eq!(
            harness.calls.load(Ordering::SeqCst),
            1,
            "provider stream must be started only once"
        );
    }

    #[tokio::test]
    async fn run_stream_stops_when_receiver_is_dropped() {
        let harness = slow_harness();
        let rx = harness
            .tool_loop
            .run_stream(
                "slow-stream-model",
                vec![Message::user("hi")],
                false,
                None,
                None,
            )
            .await
            .expect("stream should start");

        tokio::time::timeout(Duration::from_secs(2), async {
            while harness.calls.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("provider should be called");

        drop(rx);

        assert!(
            wait_until(&harness.stream_dropped).await,
            "run_stream task must exit and drop the provider stream after receiver drop"
        );
        let snapshot = harness.produced.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            harness.produced.load(Ordering::SeqCst),
            snapshot,
            "no new model rounds after receiver drop"
        );
        assert_eq!(
            harness.calls.load(Ordering::SeqCst),
            1,
            "provider stream must be started only once"
        );
    }
}
