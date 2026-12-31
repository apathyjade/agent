use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::Mutex;

use crate::config::AppConfig;
use agent_core::db::repository::Database;
use agent_engine::fast_loop::CancelToken;
use agent_engine::tools::registry::{ToolRegistry, ToolResolver};
use agent_engine::tools::shell_process::ShellProcesses;
use agent_features::mcp::config::on_demand_config;
use agent_features::mcp::McpServerManager;
use agent_features::memory::MemoryService;
use agent_features::persona::PersonaManager;
use agent_features::session::lifecycle::LifecycleManager;
use agent_features::skills::SkillsService;
use agent_llm::provider::ProviderRegistry;
use agent_runtime::toolchain::RuntimeServices;

pub use agent_core::paths::Paths;

pub struct AppState {
    pub paths: Paths,
    pub events: Arc<dyn agent_core::events::EventSink>,
    pub db: Arc<Mutex<Database>>,
    pub config: Arc<Mutex<AppConfig>>,
    pub providers: Arc<Mutex<ProviderRegistry>>,
    pub tools: Arc<Mutex<ToolRegistry>>,
    pub skills: Arc<SkillsService>,
    pub memory: MemoryService,
    pub persona: PersonaManager,
    pub mcp: Arc<McpServerManager>,
    pub tool_resolver: Arc<dyn ToolResolver>,
    pub toolchain: RuntimeServices,
    pub lifecycle: LifecycleManager,
    pub approval: Arc<agent_engine::tools::approval::ToolApprovalService>,
    pub clarification: Arc<agent_engine::clarify::ClarificationBroker>,
    pub turn_logs: Arc<TurnLogBook>,
    pub llm_traces: Arc<TurnTraceBook>,
    pub agents: Arc<std::sync::RwLock<Arc<agent_engine::agents_catalog::agent_def::AgentCatalog>>>,
    pub agents_project_root: PathBuf,
    pub agents_global_root: PathBuf,
    pub background: Arc<crate::subagent_runner::BackgroundRuns>,
    pub shell_processes: Arc<ShellProcesses>,
    pub prompts: agent_core::prompts::PromptStore,
    pub prompts_global_root: PathBuf,
    pub prompts_project_root: PathBuf,
    pub overview: Arc<crate::overview::OverviewService>,
    pub workflow_scheduler: Arc<crate::workflow_scheduler::WorkflowScheduler>,
    workflow_task: StdMutex<Option<tokio::task::JoinHandle<()>>>,
    lifecycle_task: StdMutex<Option<tokio::task::JoinHandle<()>>>,
    watchers: StdMutex<Vec<agent_features::file_watch::WatcherHandle>>,
}

impl AppState {
    pub fn new(
        events: Arc<dyn agent_core::events::EventSink>,
        paths: Paths,
    ) -> agent_core::error::Result<Self> {
        let db = Database::open_at(paths.data_dir.join("agent.db"))?;
        let paused_workflows: Vec<String> = db
            .get_setting("workflow_paused_schedules")
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let config = AppConfig::load_from(&paths.config_dir)?;
        let models = config.resolved_model_configs();
        let approval = Arc::new(agent_engine::tools::approval::ToolApprovalService::new(
            events.clone(),
            agent_llm::provider::ToolPolicy::default(),
        ));
        let clarification = Arc::new(agent_engine::clarify::ClarificationBroker::new(
            events.clone(),
        ));
        let mut providers = ProviderRegistry::new_with_approval(&models, Some(approval.clone()));
        providers.set_default_model_id(config.default_model_id(&models).as_deref());
        let providers_arc = Arc::new(Mutex::new(providers));
        let workspace_root = db
            .get_setting("default_workspace")
            .ok()
            .flatten()
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| crate::config::fallback_workspace_dir(&paths));
        let global_agents = paths.config_dir.join("agents");
        let project_agents = workspace_root.join("agents");
        let agent_catalog = Arc::new(agent_features::agents::discovery::load_catalog(
            &project_agents,
            &global_agents,
        ));
        let agents = Arc::new(std::sync::RwLock::new(agent_catalog));
        let prompts_global_root = paths.config_dir.clone();
        let prompts_project_root = workspace_root.clone();
        let prompts =
            agent_core::prompts::new_store(Some(&prompts_global_root), Some(&prompts_project_root));
        let background = Arc::new(crate::subagent_runner::BackgroundRuns::new());
        let shell_processes = {
            let notify_events = events.clone();
            Arc::new(
                ShellProcesses::new(paths.data_dir.join("shell-logs")).with_notify(Arc::new(
                    move |event| {
                        agent_core::events::emit_serde(
                            &*notify_events,
                            agent_protocol::events::SHELL_PROCESS_CHANGED,
                            None,
                            None,
                            &event,
                        );
                    },
                )),
            )
        };
        let db_arc = Arc::new(Mutex::new(db));
        let overview = crate::overview::OverviewService::new(
            &paths.data_dir,
            providers_arc.clone(),
            prompts.clone(),
            db_arc.clone(),
        );
        let tools_arc = {
            let mut registry = ToolRegistry::new();
            registry.apply_builtin_enabled(&config.enabled_tools);
            registry.set_root(Some(workspace_root));
            registry.set_gate(approval.clone());
            registry.set_approval_service(approval.clone());
            registry.set_subagent_runner(background.clone());
            registry.set_shell_processes(shell_processes.clone());
            registry.set_project_overview_provider(overview.clone());
            Arc::new(Mutex::new(registry))
        };

        let persona = PersonaManager::new(db_arc.clone());
        let lifecycle = LifecycleManager::new(db_arc.clone(), providers_arc.clone());

        let toolchain = RuntimeServices::new(config.runtime_options())?;
        let (audit_tx, audit_rx) = tokio::sync::mpsc::unbounded_channel();
        let mcp = Arc::new(
            McpServerManager::new(tools_arc.clone())
                .with_runtime_manager(toolchain.manager.clone())
                .with_audit_sender(audit_tx),
        );
        if tokio::runtime::Handle::try_current().is_ok() {
            crate::mcp::spawn_audit_consumer(db_arc.clone(), audit_rx);
        }
        let config = Arc::new(Mutex::new(config));
        let tool_resolver: Arc<dyn ToolResolver> = Arc::new(McpOnDemandResolver {
            config: config.clone(),
            mcp: mcp.clone(),
            tools: tools_arc.clone(),
            db: db_arc.clone(),
        });

        let memory = MemoryService::new(
            tools_arc.clone(),
            paths.config_dir.clone(),
            Some(tool_resolver.clone()),
        );
        if let Ok(mut registry) = tools_arc.try_lock() {
            registry.set_memory_writer(Arc::new(crate::memory::StateMemoryWriter {
                config: config.clone(),
                memory: memory.clone(),
            }));
        } else {
            log::warn!("tool registry busy during memory writer injection");
        }

        let turn_logs = Arc::new(TurnLogBook::new(events.clone()));
        let llm_traces = turn_logs.traces();

        Ok(Self {
            paths,
            events: events.clone(),
            db: db_arc,
            config,
            providers: providers_arc,
            tools: tools_arc,
            skills: Arc::new(SkillsService::new()),
            memory,
            persona,
            mcp,
            tool_resolver,
            toolchain,
            lifecycle,
            approval,
            clarification,
            turn_logs,
            llm_traces,
            agents,
            agents_project_root: project_agents,
            agents_global_root: global_agents,
            background,
            shell_processes,
            prompts,
            prompts_global_root,
            prompts_project_root,
            overview,
            workflow_scheduler: Arc::new(
                crate::workflow_scheduler::WorkflowScheduler::with_paused(paused_workflows),
            ),
            workflow_task: StdMutex::new(None),
            lifecycle_task: StdMutex::new(None),
            watchers: StdMutex::new(Vec::new()),
        })
    }

    pub fn new_shared(
        events: Arc<dyn agent_core::events::EventSink>,
        paths: Paths,
    ) -> agent_core::error::Result<Arc<Self>> {
        let state = Arc::new(Self::new(events, paths)?);
        state.background.attach(&state);
        Ok(state)
    }

    pub fn spawn_agents_watcher(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let mut handle = agent_features::agents::watch::spawn_watcher(
            self.agents_project_root.clone(),
            self.agents_global_root.clone(),
            Arc::new(move |catalog| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                let written = state.agents.write();
                match written {
                    Ok(mut guard) => {
                        let count = catalog.entries().len();
                        *guard = catalog;
                        log::info!("agent catalog reloaded: {count} definitions");
                    }
                    Err(_) => log::warn!("agent catalog lock is poisoned; reload skipped"),
                };
            }),
        );
        match self.watchers.lock() {
            Ok(mut watchers) => watchers.push(handle),
            Err(_) => {
                log::warn!("watcher handle lock is poisoned; stopping agent watcher");
                handle.stop();
            }
        }
    }

    pub fn prompt_catalog(&self) -> Arc<agent_core::prompts::PromptCatalog> {
        agent_core::prompts::snapshot(&self.prompts)
    }

    pub fn reload_prompts(&self) -> Arc<agent_core::prompts::PromptCatalog> {
        let catalog = Arc::new(agent_core::prompts::PromptCatalog::load(
            Some(&self.prompts_global_root),
            Some(&self.prompts_project_root),
        ));
        match self.prompts.write() {
            Ok(mut guard) => *guard = catalog.clone(),
            Err(_) => log::warn!("prompt catalog lock is poisoned; reload skipped"),
        }
        catalog
    }

    pub fn reload_agents(&self) -> Arc<agent_engine::agents_catalog::agent_def::AgentCatalog> {
        let catalog = Arc::new(agent_features::agents::discovery::load_catalog(
            &self.agents_project_root,
            &self.agents_global_root,
        ));
        match self.agents.write() {
            Ok(mut guard) => *guard = catalog.clone(),
            Err(_) => log::warn!("agent catalog lock is poisoned; reload skipped"),
        }
        catalog
    }

    pub fn notify_prompts_updated(&self) {
        self.events
            .emit("prompt_catalog_updated", None, None, serde_json::json!({}));
    }

    pub fn spawn_prompts_watcher(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let mut handle = agent_features::prompts::watch::spawn_prompts_watcher(
            self.prompts_project_root.clone(),
            self.prompts_global_root.clone(),
            Arc::new(move |catalog| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                match state.prompts.write() {
                    Ok(mut guard) => {
                        *guard = catalog;
                        state.notify_prompts_updated();
                    }
                    Err(_) => log::warn!("prompt catalog lock is poisoned; reload skipped"),
                };
            }),
        );
        match self.watchers.lock() {
            Ok(mut watchers) => watchers.push(handle),
            Err(_) => {
                log::warn!("watcher handle lock is poisoned; stopping prompt watcher");
                handle.stop();
            }
        }
    }

    pub fn spawn_workflow_scheduler(self: &Arc<Self>) {
        let mut slot = match self.workflow_task.lock() {
            Ok(guard) => guard,
            Err(_) => {
                log::warn!("workflow scheduler task lock is poisoned");
                return;
            }
        };
        if slot.is_some() {
            return;
        }
        let Some(mut events_rx) = self.workflow_scheduler.take_events_receiver() else {
            log::warn!("workflow scheduler events receiver already taken");
            return;
        };
        let weak = Arc::downgrade(self);
        let handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        let Some(state) = weak.upgrade() else {
                            break;
                        };
                        crate::workflow::scheduler_tick(&state).await;
                    }
                    Some(paths) = events_rx.recv() => {
                        let Some(state) = weak.upgrade() else {
                            break;
                        };
                        crate::workflow::dispatch_file_watch_events(&state, &paths);
                    }
                }
            }
        });
        *slot = Some(handle);
    }

    pub fn shutdown_workflow_scheduler(&self) {
        match self.workflow_task.lock() {
            Ok(mut slot) => {
                if let Some(handle) = slot.take() {
                    handle.abort();
                }
            }
            Err(poisoned) => {
                if let Some(handle) = poisoned.into_inner().take() {
                    handle.abort();
                }
            }
        }
        self.workflow_scheduler.stop_file_watchers();
    }

    pub fn spawn_lifecycle_scheduler(self: &Arc<Self>) {
        let mut slot = match self.lifecycle_task.lock() {
            Ok(guard) => guard,
            Err(_) => {
                log::warn!("lifecycle scheduler task lock is poisoned");
                return;
            }
        };
        if slot.is_some() {
            return;
        }
        let weak = Arc::downgrade(self);
        let handle = tokio::spawn(async move {
            let Some(state) = weak.upgrade() else {
                return;
            };
            state.lifecycle.load_config().await;
            if let Err(error) =
                agent_features::session::lifecycle::archiver::run_archive_check(&state.lifecycle)
                    .await
            {
                log::error!("Failed to run archive check: {}", error);
            }
            drop(state);
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                interval.tick().await;
                let Some(state) = weak.upgrade() else {
                    break;
                };
                if let Err(error) = agent_features::session::lifecycle::archiver::run_archive_check(
                    &state.lifecycle,
                )
                .await
                {
                    log::error!("Failed to run archive check: {}", error);
                }
            }
        });
        *slot = Some(handle);
    }

    pub fn shutdown_lifecycle_scheduler(&self) {
        match self.lifecycle_task.lock() {
            Ok(mut slot) => {
                if let Some(handle) = slot.take() {
                    handle.abort();
                }
            }
            Err(poisoned) => {
                if let Some(handle) = poisoned.into_inner().take() {
                    handle.abort();
                }
            }
        }
    }

    pub fn shutdown_watchers(&self) {
        let handles = match self.watchers.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
        };
        for mut handle in handles {
            handle.stop();
        }
        self.shutdown_workflow_scheduler();
        self.shutdown_lifecycle_scheduler();
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.shutdown_watchers();
    }
}

const TURN_LOG_MAX_ENTRIES: usize = 200;
const TURN_LOG_MAX_DETAIL_BYTES: usize = 8 * 1024;
const TURN_LOG_MAX_JSON_BYTES: usize = 512 * 1024;

struct LlmTraceBuffer {
    session_id: String,
    emit: bool,
    seq: i64,
    records: Vec<agent_core::db::models::LlmTraceRecord>,
}

pub struct TurnTraceBook {
    events: Option<Arc<dyn agent_core::events::EventSink>>,
    buffers: StdMutex<HashMap<String, LlmTraceBuffer>>,
}

impl TurnTraceBook {
    pub fn new(events: Arc<dyn agent_core::events::EventSink>) -> Self {
        Self {
            events: Some(events),
            buffers: StdMutex::new(HashMap::new()),
        }
    }

    #[cfg(test)]
    pub fn headless() -> Self {
        Self {
            events: None,
            buffers: StdMutex::new(HashMap::new()),
        }
    }

    pub fn begin(&self, turn_id: &str, session_id: &str, emit: bool) {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        buffers
            .entry(turn_id.to_string())
            .or_insert(LlmTraceBuffer {
                session_id: session_id.to_string(),
                emit,
                seq: 0,
                records: Vec::new(),
            });
    }

    pub fn drain(&self, turn_id: &str) -> Vec<agent_core::db::models::LlmTraceRecord> {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        buffers
            .remove(turn_id)
            .map(|buffer| buffer.records)
            .unwrap_or_default()
    }

    pub fn persist(
        db: &agent_core::db::repository::Database,
        records: Vec<agent_core::db::models::LlmTraceRecord>,
    ) {
        for record in records {
            if let Err(e) = db.insert_llm_trace(&record) {
                log::warn!("failed to persist llm trace {}: {}", record.id, e);
            }
        }
    }
}

impl agent_core::llm_trace::LlmTraceSink for TurnTraceBook {
    fn record(&self, mut rec: agent_core::db::models::LlmTraceRecord) {
        let (payload, emit) = {
            let mut buffers = self
                .buffers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let buffer = buffers
                .entry(rec.turn_id.clone())
                .or_insert(LlmTraceBuffer {
                    session_id: rec.session_id.clone(),
                    emit: true,
                    seq: 0,
                    records: Vec::new(),
                });
            buffer.seq += 1;
            rec.seq = buffer.seq;
            let summary = rec.to_summary();
            let turn_id = rec.turn_id.clone();
            buffer.records.push(rec);
            (
                json!({
                    "session_id": buffer.session_id,
                    "turn_id": turn_id,
                    "trace": summary,
                }),
                buffer.emit,
            )
        };

        if emit {
            if let Some(events) = &self.events {
                events.emit("llm_trace", None, None, payload);
            }
        }
    }
}

struct TurnLogBuffer {
    session_id: String,
    question: String,
    path: String,
    model_id: Option<String>,
    persona_name: Option<String>,
    user_message_id: Option<String>,
    started_at: DateTime<Utc>,
    emit: bool,
    entries: Vec<agent_core::db::models::TurnLogEntry>,
}

pub struct TurnLogBook {
    events: Option<Arc<dyn agent_core::events::EventSink>>,
    buffers: StdMutex<HashMap<String, TurnLogBuffer>>,
    cancels: StdMutex<HashMap<String, CancelToken>>,
    traces: Arc<TurnTraceBook>,
}

impl TurnLogBook {
    pub fn new(events: Arc<dyn agent_core::events::EventSink>) -> Self {
        Self {
            events: Some(events.clone()),
            buffers: StdMutex::new(HashMap::new()),
            cancels: StdMutex::new(HashMap::new()),
            traces: Arc::new(TurnTraceBook::new(events)),
        }
    }

    #[cfg(test)]
    pub fn headless() -> Self {
        Self {
            events: None,
            buffers: StdMutex::new(HashMap::new()),
            cancels: StdMutex::new(HashMap::new()),
            traces: Arc::new(TurnTraceBook::headless()),
        }
    }

    pub fn traces(&self) -> Arc<TurnTraceBook> {
        self.traces.clone()
    }

    pub fn begin(
        &self,
        session_id: &str,
        turn_id: Option<&str>,
        question: &str,
        emit: bool,
    ) -> String {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if let Some(id) = turn_id {
            if buffers.contains_key(id) {
                return id.to_string();
            }
        }

        let id = turn_id
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        buffers.insert(
            id.clone(),
            TurnLogBuffer {
                session_id: session_id.to_string(),
                question: truncate_chars(question, 200),
                path: "unknown".to_string(),
                model_id: None,
                persona_name: None,
                user_message_id: None,
                started_at: Utc::now(),
                emit,
                entries: Vec::new(),
            },
        );
        drop(buffers);

        self.traces.begin(&id, session_id, emit);

        self.push(
            &id,
            "question",
            "info",
            "收到提问",
            &truncate_chars(question, 60),
            Some(json!(question)),
        );
        id
    }

    pub fn reserve(
        &self,
        session_id: &str,
        turn_id: Option<&str>,
        question: &str,
        emit: bool,
    ) -> std::result::Result<String, String> {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let active = buffers
            .iter()
            .find(|(_, buffer)| buffer.session_id == session_id)
            .map(|(id, _)| id.clone());
        if let Some(active_id) = active {
            if turn_id == Some(active_id.as_str()) {
                drop(buffers);
                self.cancels
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .entry(session_id.to_string())
                    .or_default();
                return Ok(active_id);
            }
            return Err(active_id);
        }

        let id = turn_id
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        buffers.insert(
            id.clone(),
            TurnLogBuffer {
                session_id: session_id.to_string(),
                question: truncate_chars(question, 200),
                path: "unknown".to_string(),
                model_id: None,
                persona_name: None,
                user_message_id: None,
                started_at: Utc::now(),
                emit,
                entries: Vec::new(),
            },
        );
        drop(buffers);

        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(session_id.to_string(), CancelToken::new());
        self.traces.begin(&id, session_id, emit);

        self.push(
            &id,
            "question",
            "info",
            "收到提问",
            &truncate_chars(question, 60),
            Some(json!(question)),
        );
        Ok(id)
    }

    pub fn cancel_token(&self, session_id: &str) -> CancelToken {
        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(session_id.to_string())
            .or_default()
            .clone()
    }

    pub fn cancel_session(&self, session_id: &str) -> bool {
        let cancels = self
            .cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match cancels.get(session_id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    pub fn is_cancel_requested(&self, session_id: &str) -> bool {
        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(session_id)
            .map(|token| token.is_cancelled())
            .unwrap_or(false)
    }

    pub fn push(
        &self,
        turn_id: &str,
        stage: &str,
        level: &str,
        title: &str,
        summary: &str,
        detail: Option<Value>,
    ) {
        let (payload, emit) = {
            let mut buffers = self
                .buffers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(buffer) = buffers.get_mut(turn_id) else {
                return;
            };
            if buffer.entries.len() >= TURN_LOG_MAX_ENTRIES {
                return;
            }

            let now = Utc::now();
            let entry = agent_core::db::models::TurnLogEntry {
                seq: buffer.entries.len() as u32 + 1,
                at: now.to_rfc3339(),
                stage: stage.to_string(),
                level: level.to_string(),
                title: title.to_string(),
                summary: summary.to_string(),
                elapsed_ms: Some((now - buffer.started_at).num_milliseconds().max(0) as u64),
                detail: sanitize_detail(detail),
            };
            let mut event_entry = entry.clone();
            event_entry.detail = None;
            buffer.entries.push(entry);

            (
                json!({
                    "session_id": buffer.session_id,
                    "turn_id": turn_id,
                    "entry": event_entry,
                }),
                buffer.emit,
            )
        };

        if emit {
            if let Some(events) = &self.events {
                events.emit("session_log", None, None, payload);
            }
        }
    }

    pub fn set_meta(&self, turn_id: &str, model_id: Option<&str>, persona: Option<&str>) {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(buffer) = buffers.get_mut(turn_id) {
            if let Some(model_id) = model_id {
                buffer.model_id = Some(model_id.to_string());
            }
            if let Some(persona) = persona {
                buffer.persona_name = Some(persona.to_string());
            }
        }
    }

    pub fn set_path(&self, turn_id: &str, path: &str) {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(buffer) = buffers.get_mut(turn_id) {
            buffer.path = path.to_string();
        }
    }

    pub fn set_user_message(&self, turn_id: &str, message_id: &str) {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(buffer) = buffers.get_mut(turn_id) {
            buffer.user_message_id = Some(message_id.to_string());
        }
    }

    pub fn user_message_for_turn(&self, turn_id: &str) -> Option<String> {
        let buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        buffers
            .get(turn_id)
            .and_then(|buffer| buffer.user_message_id.clone())
    }

    pub fn turn_for_session(&self, session_id: &str) -> Option<String> {
        let buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        buffers
            .iter()
            .find(|(_, buffer)| buffer.session_id == session_id)
            .map(|(id, _)| id.clone())
    }

    pub fn stale_turn_for_session(
        &self,
        session_id: &str,
        max_idle: std::time::Duration,
    ) -> Option<String> {
        let now = Utc::now();
        let buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        buffers
            .iter()
            .find(|(_, buffer)| {
                if buffer.session_id != session_id {
                    return false;
                }
                let last = buffer
                    .entries
                    .last()
                    .and_then(|entry| chrono::DateTime::parse_from_rfc3339(&entry.at).ok())
                    .map(|at| at.with_timezone(&Utc))
                    .unwrap_or(buffer.started_at);
                (now - last)
                    .to_std()
                    .map(|idle| idle > max_idle)
                    .unwrap_or(false)
            })
            .map(|(id, _)| id.clone())
    }

    pub fn has_active_turns(&self) -> bool {
        !self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_empty()
    }

    pub async fn finish(
        &self,
        db: &Arc<Mutex<agent_core::db::repository::Database>>,
        turn_id: &str,
        status: &str,
        path: &str,
    ) -> bool {
        let traces = self.traces.drain(turn_id);

        let removed = {
            let mut buffers = self
                .buffers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let removed = buffers.remove(turn_id);
            if let Some(buffer) = &removed {
                let mut cancels = self
                    .cancels
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                cancels.remove(&buffer.session_id);
            }
            removed
        };

        let Some(mut buffer) = removed else {
            let db = db.lock().await;
            TurnTraceBook::persist(&db, traces);
            return false;
        };

        let record = {
            enforce_limits(&mut buffer.entries);
            let finished_at = Utc::now();
            let path = if path.is_empty() || path == "unknown" {
                buffer.path.clone()
            } else {
                path.to_string()
            };

            (
                agent_core::db::models::TurnLogRecord {
                    turn_id: turn_id.to_string(),
                    session_id: buffer.session_id.clone(),
                    status: status.to_string(),
                    path,
                    question: buffer.question,
                    model_id: buffer.model_id,
                    persona_name: buffer.persona_name,
                    started_at: buffer.started_at.to_rfc3339(),
                    finished_at: Some(finished_at.to_rfc3339()),
                    total_ms: Some(
                        (finished_at - buffer.started_at).num_milliseconds().max(0) as u64
                    ),
                    entry_count: buffer.entries.len() as i64,
                    entries: buffer.entries,
                },
                buffer.emit,
            )
        };

        let (record, emit) = record;

        if emit {
            if let Some(events) = &self.events {
                events.emit(
                    "session_log_done",
                    None,
                    None,
                    json!({
                        "session_id": record.session_id,
                        "turn_id": record.turn_id,
                        "status": record.status,
                    }),
                );
            }
        }

        let db = db.lock().await;
        if let Err(e) = db.insert_turn_log(&record) {
            log::warn!("failed to persist turn log {}: {}", record.turn_id, e);
        }
        TurnTraceBook::persist(&db, traces);
        true
    }
}

impl TurnLogBook {
    fn release_sync(&self, turn_id: &str) {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(buffer) = buffers.remove(turn_id) {
            let mut cancels = self
                .cancels
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            cancels.remove(&buffer.session_id);
        }
    }
}

pub struct TurnGuard {
    turn_logs: Arc<TurnLogBook>,
    db: Arc<Mutex<Database>>,
    turn_id: String,
    finalized: bool,
}

impl TurnGuard {
    pub fn new(turn_logs: Arc<TurnLogBook>, db: Arc<Mutex<Database>>, turn_id: String) -> Self {
        Self {
            turn_logs,
            db,
            turn_id,
            finalized: false,
        }
    }

    pub async fn finish(mut self, status: &str, path: &str) -> bool {
        self.finalized = true;
        self.turn_logs
            .finish(&self.db, &self.turn_id, status, path)
            .await
    }
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        if self.finalized {
            return;
        }
        let turn_logs = self.turn_logs.clone();
        let db = self.db.clone();
        let turn_id = self.turn_id.clone();
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(async move {
                    turn_logs.finish(&db, &turn_id, "failed", "unknown").await;
                });
            }
            Err(_) => turn_logs.release_sync(&turn_id),
        }
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    text.chars().take(limit).collect()
}

fn sanitize_detail(detail: Option<Value>) -> Option<Value> {
    let value = detail?;
    let size = serde_json::to_vec(&value).map(|v| v.len()).unwrap_or(0);
    if size <= TURN_LOG_MAX_DETAIL_BYTES {
        return Some(value);
    }
    let preview = match &value {
        Value::String(text) => truncate_chars(text, 2000),
        other => truncate_chars(&other.to_string(), 2000),
    };
    Some(json!({
        "truncated": true,
        "bytes": size,
        "preview": preview,
    }))
}

fn truncation_notice() -> agent_core::db::models::TurnLogEntry {
    agent_core::db::models::TurnLogEntry {
        seq: 0,
        at: Utc::now().to_rfc3339(),
        stage: "notice".to_string(),
        level: "warn".to_string(),
        title: "日志已截断".to_string(),
        summary: "内容过多，只保留最近的记录".to_string(),
        elapsed_ms: None,
        detail: None,
    }
}

fn enforce_limits(entries: &mut Vec<agent_core::db::models::TurnLogEntry>) {
    let mut truncated = false;

    if entries.len() > TURN_LOG_MAX_ENTRIES {
        entries.truncate(TURN_LOG_MAX_ENTRIES - 1);
        truncated = true;
    }

    loop {
        let size = serde_json::to_vec(entries).map(|v| v.len()).unwrap_or(0);
        if size <= TURN_LOG_MAX_JSON_BYTES || entries.is_empty() {
            break;
        }
        let drop_n = (entries.len() / 4).max(1);
        entries.drain(..drop_n);
        truncated = true;
    }

    if truncated {
        entries.push(truncation_notice());
        while serde_json::to_vec(entries).map(|v| v.len()).unwrap_or(0) > TURN_LOG_MAX_JSON_BYTES
            && entries.len() > 1
        {
            entries.remove(0);
        }
    }
}

struct McpOnDemandResolver {
    config: Arc<Mutex<AppConfig>>,
    mcp: Arc<McpServerManager>,
    tools: Arc<Mutex<ToolRegistry>>,
    db: Arc<Mutex<Database>>,
}

#[async_trait::async_trait]
impl ToolResolver for McpOnDemandResolver {
    async fn resolve(&self, name: &str) -> bool {
        {
            let tools = self.tools.lock().await;
            if tools.canonical_name(name).is_some() {
                return true;
            }
        }

        let config = {
            let guard = self.config.lock().await;
            on_demand_config(&guard.mcp_servers, name).cloned()
        };
        let Some(config) = config else {
            return false;
        };

        if self.mcp.is_connected(&config.id).await {
            return false;
        }

        let hash = agent_features::mcp::trust::server_hash(&config);
        let trusted = {
            let db = self.db.lock().await;
            matches!(db.get_mcp_trusted_server(&hash), Ok(Some(_)))
        };
        if !trusted {
            log::warn!(
                "On-demand MCP connect skipped for untrusted server '{}'",
                config.name
            );
            return false;
        }

        match self.mcp.connect_if_absent(&config).await {
            Ok(()) => {
                let tools = self.tools.lock().await;
                tools.canonical_name(name).is_some()
            }
            Err(e) => {
                log::warn!("On-demand MCP connect failed for '{}': {}", config.name, e);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{AppConfig, CachedModel, ProviderConfig};
    use std::collections::BTreeMap;

    #[test]
    fn plaintext_key_survives_resolution() {
        let config = AppConfig {
            providers: vec![ProviderConfig {
                id: "test-provider-plain".to_string(),
                name: String::new(),
                client: None,
                api_key: "plain".to_string(),
                base_url: String::new(),
                headers: BTreeMap::new(),
                enabled: true,
                models: vec![CachedModel {
                    id: "test-model-plain".to_string(),
                    name: "test-model-plain".to_string(),
                    context_window: None,
                }],
                models_fetched_at: None,
            }],
            ..AppConfig::default()
        };

        let models = config.resolved_model_configs();

        assert_eq!(models[0].api_key, "plain");
    }

    use super::{
        enforce_limits, sanitize_detail, TurnLogBook, TURN_LOG_MAX_ENTRIES, TURN_LOG_MAX_JSON_BYTES,
    };
    use agent_core::db::models::TurnLogEntry;
    use std::sync::Arc;

    fn entry(seq: u32, detail: Option<serde_json::Value>) -> TurnLogEntry {
        TurnLogEntry {
            seq,
            at: "2026-01-01T00:00:00Z".to_string(),
            stage: "execute".to_string(),
            level: "info".to_string(),
            title: "调用工具".to_string(),
            summary: "成功".to_string(),
            elapsed_ms: Some(10),
            detail,
        }
    }

    #[test]
    fn enforce_limits_caps_entry_count_and_appends_notice() {
        let mut entries: Vec<TurnLogEntry> = (1..=250).map(|seq| entry(seq, None)).collect();
        enforce_limits(&mut entries);

        assert!(entries.len() <= TURN_LOG_MAX_ENTRIES, "条数必须收敛到上限");
        let last = entries.last().expect("至少保留一条");
        assert_eq!(last.stage, "notice");
        assert_eq!(last.title, "日志已截断");
    }

    #[test]
    fn enforce_limits_caps_serialized_size() {
        let big = serde_json::json!({ "text": "x".repeat(20_000) });
        let mut entries: Vec<TurnLogEntry> =
            (1..=100).map(|seq| entry(seq, Some(big.clone()))).collect();
        enforce_limits(&mut entries);

        let size = serde_json::to_vec(&entries).map(|v| v.len()).unwrap_or(0);
        assert!(
            size <= TURN_LOG_MAX_JSON_BYTES,
            "整份 entries_json 必须 ≤512KB"
        );
        assert_eq!(entries.last().expect("至少保留一条").stage, "notice");
    }

    #[test]
    fn sanitize_detail_truncates_oversized_payload() {
        let detail = sanitize_detail(Some(serde_json::json!({ "text": "x".repeat(20_000) })))
            .expect("仍应保留截断说明");
        assert_eq!(detail["truncated"], serde_json::json!(true));
    }

    #[test]
    fn stale_turn_detection_uses_last_activity() {
        let book = TurnLogBook::headless();
        let turn_id = book.begin("s1", Some("t1"), "你好", false);

        assert!(book
            .stale_turn_for_session("s1", std::time::Duration::from_secs(60))
            .is_none());
        assert_eq!(
            book.stale_turn_for_session("s1", std::time::Duration::ZERO)
                .as_deref(),
            Some(turn_id.as_str())
        );
        assert!(book
            .stale_turn_for_session("s2", std::time::Duration::ZERO)
            .is_none());
    }

    #[tokio::test]
    async fn finish_is_idempotent_and_persists_once() {
        let book = TurnLogBook::headless();
        let db = Arc::new(tokio::sync::Mutex::new(
            agent_core::db::repository::Database::new_test().unwrap(),
        ));
        let session: agent_core::db::models::Session = serde_json::from_value(serde_json::json!({
            "id": "s1",
            "title": "t",
            "model_id": "m",
            "provider": "p",
            "system_prompt": null,
            "persona_id": null,
            "config": {},
            "title_source": "manual",
            "archived": false,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z",
            "kind": "primary",
            "task_mode": "auto"
        }))
        .unwrap();
        db.lock().await.create_session(&session).unwrap();

        let turn_id = book.begin("s1", Some("t1"), "你好", false);
        book.push(&turn_id, "answer", "info", "输出回答", "2 字", None);

        assert!(book.finish(&db, &turn_id, "completed", "fast").await);
        assert!(
            !book.finish(&db, &turn_id, "completed", "fast").await,
            "重复 finish 必须静默返回"
        );

        let record = db
            .lock()
            .await
            .get_turn_log("t1")
            .unwrap()
            .expect("必须写库");
        assert_eq!(record.status, "completed");
        assert_eq!(record.entry_count, 2, "含 question 与 answer 两条");
    }

    #[tokio::test]
    async fn begin_reuses_existing_turn() {
        let book = TurnLogBook::headless();
        let first = book.begin("s1", Some("t1"), "你好", false);
        let second = book.begin("s1", Some("t1"), "你好", false);
        assert_eq!(first, second);

        assert_eq!(book.turn_for_session("s1").as_deref(), Some("t1"));
    }

    use super::TurnTraceBook;
    use agent_core::db::models::LlmTraceRecord;
    use agent_core::llm_trace::LlmTraceSink;

    fn trace(turn_id: &str, stage: &str) -> LlmTraceRecord {
        LlmTraceRecord {
            id: uuid::Uuid::new_v4().to_string(),
            turn_id: turn_id.to_string(),
            session_id: "s1".to_string(),
            seq: 0,
            stage: stage.to_string(),
            round: None,
            model_id: Some("model-a".to_string()),
            started_at: "2026-01-01T00:00:00Z".to_string(),
            elapsed_ms: Some(5),
            request_tokens: Some(1),
            response_tokens: Some(1),
            request_json: r#"{"user":"你好"}"#.to_string(),
            response_json: r#"{"text":"你好"}"#.to_string(),
            is_truncated: false,
            is_error: false,
            error: None,
        }
    }

    #[test]
    fn trace_record_assigns_increasing_seq_per_turn() {
        let book = TurnTraceBook::headless();
        book.begin("t1", "s1", false);

        book.record(trace("t1", "route"));
        book.record(trace("t1", "plan"));

        let drained = book.drain("t1");
        assert_eq!(drained.len(), 2);
        assert_eq!(drained[0].seq, 1);
        assert_eq!(drained[1].seq, 2);
        assert_eq!(drained[0].stage, "route");
    }

    #[test]
    fn trace_drain_empties_buffer() {
        let book = TurnTraceBook::headless();
        book.begin("t1", "s1", false);
        book.record(trace("t1", "route"));

        assert_eq!(book.drain("t1").len(), 1);
        assert!(book.drain("t1").is_empty(), "第二次 drain 必须为空");
    }

    #[test]
    fn trace_event_carries_summary_without_raw() {
        let sink = Arc::new(agent_core::events::RecordingSink::default());
        let book = TurnTraceBook::new(sink.clone());
        book.begin("t1", "s1", true);
        book.record(trace("t1", "execute"));

        let events = sink.events();
        let event = events
            .iter()
            .find(|e| &e.0 == "llm_trace")
            .expect("必须推 llm_trace 事件");
        let payload = event.3.to_string();
        assert!(!payload.contains("request_json"), "摘要事件不得含原文");
        assert_eq!(event.3["trace"]["stage"], serde_json::json!("execute"));
    }
}
