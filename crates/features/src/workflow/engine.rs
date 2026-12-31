use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::Mutex;

use crate::workflow::models::{StepDef, StepProgress, TriggerDef, WorkflowDef, WorkflowRunRecord};
use crate::workflow::runner::{RegistryStepRunner, StepRunner};
use agent_core::error::{AppError, Result};
use agent_engine::tools::registry::{ToolRegistry, ToolResolver};
use agent_llm::provider::ProviderRegistry;

const MAX_STEPS: usize = 50;
const SUMMARY_CHARS: usize = 100;

pub struct PipelineEngine {
    runner: Arc<dyn StepRunner>,
    db: Arc<Mutex<agent_core::db::repository::Database>>,
    event_tx: tokio::sync::mpsc::Sender<StepProgress>,
    allowed_tools: Option<Vec<String>>,
    vars: HashMap<String, String>,
    secrets: HashMap<String, String>,
}

impl PipelineEngine {
    pub fn new(
        tools: Arc<Mutex<ToolRegistry>>,
        db: Arc<Mutex<agent_core::db::repository::Database>>,
        providers: Arc<Mutex<ProviderRegistry>>,
        event_tx: tokio::sync::mpsc::Sender<StepProgress>,
    ) -> Self {
        let runner: Arc<dyn StepRunner> = Arc::new(RegistryStepRunner::new(tools, providers));
        Self::with_runner(runner, db, event_tx)
    }

    pub fn with_runner(
        runner: Arc<dyn StepRunner>,
        db: Arc<Mutex<agent_core::db::repository::Database>>,
        event_tx: tokio::sync::mpsc::Sender<StepProgress>,
    ) -> Self {
        Self {
            runner,
            db,
            event_tx,
            allowed_tools: None,
            vars: HashMap::new(),
            secrets: HashMap::new(),
        }
    }

    pub fn with_scope(mut self, allowed_tools: Option<Vec<String>>) -> Self {
        self.allowed_tools = allowed_tools;
        self
    }

    pub fn with_vars(mut self, vars: HashMap<String, String>) -> Self {
        self.vars = vars;
        self
    }

    pub fn with_secrets(mut self, secrets: HashMap<String, String>) -> Self {
        self.secrets = secrets;
        self
    }

    pub fn with_resolver(self, resolver: Arc<dyn ToolResolver>) -> Self {
        self.runner.set_resolver(resolver);
        self
    }

    pub async fn run(&self, workflow: &WorkflowDef) -> Result<HashMap<String, Value>> {
        let (_, results) = self.run_with_id(workflow).await?;
        Ok(results)
    }

    pub async fn run_with_id(
        &self,
        workflow: &WorkflowDef,
    ) -> Result<(String, HashMap<String, Value>)> {
        let run_id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        let trigger_type = match &workflow.trigger {
            TriggerDef::Manual => "manual".to_string(),
            TriggerDef::Cron { .. } => "cron".to_string(),
            TriggerDef::FileWatch { .. } => "file_watch".to_string(),
        };

        self.insert_run_record(workflow, &run_id, trigger_type, &now)
            .await;

        let mut state = StepRunState::default();
        let workflow_vars = &self.vars;
        let workflow_secrets = &self.secrets;
        let mut index = 0usize;
        let mut executed = 0usize;

        while index < workflow.steps.len() {
            if executed >= MAX_STEPS {
                let error = AppError::Tool(format!("Workflow exceeded max steps ({MAX_STEPS})"));
                self.persist_run_progress(&run_id, "failed", Some(&error.to_string()), &state)
                    .await;
                return Err(error);
            }
            executed += 1;

            let step = &workflow.steps[index];
            let step_id = step_id_of(step);

            self.emit_progress(&step_id, "running", None, None, None)
                .await;

            let start = Instant::now();

            match step {
                StepDef::ToolCall {
                    id,
                    tool,
                    params,
                    retry,
                    on_error,
                    fallback_step_id,
                    timeout_seconds,
                } => {
                    let rendered_params = self.render_params(
                        params,
                        &state.step_results,
                        workflow_vars,
                        workflow_secrets,
                    );

                    let result = self
                        .execute_with_retry(id, retry, *timeout_seconds, || {
                            let runner = self.runner.clone();
                            let allowed = self.allowed_tools.clone();
                            let tool = tool.clone();
                            let params = rendered_params.clone();
                            async move { runner.run_tool(&tool, params, allowed.as_deref()).await }
                        })
                        .await;

                    match result {
                        Ok(val) => {
                            self.finish_step_success(&run_id, id, start, val, &mut state)
                                .await;
                        }
                        Err(e) => {
                            let policy = resolve_error_policy(
                                on_error,
                                fallback_step_id.as_deref(),
                                &workflow.steps,
                            );
                            match self
                                .apply_failure_policy(&run_id, id, start, &e, policy, &mut state)
                                .await
                            {
                                FailureFlow::Stop => return Err(e),
                                FailureFlow::Continue => {}
                                FailureFlow::Jump(target) => {
                                    index = target;
                                    continue;
                                }
                            }
                        }
                    }
                }

                StepDef::LlmCall {
                    id,
                    prompt,
                    model_id,
                    system_prompt,
                    max_tokens: _max_tokens,
                    temperature: _temperature,
                    retry,
                    on_error,
                    fallback_step_id,
                    timeout_seconds,
                } => {
                    let rendered = WorkflowDef::render_template(
                        prompt,
                        &state.step_results,
                        workflow_vars,
                        workflow_secrets,
                    );

                    let result = self
                        .execute_with_retry(id, retry, *timeout_seconds, || {
                            let runner = self.runner.clone();
                            let prompt = rendered.clone();
                            let sys = system_prompt.clone();
                            let m_id = model_id.clone();
                            async move {
                                let content = runner
                                    .run_llm(&prompt, sys.as_deref(), m_id.as_deref())
                                    .await?;
                                Ok(Value::String(content))
                            }
                        })
                        .await;

                    match result {
                        Ok(val) => {
                            self.finish_step_success(&run_id, id, start, val, &mut state)
                                .await;
                        }
                        Err(e) => {
                            let policy = resolve_error_policy(
                                on_error,
                                fallback_step_id.as_deref(),
                                &workflow.steps,
                            );
                            match self
                                .apply_failure_policy(&run_id, id, start, &e, policy, &mut state)
                                .await
                            {
                                FailureFlow::Stop => return Err(e),
                                FailureFlow::Continue => {}
                                FailureFlow::Jump(target) => {
                                    index = target;
                                    continue;
                                }
                            }
                        }
                    }
                }

                StepDef::Condition {
                    id,
                    condition,
                    on_false,
                } => {
                    let rendered = WorkflowDef::render_template(
                        condition,
                        &state.step_results,
                        workflow_vars,
                        workflow_secrets,
                    );
                    let trimmed = rendered.trim().to_lowercase();
                    let is_truthy = !rendered.is_empty()
                        && !matches!(trimmed.as_str(), "false" | "no" | "0" | "" | "null");
                    self.finish_step_success(
                        &run_id,
                        id,
                        start,
                        Value::Bool(is_truthy),
                        &mut state,
                    )
                    .await;
                    if !is_truthy {
                        match on_false.as_str() {
                            "continue" => {}
                            "end" => break,
                            "fail" => {
                                let error =
                                    AppError::Tool(format!("Condition '{}' evaluated false", id));
                                self.persist_run_progress(
                                    &run_id,
                                    "failed",
                                    Some(&error.to_string()),
                                    &state,
                                )
                                .await;
                                return Err(error);
                            }
                            target => {
                                if let Some(pos) = step_index_by_id(&workflow.steps, target) {
                                    index = pos;
                                    continue;
                                }
                                let error = AppError::Tool(format!(
                                    "Condition '{}' on_false target '{}' not found",
                                    id, target
                                ));
                                self.persist_run_progress(
                                    &run_id,
                                    "failed",
                                    Some(&error.to_string()),
                                    &state,
                                )
                                .await;
                                return Err(error);
                            }
                        }
                    }
                }
            }

            index += 1;
        }

        self.persist_run_progress(&run_id, "completed", None, &state)
            .await;

        Ok((run_id, state.step_results))
    }

    async fn insert_run_record(
        &self,
        workflow: &WorkflowDef,
        run_id: &str,
        trigger_type: String,
        now: &str,
    ) {
        let db = self.db.lock().await;
        let record = WorkflowRunRecord {
            id: run_id.to_string(),
            workflow_name: workflow.name.clone(),
            status: "running".to_string(),
            step_results: None,
            step_progress: None,
            error: None,
            trigger_type,
            started_at: now.to_string(),
            finished_at: None,
        };
        if let Err(e) = db.insert_workflow_run(&record) {
            log::warn!("Failed to persist workflow run start: {}", e);
        }
    }

    async fn emit_progress(
        &self,
        step_id: &str,
        status: &str,
        duration_ms: Option<u64>,
        error: Option<String>,
        result_summary: Option<String>,
    ) {
        let _ = self
            .event_tx
            .send(StepProgress {
                step_id: step_id.to_string(),
                status: status.to_string(),
                duration_ms,
                error,
                result_summary,
            })
            .await;
    }

    async fn persist_run_progress(
        &self,
        run_id: &str,
        status: &str,
        error: Option<&str>,
        state: &StepRunState,
    ) {
        let progress_json = serde_json::to_string(&state.step_progress).ok();
        let db = self.db.lock().await;
        let _ = db.update_workflow_run_status(
            run_id,
            status,
            error,
            &state.step_results,
            progress_json.as_deref(),
        );
    }

    async fn finish_step_success(
        &self,
        run_id: &str,
        step_id: &str,
        start: Instant,
        value: Value,
        state: &mut StepRunState,
    ) {
        let summary = value_summary(&value);
        let duration_ms = start.elapsed().as_millis() as u64;
        self.emit_progress(
            step_id,
            "completed",
            Some(duration_ms),
            None,
            summary.clone(),
        )
        .await;
        state.step_progress.push(StepProgress {
            step_id: step_id.to_string(),
            status: "completed".to_string(),
            duration_ms: Some(duration_ms),
            error: None,
            result_summary: summary,
        });
        state.step_results.insert(step_id.to_string(), value);
        self.persist_run_progress(run_id, "running", None, state)
            .await;
    }

    async fn apply_failure_policy(
        &self,
        run_id: &str,
        step_id: &str,
        start: Instant,
        error: &AppError,
        policy: ErrorPolicy,
        state: &mut StepRunState,
    ) -> FailureFlow {
        state.record_failure(step_id, start, error);
        match policy {
            ErrorPolicy::Fail => {
                self.persist_run_progress(run_id, "failed", Some(&error.to_string()), state)
                    .await;
                FailureFlow::Stop
            }
            ErrorPolicy::Continue => {
                self.persist_run_progress(run_id, "running", None, state)
                    .await;
                FailureFlow::Continue
            }
            ErrorPolicy::Jump(target) => {
                self.persist_run_progress(run_id, "running", None, state)
                    .await;
                FailureFlow::Jump(target)
            }
        }
    }

    async fn execute_with_retry<F, Fut>(
        &self,
        step_id: &str,
        retry: &Option<crate::workflow::models::RetryConfig>,
        timeout_seconds: Option<u64>,
        f: F,
    ) -> Result<Value>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<Value>>,
    {
        let max = retry.as_ref().map(|r| r.max).unwrap_or(1);
        let delay = retry.as_ref().map(|r| r.delay_seconds).unwrap_or(0);
        let mut last_err: Option<AppError> = None;

        for attempt in 0..max {
            let fut = f();
            let result = if let Some(timeout) = timeout_seconds {
                match tokio::time::timeout(Duration::from_secs(timeout), fut).await {
                    Ok(r) => r,
                    Err(_) => Err(AppError::Tool(format!(
                        "Step '{}' timed out after {}s",
                        step_id, timeout
                    ))),
                }
            } else {
                fut.await
            };

            match result {
                Ok(val) => return Ok(val),
                Err(e) => {
                    last_err = Some(e);
                    if attempt < max - 1 && delay > 0 {
                        tokio::time::sleep(Duration::from_secs(delay)).await;
                    }
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            AppError::Tool(format!("Step '{}' failed with unknown error", step_id))
        }))
    }

    fn render_params(
        &self,
        params: &HashMap<String, Value>,
        step_results: &HashMap<String, Value>,
        vars: &HashMap<String, String>,
        secrets: &HashMap<String, String>,
    ) -> Value {
        let mut map = serde_json::Map::new();
        for (key, val) in params {
            let rendered = match val {
                Value::String(s) => {
                    Value::String(WorkflowDef::render_template(s, step_results, vars, secrets))
                }
                other => other.clone(),
            };
            map.insert(key.clone(), rendered);
        }
        Value::Object(map)
    }
}

fn value_summary(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(agent_core::util::truncate_chars(s, SUMMARY_CHARS).to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn step_id_of(step: &StepDef) -> String {
    match step {
        StepDef::ToolCall { id, .. } => id.clone(),
        StepDef::LlmCall { id, .. } => id.clone(),
        StepDef::Condition { id, .. } => id.clone(),
    }
}

fn step_index_by_id(steps: &[StepDef], id: &str) -> Option<usize> {
    steps.iter().position(|step| step_id_of(step) == id)
}

fn resolve_error_policy(
    on_error: &str,
    fallback_step_id: Option<&str>,
    steps: &[StepDef],
) -> ErrorPolicy {
    match on_error {
        "skip" | "continue" => ErrorPolicy::Continue,
        "fail" => ErrorPolicy::Fail,
        "fallback" => fallback_step_id
            .and_then(|target| step_index_by_id(steps, target))
            .map(ErrorPolicy::Jump)
            .unwrap_or(ErrorPolicy::Fail),
        target => step_index_by_id(steps, target)
            .map(ErrorPolicy::Jump)
            .unwrap_or(ErrorPolicy::Fail),
    }
}

#[derive(Default)]
struct StepRunState {
    step_results: HashMap<String, Value>,
    step_progress: Vec<StepProgress>,
}

impl StepRunState {
    fn record_failure(&mut self, step_id: &str, start: Instant, error: &AppError) {
        self.step_progress.push(StepProgress {
            step_id: step_id.to_string(),
            status: "failed".to_string(),
            duration_ms: Some(start.elapsed().as_millis() as u64),
            error: Some(error.to_string()),
            result_summary: None,
        });
        self.step_results.insert(step_id.to_string(), Value::Null);
    }
}

enum ErrorPolicy {
    Fail,
    Continue,
    Jump(usize),
}

enum FailureFlow {
    Stop,
    Continue,
    Jump(usize),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;

    use futures::stream::BoxStream;
    use rig::agent::StreamingResult;
    use rig::completion::Message;
    use rig::message::ToolName;
    use rig::tool::{DynamicTool, ToolExecutionError, ToolOutput};
    use serde_json::json;
    use tokio::sync::mpsc;
    use tokio::sync::Notify;

    use agent_core::db::repository::Database;
    use agent_engine::tools::convert::ToolEntry;
    use agent_llm::provider::{ProviderBox, ToolRuntime, TurnOutcome};

    struct SlowProvider {
        started: Arc<Notify>,
        release: Arc<Notify>,
    }

    #[async_trait::async_trait]
    impl ProviderBox for SlowProvider {
        fn model_id(&self) -> &str {
            "slow-model"
        }

        async fn prompt(
            &self,
            _preamble: &str,
            _prompt: &str,
            _session_id: Option<&str>,
        ) -> Result<String> {
            self.started.notify_one();
            self.release.notified().await;
            Ok("slow".to_string())
        }

        async fn call_tool(
            &self,
            _preamble: &str,
            _prompt: &str,
            _tool_name: &str,
            _parameters: Value,
            _force: bool,
            _session_id: Option<&str>,
        ) -> Result<Value> {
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
            Err(AppError::Provider("not used in test".to_string()))
        }
    }

    fn slow_tool_entry(started: Arc<Notify>, release: Arc<Notify>) -> ToolEntry {
        let Ok(tool_name) = ToolName::new("slow_tool") else {
            panic!("invalid tool name");
        };
        let dynamic = DynamicTool::new(
            tool_name,
            "slow test tool",
            json!({ "type": "object", "properties": {} }),
            move |_args: Value| {
                let started = started.clone();
                let release = release.clone();
                Box::pin(async move {
                    started.notify_one();
                    release.notified().await;
                    Ok::<ToolOutput, ToolExecutionError>(ToolOutput::text("slow-ok"))
                })
            },
        );
        ToolEntry::from_dynamic(dynamic)
    }

    fn test_engine(
        tools: Arc<Mutex<ToolRegistry>>,
        providers: Arc<Mutex<ProviderRegistry>>,
    ) -> PipelineEngine {
        let db = match Database::new_test() {
            Ok(db) => db,
            Err(err) => panic!("in-memory db: {err}"),
        };
        let (tx, _rx) = mpsc::channel(16);
        PipelineEngine::new(tools, Arc::new(Mutex::new(db)), providers, tx)
    }

    #[tokio::test]
    async fn llm_step_releases_provider_lock_while_prompt_awaits() {
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let mut map: HashMap<String, Arc<dyn ProviderBox>> = HashMap::new();
        map.insert(
            "slow-model".to_string(),
            Arc::new(SlowProvider {
                started: started.clone(),
                release: release.clone(),
            }),
        );
        let providers = Arc::new(Mutex::new(ProviderRegistry::from_providers(
            map,
            Some("slow-model".to_string()),
        )));
        let engine = test_engine(Arc::new(Mutex::new(ToolRegistry::new())), providers.clone());
        let workflow = WorkflowDef {
            name: "llm-lock".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![StepDef::LlmCall {
                id: "llm".to_string(),
                prompt: "hi".to_string(),
                model_id: None,
                system_prompt: None,
                max_tokens: None,
                temperature: None,
                retry: None,
                on_error: "fail".to_string(),
                fallback_step_id: None,
                timeout_seconds: None,
            }],
        };
        let handle = tokio::spawn(async move { engine.run(&workflow).await });

        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap_or_else(|_| panic!("slow provider prompt never started"));

        let acquired = tokio::time::timeout(Duration::from_millis(200), providers.lock()).await;
        let lock_was_free = acquired.is_ok();
        drop(acquired);
        assert!(lock_was_free, "provider lock held during LLM prompt");

        release.notify_one();
        let joined = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .unwrap_or_else(|_| panic!("workflow did not finish"));
        let result = joined
            .unwrap_or_else(|e| panic!("workflow join error: {e}"))
            .unwrap_or_else(|e| panic!("workflow failed: {e}"));
        assert_eq!(result.get("llm").and_then(Value::as_str), Some("slow"));
    }

    #[tokio::test]
    async fn tool_step_releases_registry_lock_while_tool_awaits() {
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let mut registry = ToolRegistry::new();
        registry.register(
            "slow_tool",
            slow_tool_entry(started.clone(), release.clone()),
            true,
        );
        let tools = Arc::new(Mutex::new(registry));
        let providers = Arc::new(Mutex::new(ProviderRegistry::new(&[])));
        let engine = test_engine(tools.clone(), providers);
        let workflow = WorkflowDef {
            name: "tool-lock".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![StepDef::ToolCall {
                id: "tool".to_string(),
                tool: "slow_tool".to_string(),
                params: HashMap::new(),
                retry: None,
                on_error: "fail".to_string(),
                fallback_step_id: None,
                timeout_seconds: None,
            }],
        };
        let handle = tokio::spawn(async move { engine.run(&workflow).await });

        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap_or_else(|_| panic!("slow tool never started"));

        let acquired = tokio::time::timeout(Duration::from_millis(200), tools.lock()).await;
        let lock_was_free = acquired.is_ok();
        drop(acquired);
        assert!(
            lock_was_free,
            "tool registry lock held during tool execution"
        );

        release.notify_one();
        let joined = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .unwrap_or_else(|_| panic!("workflow did not finish"));
        let result = joined
            .unwrap_or_else(|e| panic!("workflow join error: {e}"))
            .unwrap_or_else(|e| panic!("workflow failed: {e}"));
        assert_eq!(result.get("tool").and_then(Value::as_str), Some("slow-ok"));
    }

    struct MockRunner;

    impl StepRunner for MockRunner {
        fn run_llm<'a>(
            &'a self,
            prompt: &'a str,
            system_prompt: Option<&'a str>,
            model_id: Option<&'a str>,
        ) -> crate::workflow::runner::BoxFuture<'a, Result<String>> {
            let summary = format!(
                "sys={} model={} prompt={}",
                system_prompt.unwrap_or(""),
                model_id.unwrap_or(""),
                prompt
            );
            Box::pin(async move { Ok(summary) })
        }

        fn run_tool<'a>(
            &'a self,
            tool: &'a str,
            params: Value,
            allowed: Option<&'a [String]>,
        ) -> crate::workflow::runner::BoxFuture<'a, Result<Value>> {
            let selected = allowed.map(|a| a.join(",")).unwrap_or_default();
            let tool = tool.to_string();
            Box::pin(
                async move { Ok(json!({ "tool": tool, "allowed": selected, "params": params })) },
            )
        }
    }

    #[tokio::test]
    async fn workflow_runs_through_injected_step_runner() {
        let db = match Database::new_test() {
            Ok(db) => db,
            Err(err) => panic!("in-memory db: {err}"),
        };
        let (tx, _rx) = mpsc::channel(16);
        let engine =
            PipelineEngine::with_runner(Arc::new(MockRunner), Arc::new(Mutex::new(db)), tx)
                .with_scope(Some(vec!["read".to_string()]));
        let workflow = WorkflowDef {
            name: "mock-runner".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![
                StepDef::ToolCall {
                    id: "tool".to_string(),
                    tool: "read".to_string(),
                    params: HashMap::from([("path".to_string(), json!("a.rs"))]),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
                StepDef::LlmCall {
                    id: "llm".to_string(),
                    prompt: "hi".to_string(),
                    model_id: Some("m1".to_string()),
                    system_prompt: Some("sys".to_string()),
                    max_tokens: None,
                    temperature: None,
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
            ],
        };
        let results = engine
            .run(&workflow)
            .await
            .unwrap_or_else(|e| panic!("workflow failed: {e}"));
        assert_eq!(
            results
                .get("tool")
                .and_then(|v| v.get("tool"))
                .and_then(Value::as_str),
            Some("read")
        );
        assert_eq!(
            results
                .get("tool")
                .and_then(|v| v.get("allowed"))
                .and_then(Value::as_str),
            Some("read")
        );
        assert_eq!(
            results.get("llm").and_then(Value::as_str),
            Some("sys=sys model=m1 prompt=hi")
        );
    }

    #[tokio::test]
    async fn run_with_id_persists_success_step_progress() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(MockRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "progress-success".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![
                StepDef::ToolCall {
                    id: "tool".to_string(),
                    tool: "read".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
                StepDef::LlmCall {
                    id: "llm".to_string(),
                    prompt: "hi".to_string(),
                    model_id: None,
                    system_prompt: None,
                    max_tokens: None,
                    temperature: None,
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
            ],
        };
        let (run_id, results) = engine
            .run_with_id(&workflow)
            .await
            .unwrap_or_else(|e| panic!("workflow failed: {e}"));
        assert!(!run_id.is_empty());
        assert!(results.contains_key("tool"));
        let record = {
            let db = db.lock().await;
            db.get_workflow_run(&run_id)
                .unwrap_or_else(|e| panic!("query run: {e}"))
                .unwrap_or_else(|| panic!("run {run_id} missing"))
        };
        assert_eq!(record.status, "completed");
        let progress: Vec<StepProgress> = serde_json::from_str(
            record
                .step_progress
                .as_deref()
                .unwrap_or_else(|| panic!("missing step_progress")),
        )
        .unwrap_or_else(|e| panic!("parse progress: {e}"));
        let ids: Vec<&str> = progress.iter().map(|p| p.step_id.as_str()).collect();
        assert_eq!(ids, vec!["tool", "llm"]);
        assert!(progress.iter().all(|p| p.status == "completed"));
    }

    #[tokio::test]
    async fn condition_step_records_progress() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(MockRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "progress-condition".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![StepDef::Condition {
                id: "gate".to_string(),
                condition: "true".to_string(),
                on_false: "end".to_string(),
            }],
        };
        let (run_id, results) = engine
            .run_with_id(&workflow)
            .await
            .unwrap_or_else(|e| panic!("workflow failed: {e}"));
        assert_eq!(results.get("gate"), Some(&Value::Bool(true)));
        let record = {
            let db = db.lock().await;
            db.get_workflow_run(&run_id)
                .unwrap_or_else(|e| panic!("query run: {e}"))
                .unwrap_or_else(|| panic!("run {run_id} missing"))
        };
        assert_eq!(record.status, "completed");
        let progress: Vec<StepProgress> = serde_json::from_str(
            record
                .step_progress
                .as_deref()
                .unwrap_or_else(|| panic!("missing step_progress")),
        )
        .unwrap_or_else(|e| panic!("parse progress: {e}"));
        assert_eq!(progress.len(), 1);
        assert_eq!(progress[0].step_id, "gate");
        assert_eq!(progress[0].status, "completed");
        assert_eq!(progress[0].result_summary.as_deref(), Some("true"));
    }

    async fn progress_record(
        db: &Arc<Mutex<Database>>,
        run_id: &str,
    ) -> (String, Vec<StepProgress>) {
        let record = {
            let db = db.lock().await;
            db.get_workflow_run(run_id)
                .unwrap_or_else(|e| panic!("query run: {e}"))
                .unwrap_or_else(|| panic!("run {run_id} missing"))
        };
        let progress: Vec<StepProgress> = record
            .step_progress
            .as_deref()
            .map(|raw| serde_json::from_str(raw).unwrap_or_else(|e| panic!("parse progress: {e}")))
            .unwrap_or_default();
        (record.status, progress)
    }

    #[tokio::test]
    async fn on_error_skip_and_continue_record_failure_and_continue() {
        for policy in ["skip", "continue"] {
            let db = Arc::new(Mutex::new(
                Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
            ));
            let (tx, _rx) = mpsc::channel(16);
            let engine = PipelineEngine::with_runner(Arc::new(FailOnToolRunner), db.clone(), tx);
            let workflow = WorkflowDef {
                name: format!("on-error-{policy}"),
                description: String::new(),
                trigger: TriggerDef::Manual,
                steps: vec![
                    StepDef::ToolCall {
                        id: "first".to_string(),
                        tool: "fail".to_string(),
                        params: HashMap::new(),
                        retry: None,
                        on_error: policy.to_string(),
                        fallback_step_id: None,
                        timeout_seconds: None,
                    },
                    StepDef::ToolCall {
                        id: "second".to_string(),
                        tool: "ok".to_string(),
                        params: HashMap::new(),
                        retry: None,
                        on_error: "fail".to_string(),
                        fallback_step_id: None,
                        timeout_seconds: None,
                    },
                ],
            };
            let (run_id, results) = engine
                .run_with_id(&workflow)
                .await
                .unwrap_or_else(|e| panic!("{policy} should continue: {e}"));
            assert!(results.contains_key("second"));
            let (status, progress) = progress_record(&db, &run_id).await;
            assert_eq!(status, "completed");
            assert_eq!(progress.len(), 2);
            assert_eq!(progress[0].step_id, "first");
            assert_eq!(progress[0].status, "failed");
            assert!(progress[0].error.as_deref().unwrap_or("").contains("boom"));
            assert_eq!(progress[1].step_id, "second");
            assert_eq!(progress[1].status, "completed");
        }
    }

    #[tokio::test]
    async fn on_error_fallback_jumps_to_target_step() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(FailOnToolRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "on-error-fallback".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![
                StepDef::ToolCall {
                    id: "risky".to_string(),
                    tool: "fail".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fallback".to_string(),
                    fallback_step_id: Some("recover".to_string()),
                    timeout_seconds: None,
                },
                StepDef::ToolCall {
                    id: "skipped".to_string(),
                    tool: "ok".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
                StepDef::ToolCall {
                    id: "recover".to_string(),
                    tool: "ok".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
            ],
        };
        let (run_id, results) = engine
            .run_with_id(&workflow)
            .await
            .unwrap_or_else(|e| panic!("fallback should complete: {e}"));
        assert!(results.contains_key("recover"));
        assert!(!results.contains_key("skipped"));
        let (status, progress) = progress_record(&db, &run_id).await;
        assert_eq!(status, "completed");
        let ids: Vec<&str> = progress.iter().map(|p| p.step_id.as_str()).collect();
        assert_eq!(ids, vec!["risky", "recover"]);
        assert_eq!(progress[0].status, "failed");
        assert_eq!(progress[1].status, "completed");
    }

    #[tokio::test]
    async fn on_error_fallback_without_valid_target_fails_run() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(FailOnToolRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "on-error-fallback-missing".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![StepDef::ToolCall {
                id: "risky".to_string(),
                tool: "fail".to_string(),
                params: HashMap::new(),
                retry: None,
                on_error: "fallback".to_string(),
                fallback_step_id: None,
                timeout_seconds: None,
            }],
        };
        let result = engine.run_with_id(&workflow).await;
        assert!(result.is_err());
        let record = {
            let db = db.lock().await;
            db.list_workflow_runs(10)
                .unwrap_or_else(|e| panic!("list runs: {e}"))
                .into_iter()
                .find(|r| r.workflow_name == "on-error-fallback-missing")
                .unwrap_or_else(|| panic!("run missing"))
        };
        assert_eq!(record.status, "failed");
    }

    #[tokio::test]
    async fn condition_on_false_fail_marks_run_failed() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(MockRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "condition-fail".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![StepDef::Condition {
                id: "gate".to_string(),
                condition: "false".to_string(),
                on_false: "fail".to_string(),
            }],
        };
        let result = engine.run_with_id(&workflow).await;
        assert!(result.is_err());
        let record = {
            let db = db.lock().await;
            db.list_workflow_runs(10)
                .unwrap_or_else(|e| panic!("list runs: {e}"))
                .into_iter()
                .find(|r| r.workflow_name == "condition-fail")
                .unwrap_or_else(|| panic!("run missing"))
        };
        assert_eq!(record.status, "failed");
        assert!(record.error.as_deref().unwrap_or("").contains("gate"));
    }

    #[tokio::test]
    async fn condition_on_false_continue_runs_next_step() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(MockRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "condition-continue".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![
                StepDef::Condition {
                    id: "gate".to_string(),
                    condition: "false".to_string(),
                    on_false: "continue".to_string(),
                },
                StepDef::ToolCall {
                    id: "after".to_string(),
                    tool: "read".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
            ],
        };
        let (run_id, results) = engine
            .run_with_id(&workflow)
            .await
            .unwrap_or_else(|e| panic!("continue should complete: {e}"));
        assert!(results.contains_key("after"));
        let (status, progress) = progress_record(&db, &run_id).await;
        assert_eq!(status, "completed");
        assert_eq!(progress.len(), 2);
    }

    #[tokio::test]
    async fn condition_on_false_jump_skips_intermediate_steps() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(MockRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "condition-jump".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![
                StepDef::Condition {
                    id: "gate".to_string(),
                    condition: "false".to_string(),
                    on_false: "recover".to_string(),
                },
                StepDef::ToolCall {
                    id: "skipped".to_string(),
                    tool: "read".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
                StepDef::ToolCall {
                    id: "recover".to_string(),
                    tool: "write".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
            ],
        };
        let (run_id, results) = engine
            .run_with_id(&workflow)
            .await
            .unwrap_or_else(|e| panic!("jump should complete: {e}"));
        assert!(results.contains_key("recover"));
        assert!(!results.contains_key("skipped"));
        let (status, progress) = progress_record(&db, &run_id).await;
        assert_eq!(status, "completed");
        let ids: Vec<&str> = progress.iter().map(|p| p.step_id.as_str()).collect();
        assert_eq!(ids, vec!["gate", "recover"]);
    }

    struct FailOnToolRunner;

    impl StepRunner for FailOnToolRunner {
        fn run_llm<'a>(
            &'a self,
            _prompt: &'a str,
            _system_prompt: Option<&'a str>,
            _model_id: Option<&'a str>,
        ) -> crate::workflow::runner::BoxFuture<'a, Result<String>> {
            Box::pin(async move { Ok("ok".to_string()) })
        }

        fn run_tool<'a>(
            &'a self,
            tool: &'a str,
            _params: Value,
            _allowed: Option<&'a [String]>,
        ) -> crate::workflow::runner::BoxFuture<'a, Result<Value>> {
            if tool == "fail" {
                Box::pin(async move { Err(AppError::Tool("boom".to_string())) })
            } else {
                Box::pin(async move { Ok(Value::String("ok".to_string())) })
            }
        }
    }

    #[tokio::test]
    async fn failed_step_persists_progress_including_prior_successes() {
        let db = Arc::new(Mutex::new(
            Database::new_test().unwrap_or_else(|e| panic!("in-memory db: {e}")),
        ));
        let (tx, _rx) = mpsc::channel(16);
        let engine = PipelineEngine::with_runner(Arc::new(FailOnToolRunner), db.clone(), tx);
        let workflow = WorkflowDef {
            name: "progress-failure".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![
                StepDef::ToolCall {
                    id: "first".to_string(),
                    tool: "ok".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
                StepDef::ToolCall {
                    id: "second".to_string(),
                    tool: "fail".to_string(),
                    params: HashMap::new(),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
            ],
        };
        let result = engine.run(&workflow).await;
        assert!(result.is_err());
        let record = {
            let db = db.lock().await;
            db.list_workflow_runs(10)
                .unwrap_or_else(|e| panic!("list runs: {e}"))
                .into_iter()
                .find(|r| r.workflow_name == "progress-failure")
                .unwrap_or_else(|| panic!("run missing"))
        };
        assert_eq!(record.status, "failed");
        let progress: Vec<StepProgress> = serde_json::from_str(
            record
                .step_progress
                .as_deref()
                .unwrap_or_else(|| panic!("missing step_progress")),
        )
        .unwrap_or_else(|e| panic!("parse progress: {e}"));
        assert_eq!(progress.len(), 2);
        assert_eq!(progress[0].step_id, "first");
        assert_eq!(progress[0].status, "completed");
        assert_eq!(progress[1].step_id, "second");
        assert_eq!(progress[1].status, "failed");
        assert!(progress[1].error.as_deref().unwrap_or("").contains("boom"));
    }

    #[tokio::test]
    async fn workflow_renders_injected_vars_and_secrets() {
        let db = match Database::new_test() {
            Ok(db) => db,
            Err(err) => panic!("in-memory db: {err}"),
        };
        let (tx, _rx) = mpsc::channel(16);
        let engine =
            PipelineEngine::with_runner(Arc::new(MockRunner), Arc::new(Mutex::new(db)), tx)
                .with_vars(HashMap::from([(
                    "EMAIL_TO".to_string(),
                    "ops@example.com".to_string(),
                )]))
                .with_secrets(HashMap::from([(
                    "API_KEY".to_string(),
                    "sk-test-secret".to_string(),
                )]));
        let workflow = WorkflowDef {
            name: "vars-secrets".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: vec![
                StepDef::ToolCall {
                    id: "send".to_string(),
                    tool: "send_mail".to_string(),
                    params: HashMap::from([
                        ("to".to_string(), json!("{{ vars.EMAIL_TO }}")),
                        ("token".to_string(), json!("{{ secrets.API_KEY }}")),
                    ]),
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
                StepDef::LlmCall {
                    id: "summarize".to_string(),
                    prompt: "token={{ secrets.API_KEY }} to={{ vars.EMAIL_TO }}".to_string(),
                    model_id: None,
                    system_prompt: None,
                    max_tokens: None,
                    temperature: None,
                    retry: None,
                    on_error: "fail".to_string(),
                    fallback_step_id: None,
                    timeout_seconds: None,
                },
            ],
        };
        let results = engine
            .run(&workflow)
            .await
            .unwrap_or_else(|e| panic!("workflow failed: {e}"));
        assert_eq!(
            results
                .get("send")
                .and_then(|v| v.get("params"))
                .and_then(|v| v.get("to"))
                .and_then(Value::as_str),
            Some("ops@example.com")
        );
        assert_eq!(
            results
                .get("send")
                .and_then(|v| v.get("params"))
                .and_then(|v| v.get("token"))
                .and_then(Value::as_str),
            Some("sk-test-secret")
        );
        assert_eq!(
            results.get("summarize").and_then(Value::as_str),
            Some("sys= model= prompt=token=sk-test-secret to=ops@example.com")
        );
    }
}
