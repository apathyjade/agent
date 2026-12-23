//! 应用全局状态（Tauri managed state）。
//!
//! [`AppState`] 是每个 IPC command 拿到的唯一入口：数据库、配置、provider
//! 注册表、工具注册表、各 feature manager 都在这里集中构造一次，避免各命令
//! 各自 new 出互相看不见的副本。
//!
//! 这里只做依赖装配，不含业务规则。构造顺序有依赖关系，见 [`AppState::new`]。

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
use agent_features::memory::{MemoryManager, MemoryService};
use agent_features::persona::PersonaManager;
use agent_features::session::lifecycle::LifecycleManager;
use agent_features::skills::SkillsService;
use agent_llm::embedding::EmbeddingService;
use agent_llm::model::ModelConfig;
use agent_llm::provider::ProviderRegistry;
use agent_runtime::toolchain::RuntimeServices;

/// 装配根需要的三个目录。注入而不是各自去问系统，是为了让 daemon 的
/// `--data-dir` / `--config-dir` / `--resource-dir` 能真正隔离测试与生产。
#[derive(Debug, Clone)]
pub struct Paths {
    /// 数据库与运行时数据根目录（`<data_dir>/agent`）。
    pub data_dir: PathBuf,
    /// 应用配置目录（`<config_dir>/agent`）。
    pub config_dir: PathBuf,
    /// Tauri 打包资源目录；daemon 模式下由 `--resource-dir` 指定。
    pub resource_dir: PathBuf,
}

/// 整个应用共享的运行时状态。
///
/// 所有可变部分都用 `Arc<Mutex<..>>` 包装：Tauri 会跨线程、跨命令并发调用，
/// 用 `tokio::sync::Mutex` 而不是 `std::sync::Mutex`，因为多数持有者需要跨
/// `.await` 持有锁（例如先查库再调 LLM）。
pub struct AppState {
    /// 路径注入：数据库、配置、资源目录的唯一来源。
    pub paths: Paths,
    /// 事件出口。业务层只认识这个 trait，不认识 Tauri。
    pub events: Arc<dyn agent_core::events::EventSink>,
    /// SQLite 连接。所有读写都必须先拿到这把锁。
    pub db: Arc<Mutex<Database>>,
    /// 内存中的配置副本，落盘通过 `save()`。
    pub config: Arc<Mutex<AppConfig>>,
    /// 已注册的 provider（持有真实 API key 与 HTTP client）。
    pub providers: Arc<Mutex<ProviderRegistry>>,
    /// 工具注册表，MCP 动态工具也注册在这里。
    pub tools: Arc<Mutex<ToolRegistry>>,
    /// skills 的安装、更新与市场查询。
    pub skills: Arc<SkillsService>,
    /// 记忆的增删改查与召回。
    pub memory: MemoryManager,
    /// 薄记忆服务（按配置构造 file / mcp provider）。
    ///
    /// 切换期临时字段；下一阶段会改名并收口为唯一的 `memory`。
    pub memory_service: MemoryService,
    /// 人设的增删改查与自动匹配。
    pub persona: PersonaManager,
    /// MCP 连接池与工具注入。
    pub mcp: Arc<McpServerManager>,
    /// 工具按需解析钩子（MCP 按需连接）。
    pub tool_resolver: Arc<dyn ToolResolver>,
    /// 运行时检测、安装、版本切换。
    pub toolchain: RuntimeServices,
    /// 会话生命周期（摘要、归档、标题）。
    pub lifecycle: LifecycleManager,
    /// 人工确认通道，供 `respond_tool_approval` 命令使用。
    pub approval: Arc<agent_engine::tools::approval::ToolApprovalService>,
    /// 澄清通道，供 `clarification.respond` 与 `ask_user` 工具共享。
    pub clarification: Arc<agent_engine::clarify::ClarificationBroker>,
    /// 回合日志收集器：回合进行中只存内存，回合结束才落库。
    pub turn_logs: Arc<TurnLogBook>,
    /// LLM 原文留痕收集器：与 `turn_logs` 同生命周期，供各调用点投递。
    pub llm_traces: Arc<TurnTraceBook>,
    /// 运行时 agent 目录：内置种子 + 全局/项目文件定义。
    pub agents: Arc<std::sync::RwLock<Arc<agent_engine::agents_catalog::agent_def::AgentCatalog>>>,
    /// agent 目录的项目侧根（`<workspace>/agents`），热加载监听用。
    pub agents_project_root: PathBuf,
    /// agent 目录的全局侧根（`<config_dir>/agents`），热加载监听用。
    pub agents_global_root: PathBuf,
    /// 子代理后台任务表；也是 `subagent` 工具的运行器。
    pub background: Arc<crate::subagent_runner::BackgroundRuns>,
    /// 后台 shell 进程表；由 shell / shell_output / shell_kill 与 RPC 共享。
    pub shell_processes: Arc<ShellProcesses>,
    /// 当前提示词快照句柄；热加载后整表替换，读侧只 clone 一次 Arc。
    pub prompts: agent_core::prompts::PromptStore,
    /// 全局覆盖层父目录（其下 `prompts/` 是提示词覆盖目录）。
    pub prompts_global_root: PathBuf,
    /// 项目覆盖层父目录（工作区根，其下 `prompts/` 是提示词覆盖目录）。
    pub prompts_project_root: PathBuf,
    /// 项目概况服务：审批、单飞、后台刷新与合并事件。
    pub overview: Arc<crate::overview::OverviewService>,
    /// 后台热加载 watcher 的关闭句柄；AppState 释放或显式关闭时统一停止。
    watchers: StdMutex<Vec<agent_features::file_watch::WatcherHandle>>,
}

impl AppState {
    /// 构造全部子系统。只应在启动时调用一次。
    ///
    /// `embedding` 同时供记忆召回使用，必须早于记忆子系统构造。
    pub fn new(
        events: Arc<dyn agent_core::events::EventSink>,
        paths: Paths,
    ) -> agent_core::error::Result<Self> {
        let db = Database::open_at(paths.data_dir.join("agent.db"))?;

        let config = AppConfig::load_from(&paths.config_dir)?;
        // 配置里的 `api_key` 在 keychain 写入成功时是空串，真实 key 只在
        // 操作系统钥匙串里。注册表必须拿解析后的副本，否则每次重启后所有
        // 模型都会以空 key 发请求。
        let models = config.resolved_model_configs();
        // 审批服务必须先于 provider 与工具注册表构造：两者都要拿到同一个通道。
        let approval = Arc::new(agent_engine::tools::approval::ToolApprovalService::new(
            events.clone(),
            agent_llm::provider::ToolPolicy::default(),
        ));
        // 澄清通道：工具（`ask_user`）与 RPC 回复入口共享同一个 broker。
        let clarification = Arc::new(agent_engine::clarify::ClarificationBroker::new(
            events.clone(),
        ));
        let mut providers = ProviderRegistry::new_with_approval(&models, Some(approval.clone()));
        // 兜底模型只认系统设置；未配置时保持为空，不再猜「第一个可用模型」。
        providers.set_default_model_id(config.default_model_id(&models).as_deref());
        let providers_arc = Arc::new(Mutex::new(providers));
        // 默认根目录：全局设置有效则用它，否则用应用数据目录下的兜底工作区。
        let workspace_root = db
            .get_setting("default_workspace")
            .ok()
            .flatten()
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| crate::config::fallback_workspace_dir(&paths));
        // 全局 agent 目录与应用状态同源：`<config_dir>/agent/agents`。
        let global_agents = paths.config_dir.join("agents");
        // 项目侧目录固定在仓库根的 `agents/`，不能拿工作区根去递归扫全部 Markdown。
        let project_agents = workspace_root.join("agents");
        let agent_catalog = Arc::new(agent_features::agents::discovery::load_catalog(
            &project_agents,
            &global_agents,
        ));
        let agents = Arc::new(std::sync::RwLock::new(agent_catalog));
        // 提示词覆盖层：全局在 `<config_dir>/prompts`，项目在工作区 `prompts/`。
        let prompts_global_root = paths.config_dir.clone();
        let prompts_project_root = workspace_root.clone();
        let prompts =
            agent_core::prompts::new_store(Some(&prompts_global_root), Some(&prompts_project_root));
        let background = Arc::new(crate::subagent_runner::BackgroundRuns::new());
        // 后台 shell 进程表：状态变化通过事件出口通知客户端；构造须早于工具注册表。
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
        // 项目概况服务必须先于工具注册表构造，供 `project_overview` 工具注入提供者。
        let overview = crate::overview::OverviewService::new(
            &paths.data_dir,
            providers_arc.clone(),
            prompts.clone(),
            db_arc.clone(),
        );
        // 内置工具的启用状态来自配置；MCP 工具在注册时自行决定，不受影响。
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

        let embedding = build_embedding_service(&models, None);
        let memory = MemoryManager::new(db_arc.clone(), Some(embedding.clone()));

        let persona = PersonaManager::new(db_arc.clone());
        let lifecycle = LifecycleManager::new(db_arc.clone(), providers_arc.clone());

        let toolchain = RuntimeServices::new(config.runtime_options())?;
        let mcp = Arc::new(
            McpServerManager::new(tools_arc.clone())
                .with_runtime_manager(toolchain.manager.clone()),
        );
        // 配置要在解析器之前变成共享句柄：解析器按需查找 MCP 服务器配置。
        let config = Arc::new(Mutex::new(config));
        let tool_resolver: Arc<dyn ToolResolver> = Arc::new(McpOnDemandResolver {
            config: config.clone(),
            mcp: mcp.clone(),
            tools: tools_arc.clone(),
        });

        // 薄记忆服务：按配置提供 file / mcp provider，并在每次调用时现取配置。
        // `new` 是同步装配：此刻注册表无其它持有者，用 `try_lock` 注入写入适配器。
        let memory_service = MemoryService::new(
            tools_arc.clone(),
            paths.config_dir.clone(),
            Some(tool_resolver.clone()),
        );
        if let Ok(mut registry) = tools_arc.try_lock() {
            registry.set_memory_writer(Arc::new(crate::memory::StateMemoryWriter {
                config: config.clone(),
                memory: memory_service.clone(),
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
            memory_service,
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
            watchers: StdMutex::new(Vec::new()),
        })
    }

    /// 构造并回填子代理运行器的反向引用；需要后台子代理时用这个入口。
    pub fn new_shared(
        events: Arc<dyn agent_core::events::EventSink>,
        paths: Paths,
    ) -> agent_core::error::Result<Arc<Self>> {
        let state = Arc::new(Self::new(events, paths)?);
        state.background.attach(&state);
        Ok(state)
    }

    /// 启动 agent 目录监听；只保留弱引用，`AppState` 释放后回调自然失效。
    ///
    /// 单独暴露而不是塞进构造器：测试构造的状态不需要后台线程。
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
        // 保存关闭句柄，AppState 释放或显式关闭时通知线程退出并 join。
        match self.watchers.lock() {
            Ok(mut watchers) => watchers.push(handle),
            Err(_) => {
                log::warn!("watcher handle lock is poisoned; stopping agent watcher");
                handle.stop();
            }
        }
    }

    /// 当前提示词快照；调用方 clone 后使用，不跨读取持有锁。
    pub fn prompt_catalog(&self) -> Arc<agent_core::prompts::PromptCatalog> {
        agent_core::prompts::snapshot(&self.prompts)
    }

    /// 重新加载提示词并替换快照（无需等待监听线程）。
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

    /// 重新加载 agent 目录并替换快照（写盘后立即生效，无需等待监听线程）。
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

    /// 广播提示词目录已更新。
    pub fn notify_prompts_updated(&self) {
        self.events
            .emit("prompt_catalog_updated", None, None, serde_json::json!({}));
    }

    /// 启动提示词覆盖目录监听；只保留弱引用，`AppState` 释放后回调自然失效。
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

    /// 通知并等待所有后台热加载 watcher 退出。
    pub fn shutdown_watchers(&self) {
        let handles = match self.watchers.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
        };
        for mut handle in handles {
            handle.stop();
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.shutdown_watchers();
    }
}

/// 单回合最多保留的条目数。
const TURN_LOG_MAX_ENTRIES: usize = 200;
/// 单条 `detail` 序列化后的字节上限。
const TURN_LOG_MAX_DETAIL_BYTES: usize = 8 * 1024;
/// 整份 `entries_json` 的字节上限。
const TURN_LOG_MAX_JSON_BYTES: usize = 512 * 1024;

/// 单回合的 LLM 调用原文缓冲。
struct LlmTraceBuffer {
    session_id: String,
    emit: bool,
    /// 本回合已分配的调用序号。
    seq: i64,
    records: Vec<agent_core::db::models::LlmTraceRecord>,
}

/// 回合内 LLM 原文留痕的收集器。
///
/// 作为 [`agent_core::llm_trace::LlmTraceSink`] 被 router / planner / 执行循环投递：
/// `record` 只入内存并发一条**摘要**事件，原文随 `finish` 批量落库，避免每个
/// 子调用都去抢一次 DB 锁。回合结束由 [`TurnLogBook::finish`] 统一 drain。
pub struct TurnTraceBook {
    /// 为 `None` 时（单测）不推事件。
    events: Option<Arc<dyn agent_core::events::EventSink>>,
    buffers: StdMutex<HashMap<String, LlmTraceBuffer>>,
}

impl TurnTraceBook {
    /// 生产环境构造：实时摘要事件发往前端。
    pub fn new(events: Arc<dyn agent_core::events::EventSink>) -> Self {
        Self {
            events: Some(events),
            buffers: StdMutex::new(HashMap::new()),
        }
    }

    /// 无事件通道的构造，仅供单测使用。
    #[cfg(test)]
    pub fn headless() -> Self {
        Self {
            events: None,
            buffers: StdMutex::new(HashMap::new()),
        }
    }

    /// 为一个回合开启原文缓冲；已存在时保持原状（不重置序号与已有记录）。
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

    /// 取出并清空某回合的全部记录，供 `finish` 批量落库。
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

    /// 批量落库；单条失败只记 `warn`，不影响其它记录与回答返回。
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
            // 未显式 begin 时按需建缓冲：finish 仍会 drain 落库，不丢数据。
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

/// 回合日志的内存缓冲。`emit` 为 false 时只落库、不推实时事件。
struct TurnLogBuffer {
    session_id: String,
    question: String,
    path: String,
    model_id: Option<String>,
    persona_name: Option<String>,
    /// 本回合已落库的用户消息 id；拆解先落库后，发送入口据此跳过重复插入。
    user_message_id: Option<String>,
    started_at: DateTime<Utc>,
    emit: bool,
    entries: Vec<agent_core::db::models::TurnLogEntry>,
}

/// 回合日志收集器：`begin` 建缓冲，`push` 追加并推事件，`finish` 落库并清理。
///
/// 用 `std::sync::Mutex` 而不是 tokio 锁：临界区只做内存操作，绝不能跨
/// `.await` 持锁；`finish` 先取出并克隆条目，释放锁后才 await 写库。
pub struct TurnLogBook {
    /// 为 `None` 时（单测）不推事件。
    events: Option<Arc<dyn agent_core::events::EventSink>>,
    buffers: StdMutex<HashMap<String, TurnLogBuffer>>,
    /// 会话取消令牌表：新回合占位时登记，`finish` 时移除。
    cancels: StdMutex<HashMap<String, CancelToken>>,
    /// 同一回合的 LLM 原文留痕；与日志同生共死，`finish` 时一并落库。
    traces: Arc<TurnTraceBook>,
}

impl TurnLogBook {
    /// 生产环境构造：实时事件发往前端。
    pub fn new(events: Arc<dyn agent_core::events::EventSink>) -> Self {
        Self {
            events: Some(events.clone()),
            buffers: StdMutex::new(HashMap::new()),
            cancels: StdMutex::new(HashMap::new()),
            traces: Arc::new(TurnTraceBook::new(events)),
        }
    }

    /// 无事件通道的构造，仅供单测使用。
    #[cfg(test)]
    pub fn headless() -> Self {
        Self {
            events: None,
            buffers: StdMutex::new(HashMap::new()),
            cancels: StdMutex::new(HashMap::new()),
            traces: Arc::new(TurnTraceBook::headless()),
        }
    }

    /// 共享的原文收集器：供调用链构造 [`agent_core::llm_trace::TraceCtx`]。
    pub fn traces(&self) -> Arc<TurnTraceBook> {
        self.traces.clone()
    }

    /// 开始（或复用）一个回合，返回 `turn_id`。
    ///
    /// 同一 `turn_id` 已存在时直接复用，不覆盖已有条目：前端在
    /// `decompose_message` → 确认 → `send_message_stream` 之间复用同一个 id。
    /// 缺省时后端生成 UUID。`emit` 只在新建缓冲时生效。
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

        // 原文留痕与日志共用同一回合生命周期。
        self.traces.begin(&id, session_id, emit);

        // 回合的第一条永远是「收到提问」，完整正文只进 detail。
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

    /// 原子回合准入：把「检查会话是否忙」和「占用回合」放在同一把锁内。
    ///
    /// 同一 `turn_id` 复用（拆解 → 普通聊天）时视为同一逻辑回合直接放行；
    /// 会话已有其它进行中回合时返回 `Err(active_turn_id)` 且不修改任何状态。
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

        // 每个新回合注册全新取消令牌。
        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(session_id.to_string(), CancelToken::new());
        self.traces.begin(&id, session_id, emit);

        // 回合的第一条永远是「收到提问」，完整正文只进 detail。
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

    /// 取（或懒创建）会话取消令牌。
    pub fn cancel_token(&self, session_id: &str) -> CancelToken {
        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(session_id.to_string())
            .or_default()
            .clone()
    }

    /// 触发会话取消；返回是否存在令牌。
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

    /// 本会话当前回合是否已请求取消。
    pub fn is_cancel_requested(&self, session_id: &str) -> bool {
        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(session_id)
            .map(|token| token.is_cancelled())
            .unwrap_or(false)
    }

    /// 追加一条日志；`detail` 会按 8KB 上限截断。
    ///
    /// 实时事件里的 `detail` 一律置空：前端展开明细时再按 `turn_id` 拉完整记录。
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
            // 超过条数上限后直接丢弃：截断提示会在 finish 时补一条。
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

    /// 记录本次回合的模型与人设，供摘要展示。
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

    /// 记录本回合的执行路径（fast/deep/planned/autonomous）。
    pub fn set_path(&self, turn_id: &str, path: &str) {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(buffer) = buffers.get_mut(turn_id) {
            buffer.path = path.to_string();
        }
    }

    /// 记录本回合已落库的用户消息 id（拆解阶段先落库）。
    pub fn set_user_message(&self, turn_id: &str, message_id: &str) {
        let mut buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(buffer) = buffers.get_mut(turn_id) {
            buffer.user_message_id = Some(message_id.to_string());
        }
    }

    /// 取本回合已落库的用户消息 id；没有则 `None`。
    pub fn user_message_for_turn(&self, turn_id: &str) -> Option<String> {
        let buffers = self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        buffers
            .get(turn_id)
            .and_then(|buffer| buffer.user_message_id.clone())
    }

    /// 按会话查找进行中的回合（同一会话同时只应有一个）。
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

    /// 查找本会话中空闲超过 `max_idle` 的回合（疑似异常退出后残留）。
    ///
    /// 以最后一条日志的时间为准；没有日志时退回回合开始时间。调用方负责
    /// 结束这个回合，避免一个报错把会话永久卡在 busy。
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

    /// 是否有进行中的回合。
    ///
    /// 服务端据此在 `initialize` 里报告 `busy`：有回合时不得静默终止旧 daemon。
    pub fn has_active_turns(&self) -> bool {
        !self
            .buffers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_empty()
    }

    /// 结束回合：截断超限内容、写库、推 `session_log_done`、移除缓冲。
    ///
    /// 重复调用幂等：第二次找不到缓冲即静默返回 `false`。写库失败只记
    /// `warn`，不影响回答返回。
    pub async fn finish(
        &self,
        db: &Arc<Mutex<agent_core::db::repository::Database>>,
        turn_id: &str,
        status: &str,
        path: &str,
    ) -> bool {
        // 先取出原文记录：即便日志缓冲已不存在（重复 finish），也照常落库。
        let traces = self.traces.drain(turn_id);

        // 锁只用于取走缓冲，取值后立刻释放，避免跨 `.await` 持锁。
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
    /// 同步移除回合缓冲（仅 Drop 兜底且无 Tokio 运行时可用时使用）。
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

/// 回合收尾守卫：持有者未显式收尾就退出时，Drop 兜底写失败终态并释放 busy。
pub struct TurnGuard {
    turn_logs: Arc<TurnLogBook>,
    db: Arc<Mutex<Database>>,
    turn_id: String,
    finalized: bool,
}

impl TurnGuard {
    /// 为一个已占用的回合创建守卫。
    pub fn new(turn_logs: Arc<TurnLogBook>, db: Arc<Mutex<Database>>, turn_id: String) -> Self {
        Self {
            turn_logs,
            db,
            turn_id,
            finalized: false,
        }
    }

    /// 显式收尾（成功/失败/取消），并阻止 Drop 再次收尾。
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
        // Drop 不能 await：有运行时则 spawn 兜底收尾；否则同步移除缓冲释放 busy。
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

/// 字符级截断（避免切断 UTF-8）。
fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    text.chars().take(limit).collect()
}

/// 单条 `detail` 超过 8KB 时替换为截断说明，保留前 2000 字预览。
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

/// 截断提示条目：`seq` 为 0，表示不是真实的执行步骤。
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

/// 施加条数与体积上限：超限丢最旧的条目，并追加一条 notice。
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

/// MCP 按需连接解析器。
///
/// 当执行器遇到尚未注册的工具时，按 `<server>__<tool>` 前缀找到声明了
/// `launch_on_demand` 的服务器并连接；连接成功后工具会被注册进注册表。
///
/// 连接流程内部会锁注册表，因此本实现必须只在**未持有注册表锁**时被调用
/// （见 `ToolResolver` 的文档）。
struct McpOnDemandResolver {
    config: Arc<Mutex<AppConfig>>,
    mcp: Arc<McpServerManager>,
    tools: Arc<Mutex<ToolRegistry>>,
}

#[async_trait::async_trait]
impl ToolResolver for McpOnDemandResolver {
    async fn resolve(&self, name: &str) -> bool {
        // 可能刚被其他调用注册好，先查一次，避免重复连接。
        {
            let tools = self.tools.lock().await;
            if tools.canonical_name(name).is_some() {
                return true;
            }
        }

        // 复制配置后立即释放配置锁：连接可能耗时，不能长时间占住配置。
        let config = {
            let guard = self.config.lock().await;
            on_demand_config(&guard.mcp_servers, name).cloned()
        };
        let Some(config) = config else {
            return false;
        };

        // 已连接但工具仍未注册，说明该服务器没有这个工具，重连也没有意义。
        if self.mcp.is_connected(&config.id).await {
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

/// 选取 embedding 使用的 OpenAI key；没有带 key 的 OpenAI 模型时返回 `None`。
///
/// 不要求模型处于启用状态：`enabled` 只决定它能否用于聊天，key 本身仍可用于
/// embedding，保持改动前的选型语义。
fn embedding_api_key(models: &[ModelConfig]) -> Option<String> {
    models
        .iter()
        .find(|model| model.provider == "openai" && !model.api_key.is_empty())
        .map(|model| model.api_key.clone())
}

/// 构造共享的 embedding 客户端。
///
/// 优先用配置里第一个启用且带 key 的 OpenAI 模型，其次读环境变量。都没有时
/// 仍然返回一个客户端：记忆召回会优雅降级（跳过向量路径），而不是让整个应用
/// 起不来。
fn build_embedding_service(
    models: &[ModelConfig],
    model_id: Option<&str>,
) -> Arc<EmbeddingService> {
    let openai_key = embedding_api_key(models).or_else(|| std::env::var("OPENAI_API_KEY").ok());
    Arc::new(EmbeddingService::new(openai_key, model_id))
}

#[cfg(test)]
mod tests {
    use super::embedding_api_key;
    use crate::config::{AppConfig, CachedModel, ProviderConfig};
    use agent_llm::catalog::ClientKind;
    use agent_llm::model::ModelConfig;
    use std::collections::BTreeMap;

    fn model(
        id: &str,
        provider: &str,
        client: ClientKind,
        api_key: &str,
        enabled: bool,
    ) -> ModelConfig {
        ModelConfig {
            id: id.to_string(),
            name: id.to_string(),
            display_name: id.to_string(),
            provider: provider.to_string(),
            client,
            headers: BTreeMap::new(),
            api_key: api_key.to_string(),
            base_url: None,
            is_default: false,
            enabled,
            context_window: None,
            max_tokens: None,
        }
    }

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

    #[test]
    fn embedding_key_requires_an_openai_model_with_a_key() {
        assert_eq!(
            embedding_api_key(&[model("o", "openai", ClientKind::OpenAi, "key", true)]).as_deref(),
            Some("key")
        );
        assert_eq!(
            embedding_api_key(&[model("o", "openai", ClientKind::OpenAi, "key", false)]).as_deref(),
            Some("key"),
            "停用只影响聊天，key 仍可用于 embedding"
        );
        assert_eq!(
            embedding_api_key(&[model("d", "deepseek", ClientKind::DeepSeek, "key", true)]),
            None
        );
        assert_eq!(
            embedding_api_key(&[model("o", "openai", ClientKind::OpenAi, "", true)]),
            None
        );
    }

    // ── 回合日志 ──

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

        // 刚活动过的回合不算残留。
        assert!(book
            .stale_turn_for_session("s1", std::time::Duration::from_secs(60))
            .is_none());
        // 阈值为 0 时任何回合都算残留，并返回正确的 turn id。
        assert_eq!(
            book.stale_turn_for_session("s1", std::time::Duration::ZERO)
                .as_deref(),
            Some(turn_id.as_str())
        );
        // 其它会话不受影响。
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

    // ── LLM 原文留痕 ──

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
