use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::BoxStream;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use rig::agent::{AgentBuilder, MultiTurnStreamItem, StreamingResult};
use rig::completion::message::{ToolChoice, ToolName};
use rig::completion::{CompletionRequest, GenerationOptions, Message, ToolDefinition};
use rig::driver::DynModel;
use rig::operation::Completion;
use rig::streaming::{Item, StreamEvent};

use crate::catalog::ClientKind;
use crate::model::ModelConfig;
use crate::provider::{ApprovalGate, ProviderBox, ToolRuntime, TurnOutcome};
use crate::tool_policy::{shared_state, InvalidCallHook, SharedPolicyState, ToolPolicyHook};
use agent_core::error::{AppError, Result};

pub struct RigProvider {
    model: DynModel<Completion>,
    model_id: String,
    approval: Option<Arc<dyn ApprovalGate>>,
}

impl RigProvider {
    pub fn new(model: impl Into<DynModel<Completion>>, model_id: String) -> Self {
        Self::new_with_approval(model, model_id, None)
    }

    pub fn new_with_approval(
        model: impl Into<DynModel<Completion>>,
        model_id: String,
        approval: Option<Arc<dyn ApprovalGate>>,
    ) -> Self {
        Self {
            model: model.into(),
            model_id,
            approval,
        }
    }

    fn agent(&self, preamble: &str, temperature: Option<f64>) -> AgentBuilder {
        let builder = AgentBuilder::new(self.model.clone()).preamble(preamble);
        match temperature {
            Some(temperature) => builder.temperature(temperature),
            None => builder,
        }
    }

    fn agent_with_tools(
        &self,
        preamble: &str,
        runtime: ToolRuntime,
        state: SharedPolicyState,
        temperature: Option<f64>,
    ) -> AgentBuilder {
        let builder = self
            .agent(preamble, temperature)
            .add_hook(ToolPolicyHook::new(
                state,
                runtime.approval.clone().or_else(|| self.approval.clone()),
                runtime.meta.clone(),
            ))
            .add_hook(InvalidCallHook);
        if runtime.tools.is_empty() {
            builder
        } else {
            builder.dynamic_tools(runtime.tools)
        }
    }
}

#[async_trait]
impl ProviderBox for RigProvider {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    async fn prompt(
        &self,
        preamble: &str,
        prompt: &str,
        session_id: Option<&str>,
    ) -> Result<String> {
        let agent = self.agent(preamble, None).build();

        agent
            .prompt(Message::user(prompt))
            .options(generation_options(session_id))
            .await
            .map(|response| response.output())
            .map_err(|e| AppError::Provider(format!("Rig prompt error: {}", e)))
    }

    async fn call_tool(
        &self,
        preamble: &str,
        prompt: &str,
        tool_name: &str,
        parameters: Value,
        force: bool,
        session_id: Option<&str>,
    ) -> Result<Value> {
        let name = ToolName::new(tool_name)
            .map_err(|_| AppError::Provider("tool name cannot be empty".to_string()))?;
        let tool_choice = if force {
            ToolChoice::Specific {
                function_names: vec![name.clone()],
            }
        } else {
            ToolChoice::Auto
        };
        let request = CompletionRequest::new(Message::user(prompt))
            .preamble(preamble)
            .tool(ToolDefinition::new(
                name.clone(),
                "按参数调用目标工具",
                parameters,
            ))
            .tool_choice(tool_choice)
            .options(generation_options(session_id));

        let response = self
            .model
            .call(request)
            .await
            .map_err(|e| AppError::Provider(format!("Rig tool call error: {}", e)))?;

        let call = response
            .tool_calls()
            .find(|call| call.function.name.as_str() == tool_name)
            .ok_or_else(|| {
                AppError::Provider(format!("Rig tool call returned no call to '{}'", tool_name))
            })?;

        Ok(Value::Object(call.function.arguments.clone()))
    }

    async fn chat(
        &self,
        preamble: &str,
        prompt: &str,
        history: &mut Vec<Message>,
        session_id: Option<&str>,
    ) -> Result<String> {
        let agent = self.agent(preamble, None).build();

        let response = agent
            .prompt(Message::user(prompt))
            .history(history.iter().cloned())
            .options(generation_options(session_id))
            .await
            .map_err(|e| AppError::Provider(format!("Rig chat error: {}", e)))?;
        history.extend(response.messages.iter().cloned());
        Ok(response.output())
    }

    #[allow(clippy::too_many_arguments)]
    async fn prompt_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
        temperature: Option<f64>,
    ) -> Result<TurnOutcome> {
        let state = shared_state();
        let agent = self
            .agent_with_tools(preamble, tools, state.clone(), temperature)
            .build();

        let response = agent
            .prompt(Message::user(prompt))
            .max_turns(max_turns)
            .tool_concurrency(TOOL_CONCURRENCY)
            .max_invalid_tool_call_retries(INVALID_CALL_RETRIES)
            .max_consecutive_malformed_tool_calls(MALFORMED_CALL_LIMIT)
            .options(generation_options(session_id))
            .run()
            .await
            .map_err(map_agent_error)?;

        Ok(turn_outcome(response, &state))
    }

    #[allow(clippy::too_many_arguments)]
    async fn chat_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        history: &[Message],
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
        temperature: Option<f64>,
    ) -> Result<TurnOutcome> {
        let state = shared_state();
        let agent = self
            .agent_with_tools(preamble, tools, state.clone(), temperature)
            .build();

        let response = agent
            .prompt(Message::user(prompt))
            .max_turns(max_turns)
            .tool_concurrency(TOOL_CONCURRENCY)
            .max_invalid_tool_call_retries(INVALID_CALL_RETRIES)
            .max_consecutive_malformed_tool_calls(MALFORMED_CALL_LIMIT)
            .history(history.to_vec())
            .options(generation_options(session_id))
            .run()
            .await
            .map_err(map_agent_error)?;

        Ok(turn_outcome(response, &state))
    }

    async fn stream_prompt(
        &self,
        preamble: &str,
        prompt: &str,
        session_id: Option<&str>,
    ) -> Result<BoxStream<'static, Result<String>>> {
        let agent = self.agent(preamble, None).build();
        Ok(box_stream(
            agent
                .prompt(Message::user(prompt))
                .options(generation_options(session_id))
                .stream(),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    async fn stream_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        history: &[Message],
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
        temperature: Option<f64>,
    ) -> Result<StreamingResult> {
        let state = shared_state();
        let agent = self
            .agent_with_tools(preamble, tools, state, temperature)
            .build();
        let runner = agent
            .prompt(Message::user(prompt))
            .max_turns(max_turns)
            .tool_concurrency(TOOL_CONCURRENCY)
            .max_invalid_tool_call_retries(INVALID_CALL_RETRIES)
            .max_consecutive_malformed_tool_calls(MALFORMED_CALL_LIMIT)
            .history(history.to_vec())
            .options(generation_options(session_id));
        Ok(runner.stream())
    }
}

fn generation_options(session_id: Option<&str>) -> GenerationOptions {
    match session_id {
        Some(id) => GenerationOptions::new().cache_key(id),
        None => GenerationOptions::default(),
    }
}

const TOOL_CONCURRENCY: usize = 4;
const INVALID_CALL_RETRIES: usize = 2;
const MALFORMED_CALL_LIMIT: Option<usize> = Some(3);

fn map_agent_error(error: rig::completion::PromptError) -> AppError {
    match &error {
        rig::completion::PromptError::MaxTurns { .. } => {
            AppError::TurnLimitReached(error.to_string())
        }
        _ => AppError::Provider(format!("Rig agent error: {}", error)),
    }
}

pub(crate) fn turn_outcome(
    response: rig::run::PromptResponse,
    state: &SharedPolicyState,
) -> TurnOutcome {
    let decisions = state
        .lock()
        .map(|guard| guard.decisions())
        .unwrap_or_default();

    TurnOutcome {
        output: response.output(),
        messages: response.messages,
        decisions,
    }
}

fn box_stream(stream: rig::agent::StreamingResult) -> BoxStream<'static, Result<String>> {
    Box::pin(stream.map(|item| match item {
        Ok(MultiTurnStreamItem::StreamAssistantItem(Item::Event(StreamEvent::Text {
            text,
            ..
        }))) => Ok(text),
        Ok(MultiTurnStreamItem::FinalResponse(response)) => Ok(response.output()),
        Ok(_) => Ok(String::new()),
        Err(e) => Ok(format!("[Stream Error: {}]", e)),
    }))
}

const KNOWN_API_PATHS: &[&str] = &["/chat/completions"];

fn strip_api_suffix(url: &str) -> &str {
    for suffix in KNOWN_API_PATHS {
        if let Some(trimmed) = url.strip_suffix(suffix) {
            return trimmed.trim_end_matches('/');
        }
    }
    url.trim_end_matches('/')
}

pub fn create_rig_provider(model: &ModelConfig) -> Result<Box<dyn ProviderBox>> {
    create_rig_provider_with_approval(model, None)
}

pub fn create_rig_provider_with_approval(
    model: &ModelConfig,
    approval: Option<Arc<dyn ApprovalGate>>,
) -> Result<Box<dyn ProviderBox>> {
    let model_id = model.name.clone();

    match model.client {
        ClientKind::OpenAi => {
            let client = rig::providers::openai::OpenAI::new(model.api_key.clone());
            Ok(Box::new(RigProvider::new_with_approval(
                client.chat(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::Anthropic => {
            let client = rig::providers::anthropic::Anthropic::new(model.api_key.clone());
            Ok(Box::new(RigProvider::new_with_approval(
                client.completion(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::Gemini => {
            let client = rig::providers::gemini::Gemini::new(model.api_key.clone());
            Ok(Box::new(RigProvider::new_with_approval(
                client.completion(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::Groq => {
            let client = rig::providers::groq::new(model.api_key.clone());
            Ok(Box::new(RigProvider::new_with_approval(
                client.chat(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::DeepSeek => {
            let client = rig::providers::deepseek::new(model.api_key.clone());
            Ok(Box::new(RigProvider::new_with_approval(
                client.chat(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::Ollama => {
            let client = match model.base_url.as_deref() {
                Some(url) => {
                    let root = strip_api_suffix(url);
                    let root = root.strip_suffix("/v1").unwrap_or(root);
                    rig::providers::ollama::OllamaConfig::new()
                        .with_base_url(root)
                        .client()
                }
                None => rig::providers::ollama::Ollama::new(),
            };
            Ok(Box::new(RigProvider::new_with_approval(
                client.completion(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::Moonshot => {
            let client = rig::providers::moonshot::new(model.api_key.clone());
            Ok(Box::new(RigProvider::new_with_approval(
                client.chat(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::OpenCodeGo => {
            let client = rig::providers::opencode::go_new(model.api_key.clone());
            Ok(Box::new(RigProvider::new_with_approval(
                client.completion(model_id.clone()),
                model.name.clone(),
                approval.clone(),
            )))
        }

        ClientKind::OpenAiCompatible => {
            let effective_base_url = model.effective_base_url();
            let has_custom_base = model.base_url.is_some();
            let api_base = strip_api_suffix(&effective_base_url);

            let mut config = rig::providers::openai::OpenAIConfig::new(model.api_key.clone());
            if !api_base.is_empty() {
                config = config.with_base_url(api_base);
            }

            if has_custom_base {
                log::info!(
                    "Using OpenAI-compatible Rig client for '{}' with base_url: {}",
                    model.id,
                    api_base
                );
            }

            let client = config.client();
            Ok(Box::new(RigProvider::new_with_approval(
                client.chat(model_id),
                model.name.clone(),
                approval.clone(),
            )))
        }
    }
}

pub async fn extract_structured<T>(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_input: &str,
) -> Result<T>
where
    T: Serialize + for<'de> Deserialize<'de> + schemars::JsonSchema + Send + Sync + 'static,
{
    let client = rig::providers::openai::OpenAI::new(api_key);

    let combined = format!("{}\n\n{}", system_prompt, user_input);

    let extractor = rig::extractor::ExtractorBuilder::<T>::new(client.chat(model)).build();

    let response = extractor
        .extract(combined)
        .await
        .map_err(|e| AppError::Provider(format!("Extraction failed: {}", e)))?;

    Ok(response.output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ToolCallStatus;
    use crate::tool_policy::shared_state;
    use rig::completion::Message;
    use rig::run::PromptResponse;

    #[test]
    fn turn_outcome_keeps_transcript_and_decisions() {
        let state = shared_state();
        {
            let mut guard = state.lock().expect("策略状态不应中毒");
            guard.set("call_1", ToolCallStatus::Completed);
            guard.set("call_2", ToolCallStatus::Failed);
        }

        let response = PromptResponse::new("done", Default::default()).with_messages(vec![
            Message::assistant("calling calculator"),
            Message::user("tool output"),
            Message::assistant("done"),
        ]);

        let outcome = turn_outcome(response, &state);

        assert_eq!(outcome.output, "done");
        assert_eq!(outcome.messages.len(), 3, "transcript 应原样保留");
        assert_eq!(
            outcome.decisions.get("call_1"),
            Some(&ToolCallStatus::Completed)
        );
        assert_eq!(
            outcome.decisions.get("call_2"),
            Some(&ToolCallStatus::Failed)
        );
    }

    #[test]
    fn generation_options_maps_session_id_to_cache_key() {
        assert_eq!(
            generation_options(Some("s-1")).cache_key.as_deref(),
            Some("s-1")
        );
        assert!(generation_options(None).cache_key.is_none());
        assert_eq!(generation_options(None), GenerationOptions::default());
    }

    #[test]
    fn opencode_go_provider_builds_from_native_client() {
        let model = ModelConfig {
            id: "opencode-go-default".into(),
            name: "deepseek-v4.1-flash".into(),
            display_name: "OpenCode Go".into(),
            provider: "opencode-go".into(),
            client: ClientKind::OpenCodeGo,
            headers: Default::default(),
            api_key: "test-key".into(),
            base_url: None,
            is_default: true,
            enabled: true,
            context_window: None,
            max_tokens: None,
        };

        let provider = create_rig_provider(&model).expect("opencode-go provider 应能构建");
        assert_eq!(provider.model_id(), "deepseek-v4.1-flash");
    }

    #[test]
    fn turn_outcome_without_tools_has_no_decisions() {
        let state = shared_state();
        let response = PromptResponse::new("plain answer", Default::default());

        let outcome = turn_outcome(response, &state);

        assert_eq!(outcome.output, "plain answer");
        assert!(outcome.messages.is_empty());
        assert!(outcome.decisions.is_empty());
    }
}
