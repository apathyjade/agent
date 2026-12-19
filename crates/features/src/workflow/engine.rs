//! 工作流执行引擎。
//!
//! 按顺序执行 YAML 定义的步骤，把每步状态通过 `event_tx` 推给前端，并把
//! 运行记录写进数据库。步骤失败会立即终止整次运行；`on_error: skip` 的
//! 步骤在重试耗尽后返回 `Null` 而不是中断。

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

/// 单个工作流允许的最大步骤数，防止配置错误导致无限执行。
const MAX_STEPS: usize = 50;
/// 步骤结果摘要写入事件时保留的字符数（按字符而非字节，避免切断中文）。
const SUMMARY_CHARS: usize = 100;

/// 执行工作流定义，只依赖注入的 [`StepRunner`] 与数据库句柄。
pub struct PipelineEngine {
    runner: Arc<dyn StepRunner>,
    db: Arc<Mutex<agent_core::db::repository::Database>>,
    event_tx: tokio::sync::mpsc::Sender<StepProgress>,
    /// 本次运行的免确认工具勾选列表；`None` 表示不限制（仍按运行时策略确认）。
    allowed_tools: Option<Vec<String>>,
}

impl PipelineEngine {
    /// 用共享注册表句柄构造引擎（内部包装为 [`RegistryStepRunner`]）；
    /// `event_tx` 用于向调用方推送步骤进度。
    pub fn new(
        tools: Arc<Mutex<ToolRegistry>>,
        db: Arc<Mutex<agent_core::db::repository::Database>>,
        providers: Arc<Mutex<ProviderRegistry>>,
        event_tx: tokio::sync::mpsc::Sender<StepProgress>,
    ) -> Self {
        let runner: Arc<dyn StepRunner> = Arc::new(RegistryStepRunner::new(tools, providers));
        Self::with_runner(runner, db, event_tx)
    }

    /// 注入自定义步骤执行器（测试或上层会话装配使用）。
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
        }
    }

    /// 收窄本次运行的可用工具；`None` 表示不限制。
    pub fn with_scope(mut self, allowed_tools: Option<Vec<String>>) -> Self {
        self.allowed_tools = allowed_tools;
        self
    }

    /// 注入按需解析钩子；解析在获取注册表锁之前调用，避免互锁。
    pub fn with_resolver(self, resolver: Arc<dyn ToolResolver>) -> Self {
        self.runner.set_resolver(resolver);
        self
    }

    /// 执行整条工作流，返回按步骤 id 索引的结果。
    ///
    /// 开始时会插入一条 `running` 运行记录；成功结束后改写为 `completed`，
    /// 任一步失败则改写为 `failed` 并返回该错误。
    pub async fn run(&self, workflow: &WorkflowDef) -> Result<HashMap<String, Value>> {
        let run_id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        let trigger_type = match &workflow.trigger {
            TriggerDef::Manual => "manual".to_string(),
            TriggerDef::Cron { .. } => "cron".to_string(),
            TriggerDef::FileWatch { .. } => "file_watch".to_string(),
        };

        self.insert_run_record(workflow, &run_id, trigger_type, &now)
            .await;

        let mut step_results: HashMap<String, Value> = HashMap::new();
        // 工作流变量与密钥用于模板渲染，当前由调用方在外部注入。
        let workflow_vars: HashMap<String, String> = HashMap::new();
        let workflow_secrets: HashMap<String, String> = HashMap::new();
        let mut step_progress_list: Vec<StepProgress> = Vec::new();

        for (i, step) in workflow.steps.iter().enumerate() {
            if i >= MAX_STEPS {
                return Err(AppError::Tool(format!(
                    "Workflow exceeded max steps ({MAX_STEPS})"
                )));
            }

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
                    timeout_seconds,
                } => {
                    let rendered_params = self.render_params(
                        params,
                        &step_results,
                        &workflow_vars,
                        &workflow_secrets,
                    );

                    let result = self
                        .execute_with_retry(id, retry, on_error, *timeout_seconds, || {
                            let runner = self.runner.clone();
                            let allowed = self.allowed_tools.clone();
                            let tool = tool.clone();
                            let params = rendered_params.clone();
                            async move { runner.run_tool(&tool, params, allowed.as_deref()).await }
                        })
                        .await;

                    match result {
                        Ok(val) => {
                            self.emit_step_completed(id, start, &val).await;
                            step_results.insert(id.clone(), val);
                        }
                        Err(e) => {
                            self.record_step_failure(
                                &run_id,
                                id,
                                start,
                                &e,
                                &mut step_progress_list,
                                &step_results,
                            )
                            .await;
                            return Err(e);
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
                    timeout_seconds,
                } => {
                    let rendered = WorkflowDef::render_template(
                        prompt,
                        &step_results,
                        &workflow_vars,
                        &workflow_secrets,
                    );

                    let result = self
                        .execute_with_retry(id, retry, on_error, *timeout_seconds, || {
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
                            self.emit_step_completed(id, start, &val).await;
                            step_results.insert(id.clone(), val);
                        }
                        Err(e) => {
                            self.record_step_failure(
                                &run_id,
                                id,
                                start,
                                &e,
                                &mut step_progress_list,
                                &step_results,
                            )
                            .await;
                            return Err(e);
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
                        &step_results,
                        &workflow_vars,
                        &workflow_secrets,
                    );
                    let trimmed = rendered.trim().to_lowercase();
                    let is_truthy = !rendered.is_empty()
                        && !matches!(trimmed.as_str(), "false" | "no" | "0" | "" | "null");
                    let summary = if is_truthy { "true" } else { "false" }.to_string();
                    self.emit_progress(
                        id,
                        "completed",
                        Some(start.elapsed().as_millis() as u64),
                        None,
                        Some(summary),
                    )
                    .await;
                    step_results.insert(id.clone(), Value::Bool(is_truthy));
                    if !is_truthy && on_false == "end" {
                        break;
                    }
                }
            }
        }

        // 成功结束：写入完整步骤进度。
        let step_progress_json = serde_json::to_string(&step_progress_list).ok();
        let db = self.db.lock().await;
        let _ = db.update_workflow_run_status(
            &run_id,
            "completed",
            None,
            &step_results,
            step_progress_json.as_deref(),
        );

        Ok(step_results)
    }

    /// 插入一条 `running` 状态的运行记录；持久化失败只记日志，不阻断执行。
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

    /// 推送一次步骤状态；接收端已关闭时静默忽略。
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

    /// 推送步骤成功事件，并把结果值截断成摘要。
    async fn emit_step_completed(&self, step_id: &str, start: Instant, value: &Value) {
        let summary = value
            .as_str()
            .map(|s| agent_core::util::truncate_chars(s, SUMMARY_CHARS).to_string());
        self.emit_progress(
            step_id,
            "completed",
            Some(start.elapsed().as_millis() as u64),
            None,
            summary,
        )
        .await;
    }

    /// 记录失败步骤：推入本地进度列表并把运行记录改写为 `failed`。
    async fn record_step_failure(
        &self,
        run_id: &str,
        step_id: &str,
        start: Instant,
        error: &AppError,
        step_progress_list: &mut Vec<StepProgress>,
        step_results: &HashMap<String, Value>,
    ) {
        step_progress_list.push(StepProgress {
            step_id: step_id.to_string(),
            status: "failed".to_string(),
            duration_ms: Some(start.elapsed().as_millis() as u64),
            error: Some(error.to_string()),
            result_summary: None,
        });
        let db = self.db.lock().await;
        let _ = db.update_workflow_run_status(
            run_id,
            "failed",
            Some(&error.to_string()),
            step_results,
            None,
        );
    }

    /// 按重试配置执行单个步骤，支持超时。
    ///
    /// 重试耗尽后，`on_error: skip` 返回 `Null`，其他值返回最后一次错误。
    async fn execute_with_retry<F, Fut>(
        &self,
        step_id: &str,
        retry: &Option<crate::workflow::models::RetryConfig>,
        on_error: &str,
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

        match on_error {
            "skip" => Ok(Value::Null),
            _ => Err(last_err.unwrap_or_else(|| {
                AppError::Tool(format!("Step '{}' failed with unknown error", step_id))
            })),
        }
    }

    /// 对工具参数里的字符串值做模板渲染，非字符串值原样透传。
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

/// 取出步骤的 id；三种步骤定义都要求 `id`。
fn step_id_of(step: &StepDef) -> String {
    match step {
        StepDef::ToolCall { id, .. } => id.clone(),
        StepDef::LlmCall { id, .. } => id.clone(),
        StepDef::Condition { id, .. } => id.clone(),
    }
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

    /// 可控的慢 provider：prompt 发出 started 后等待 release 才返回。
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

        async fn prompt_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
        ) -> Result<TurnOutcome> {
            Err(AppError::Provider("not used in test".to_string()))
        }

        async fn chat_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &[Message],
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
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

        async fn stream_with_tools(
            &self,
            _preamble: &str,
            _prompt: &str,
            _history: &[Message],
            _tools: ToolRuntime,
            _max_turns: usize,
            _session_id: Option<&str>,
        ) -> Result<StreamingResult> {
            Err(AppError::Provider("not used in test".to_string()))
        }
    }

    /// 可控的慢工具：执行时发出 started 后等待 release 才返回。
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

    /// 注入执行器：引擎不接触任何注册表，步骤结果完全由 runner 决定。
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
}
