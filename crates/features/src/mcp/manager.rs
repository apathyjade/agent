use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Instant;

use rig::message::ToolName;
use rig::tool::DynamicTool;
use rmcp::model::{ClientRequest, PingRequest, Tool as McpTool};
use rmcp::service::{RoleClient, RunningService, ServiceExt};
use rmcp::transport::TokioChildProcess;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{ChildStderr, Command};
use tokio::sync::{watch, Mutex};
use tokio::time::{sleep, Duration};

use agent_engine::tools::convert::ToolEntry;

use crate::mcp::audit::{McpAuditEntry, McpAuditSender};
use crate::mcp::config::{ConfirmationMode, ConnectionStatus, McpServerConfig};
use agent_core::error::{AppError, Result};
use agent_engine::tools::registry::ToolRegistry;
use agent_runtime::toolchain::RuntimeManager;

const STDERR_BUFFER_LINES: usize = 1000;
#[cfg(not(test))]
const MIN_HEALTH_INTERVAL_MS: u64 = 5_000;
#[cfg(test)]
const MIN_HEALTH_INTERVAL_MS: u64 = 50;
const GROUP_DELAY_MS: u64 = 500;
const DEGRADE_AFTER_FAILURES: u32 = 3;
const RECONNECT_AFTER_FAILURES: u32 = 5;
const MAX_RECONNECT_BACKOFF_MS: u64 = 30_000;
const MAX_PING_TIMEOUT_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HealthDecision {
    Healthy,
    Degraded,
    Reconnect,
}

fn health_decision(consecutive_failures: u32, closed: bool) -> HealthDecision {
    if closed || consecutive_failures >= RECONNECT_AFTER_FAILURES {
        HealthDecision::Reconnect
    } else if consecutive_failures >= DEGRADE_AFTER_FAILURES {
        HealthDecision::Degraded
    } else {
        HealthDecision::Healthy
    }
}

fn backoff_delay_ms(base_ms: u64, attempt: u32) -> u64 {
    let exponent = attempt.saturating_sub(1).min(16);
    base_ms
        .saturating_mul(1u64 << exponent)
        .min(MAX_RECONNECT_BACKOFF_MS)
}

fn ping_timeout_ms(interval_ms: u64) -> u64 {
    interval_ms.clamp(500, MAX_PING_TIMEOUT_MS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReconnectOutcome {
    Recovered,
    Failed,
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub confirmation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionStats {
    pub uptime_seconds: u64,
    pub total_calls: u64,
    pub error_count: u64,
    pub avg_latency_ms: f64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpLogEntry {
    pub timestamp: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionInfo {
    pub id: String,
    pub name: String,
    pub status: String,
    pub status_detail: Option<String>,
    pub tool_count: usize,
    pub tools: Vec<McpToolInfo>,
    pub stats: ConnectionStats,
    pub error: Option<String>,
}

struct ActiveConnection {
    name: String,
    running: RunningService<RoleClient, ()>,
    tool_names: Vec<String>,
    tools: Vec<McpToolInfo>,
    started_at: Instant,
    stats: CallStats,
    status: Arc<StdMutex<ConnectionStatus>>,
    stderr_buffer: Arc<StdMutex<VecDeque<String>>>,
    shutdown: watch::Sender<bool>,
}

#[derive(Clone)]
struct CallStats {
    total_calls: Arc<AtomicU64>,
    error_count: Arc<AtomicU64>,
    latency_samples: Arc<StdMutex<Vec<u64>>>,
    last_error: Arc<StdMutex<Option<String>>>,
}

impl CallStats {
    fn new() -> Self {
        Self {
            total_calls: Arc::new(AtomicU64::new(0)),
            error_count: Arc::new(AtomicU64::new(0)),
            latency_samples: Arc::new(StdMutex::new(Vec::new())),
            last_error: Arc::new(StdMutex::new(None)),
        }
    }
}

#[derive(Clone)]
struct McpManagerInner {
    connections: Arc<Mutex<HashMap<String, ActiveConnection>>>,
    tools: Arc<Mutex<ToolRegistry>>,
    runtime_manager: Option<Arc<RuntimeManager>>,
    connect_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    audit_sender: Option<McpAuditSender>,
}

struct EstablishedConnection {
    running: RunningService<RoleClient, ()>,
    tool_names: Vec<String>,
    tools: Vec<McpToolInfo>,
    started_at: Instant,
    stats: CallStats,
}

impl McpManagerInner {
    fn new(tools: Arc<Mutex<ToolRegistry>>) -> Self {
        Self {
            connections: Arc::new(Mutex::new(HashMap::new())),
            tools,
            runtime_manager: None,
            connect_locks: Arc::new(Mutex::new(HashMap::new())),
            audit_sender: None,
        }
    }

    async fn connect_lock(&self, id: &str) -> Arc<Mutex<()>> {
        let mut locks = self.connect_locks.lock().await;
        locks
            .entry(id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    async fn validate_runtime(
        &self,
        config: &McpServerConfig,
        status: &Arc<StdMutex<ConnectionStatus>>,
    ) -> Result<()> {
        let Some(rm) = &self.runtime_manager else {
            return Ok(());
        };
        let Some(rt) = agent_runtime::toolchain::RuntimeType::infer_from_command(&config.command)
        else {
            return Ok(());
        };

        if let Err(msg) = rm.validate_runtime(&rt).await {
            let err_msg = format!(
                "MCP server '{}' runtime validation failed: {}",
                config.name, msg
            );
            log::error!("{}", err_msg);
            McpServerManager::set_status(status, ConnectionStatus::Error(err_msg.clone()));
            return Err(AppError::Mcp(err_msg));
        }
        Ok(())
    }

    async fn register_tools(
        &self,
        config: &McpServerConfig,
        mcp_tools: &[McpTool],
        peer: rmcp::service::Peer<rmcp::service::RoleClient>,
        stats: &CallStats,
    ) -> (Vec<String>, Vec<McpToolInfo>) {
        let mut tool_names: Vec<String> = Vec::new();
        let mut tool_details: Vec<McpToolInfo> = Vec::new();
        let mut tool_registry = self.tools.lock().await;

        for mcp_tool in mcp_tools {
            let tool_name = mcp_tool.name.to_string();
            let input_schema: Value = serde_json::to_value(&*mcp_tool.input_schema)
                .unwrap_or_else(|_| Value::Object(Map::new()));
            let description = mcp_tool.description.as_deref().unwrap_or("").to_string();

            let tool_config = config.tool_configs.get(&tool_name);
            let enabled = tool_config.map(|c| c.enabled).unwrap_or(true);
            let confirmation = tool_config
                .map(|c| c.confirmation.clone())
                .unwrap_or(ConfirmationMode::AutoAllow);

            tool_details.push(McpToolInfo {
                name: tool_name.clone(),
                description: description.clone(),
                enabled,
                confirmation: confirmation.as_str().to_string(),
            });

            if !enabled {
                log::info!(
                    "MCP tool '{}' on '{}' is disabled by config, skipping registration",
                    tool_name,
                    config.name
                );
                continue;
            }

            let wrapper = Arc::new(McpToolWrapper {
                registered_name: format!("{}__{}", config.name, tool_name),
                inner_name: tool_name.clone(),
                inner_description: description,
                inner_parameters: input_schema,
                peer: peer.clone(),
                confirmation,
                server_id: config.id.clone(),
                server_name: config.name.clone(),
                audit_sender: self.audit_sender.clone(),
                total_calls: stats.total_calls.clone(),
                error_count: stats.error_count.clone(),
                latency_samples: stats.latency_samples.clone(),
                last_error: stats.last_error.clone(),
            });

            let registered_name = wrapper.registered_name.clone();
            let entry = match wrapper.into_entry() {
                Ok(entry) => entry,
                Err(e) => {
                    log::warn!(
                        "Skipping MCP tool '{}' on '{}': invalid registered name ({})",
                        tool_name,
                        config.name,
                        e
                    );
                    continue;
                }
            };

            if tool_registry.is_registered(&registered_name) {
                tool_registry.unregister(&registered_name);
            }
            tool_registry.register_mcp(&config.name, &registered_name, entry, true);
            tool_names.push(registered_name);
        }

        (tool_names, tool_details)
    }

    async fn establish(
        &self,
        config: &McpServerConfig,
        status: &Arc<StdMutex<ConnectionStatus>>,
        stderr_buffer: &Arc<StdMutex<VecDeque<String>>>,
        shutdown: watch::Receiver<bool>,
    ) -> Result<EstablishedConnection> {
        self.validate_runtime(config, status).await?;

        let (running, cmd_display) = if config.is_http() {
            let transport =
                crate::mcp::transport::HttpTransport::from_config(config).map_err(|e| {
                    AppError::Mcp(format!(
                        "Invalid MCP HTTP transport for '{}': {}",
                        config.name, e
                    ))
                })?;
            let display = config.url.clone().unwrap_or_default();
            log::info!(
                "Connecting MCP server '{}' over HTTP: {}",
                config.name,
                display
            );
            let running = ().serve(transport).await.map_err(|e| {
                McpServerManager::set_status(
                    status,
                    ConnectionStatus::Error(format!("MCP handshake failed: {}", e)),
                );
                AppError::Mcp(format!(
                    "MCP handshake failed for '{}' (url: `{}`): {}",
                    config.name, display, e
                ))
            })?;
            (running, display)
        } else {
            let cmd = McpServerManager::build_command(config);

            log::info!(
                "Spawning MCP server '{}': {} {:?}",
                config.name,
                config.command,
                config.args
            );

            let (transport, stderr_opt) = TokioChildProcess::builder(cmd)
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| {
                    AppError::Mcp(format!(
                        "Failed to spawn MCP server '{}' (command: `{} {:?}`): {}",
                        config.name, config.command, config.args, e
                    ))
                })?;

            McpServerManager::capture_stderr(
                stderr_opt,
                stderr_buffer.clone(),
                config.name.clone(),
                shutdown,
            );

            let cmd_display = format!("{} {:?}", config.command, config.args);
            let running = ().serve(transport).await.map_err(|e| {
                McpServerManager::set_status(
                    status,
                    ConnectionStatus::Error(format!("MCP handshake failed: {}", e)),
                );
                AppError::Mcp(format!(
                    "MCP handshake failed for '{}' (command: `{}`): {}",
                    config.name, cmd_display, e
                ))
            })?;
            (running, cmd_display)
        };

        let mcp_tools: Vec<McpTool> = running.list_all_tools().await.map_err(|e| {
            McpServerManager::set_status(
                status,
                ConnectionStatus::Error(format!("Failed to list tools: {}", e)),
            );
            AppError::Mcp(format!(
                "Failed to list MCP tools for '{}' (command: `{}`): {}",
                config.name, cmd_display, e
            ))
        })?;

        let peer = running.peer().clone();
        let started_at = Instant::now();
        let stats = CallStats::new();

        let (tool_names, tools) = self.register_tools(config, &mcp_tools, peer, &stats).await;

        McpServerManager::set_status(status, ConnectionStatus::Ready);

        log::info!(
            "MCP server '{}' connected with {} tools",
            config.name,
            mcp_tools.len()
        );

        Ok(EstablishedConnection {
            running,
            tool_names,
            tools,
            started_at,
            stats,
        })
    }
}

pub struct McpServerManager {
    inner: McpManagerInner,
}

impl McpServerManager {
    pub fn new(tools: Arc<Mutex<ToolRegistry>>) -> Self {
        Self {
            inner: McpManagerInner::new(tools),
        }
    }

    pub fn with_runtime_manager(mut self, rm: Arc<RuntimeManager>) -> Self {
        self.inner.runtime_manager = Some(rm);
        self
    }

    pub fn with_audit_sender(mut self, sender: McpAuditSender) -> Self {
        self.inner.audit_sender = Some(sender);
        self
    }

    pub async fn connect(&self, config: &McpServerConfig) -> Result<()> {
        let lock = self.inner.connect_lock(&config.id).await;
        let _guard = lock.lock().await;
        self.connect_locked(config).await
    }

    async fn connect_locked(&self, config: &McpServerConfig) -> Result<()> {
        let mut guard = self.inner.connections.lock().await;
        self.connect_with_guard(config, &mut guard).await
    }

    pub async fn connect_if_absent(&self, config: &McpServerConfig) -> Result<()> {
        let lock = self.inner.connect_lock(&config.id).await;
        let _guard = lock.lock().await;

        if self.is_connected(&config.id).await {
            return Ok(());
        }

        self.connect_locked(config).await
    }

    async fn connect_with_guard(
        &self,
        config: &McpServerConfig,
        guard: &mut HashMap<String, ActiveConnection>,
    ) -> Result<()> {
        if guard.contains_key(&config.id) {
            self.disconnect_inner(&config.id, guard).await;
        }

        let status = Arc::new(StdMutex::new(ConnectionStatus::Starting));
        let stderr_buffer = Arc::new(StdMutex::new(VecDeque::with_capacity(STDERR_BUFFER_LINES)));
        let (shutdown_tx, health_rx) = watch::channel(false);

        let established = self
            .inner
            .establish(config, &status, &stderr_buffer, shutdown_tx.subscribe())
            .await?;

        let connection = ActiveConnection {
            name: config.name.clone(),
            running: established.running,
            tool_names: established.tool_names,
            tools: established.tools,
            started_at: established.started_at,
            stats: established.stats,
            status: status.clone(),
            stderr_buffer,
            shutdown: shutdown_tx,
        };

        let conn_id = config.id.clone();
        guard.insert(conn_id.clone(), connection);

        let _health_handle = Self::spawn_health_worker(
            self.inner.clone(),
            config.clone(),
            conn_id,
            config
                .startup
                .health_check_interval_ms
                .max(MIN_HEALTH_INTERVAL_MS),
            health_rx,
        );

        Ok(())
    }

    fn build_command(config: &McpServerConfig) -> Command {
        #[allow(unused_mut)]
        let mut cmd = Command::new(&config.command);
        cmd.args(&config.args);

        #[cfg(target_os = "windows")]
        {
            let lower = config.command.to_lowercase();
            if lower.ends_with(".cmd") || lower.ends_with(".bat") {
                let display = format!("{} {}", config.command, config.args.join(" "));
                drop(cmd);
                let mut wrapped = Command::new("cmd");
                wrapped.arg("/c");
                wrapped.arg(&config.command);
                wrapped.args(&config.args);
                log::info!(
                    "MCP server '{}': wrapped batch command with `cmd /c {}`",
                    config.name,
                    display
                );
                cmd = wrapped;
            }
        }

        cmd.kill_on_drop(true);
        if let Some(env_vars) = &config.env {
            for entry in env_vars {
                if let Some(value) = entry.plaintext() {
                    cmd.env(&entry.key, value);
                }
            }
        }
        cmd
    }

    fn capture_stderr(
        stderr: Option<ChildStderr>,
        buffer: Arc<StdMutex<VecDeque<String>>>,
        name: String,
        mut shutdown: watch::Receiver<bool>,
    ) {
        let Some(stderr) = stderr else {
            return;
        };

        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut line = String::new();
            loop {
                if *shutdown.borrow() {
                    break;
                }
                line.clear();
                let read = tokio::select! {
                    changed = shutdown.changed() => {
                        if changed.is_err() || *shutdown.borrow() {
                            break;
                        }
                        continue;
                    }
                    res = reader.read_line(&mut line) => res,
                };
                match read {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let trimmed = line.trim_end().to_string();
                        if !trimmed.is_empty() {
                            log::warn!("[MCP stderr: {}] {}", name, trimmed);
                            let mut buffer = buffer.lock().unwrap_or_else(|e| e.into_inner());
                            if buffer.len() >= STDERR_BUFFER_LINES {
                                buffer.pop_front();
                            }
                            buffer.push_back(trimmed);
                        }
                    }
                }
            }
        });
    }

    fn spawn_health_worker(
        inner: McpManagerInner,
        config: McpServerConfig,
        conn_id: String,
        interval_ms: u64,
        mut shutdown: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let name = config.name.clone();
            let mut consecutive_failures: u32 = 0;

            loop {
                tokio::select! {
                    changed = shutdown.changed() => {
                        if changed.is_err() || *shutdown.borrow() {
                            return;
                        }
                        continue;
                    }
                    _ = sleep(Duration::from_millis(interval_ms)) => {}
                }

                let snapshot = {
                    let guard = inner.connections.lock().await;
                    guard.get(&conn_id).map(|conn| {
                        (
                            conn.running.peer().clone(),
                            conn.running.is_closed(),
                            conn.status.clone(),
                            conn.stats.last_error.clone(),
                        )
                    })
                };
                let Some((peer, closed, status, last_error)) = snapshot else {
                    return;
                };

                let (healthy, failure_reason) = if closed {
                    (
                        false,
                        "Connection closed unexpectedly (process may have crashed)".to_string(),
                    )
                } else {
                    let ping = tokio::select! {
                        changed = shutdown.changed() => {
                            if changed.is_err() || *shutdown.borrow() {
                                return;
                            }
                            continue;
                        }
                        result = tokio::time::timeout(
                            Duration::from_millis(ping_timeout_ms(interval_ms)),
                            peer.send_request(ClientRequest::PingRequest(PingRequest::default())),
                        ) => result,
                    };
                    match ping {
                        Ok(Ok(_)) => (true, String::new()),
                        Ok(Err(e)) => (false, format!("Health ping failed: {}", e)),
                        Err(_) => (false, "Health ping timed out".to_string()),
                    }
                };

                if healthy {
                    consecutive_failures = 0;
                    let guard = inner.connections.lock().await;
                    if let Some(conn) = guard.get(&conn_id) {
                        if matches!(
                            Self::status_snapshot(&conn.status),
                            ConnectionStatus::Degraded
                        ) {
                            Self::set_status(&conn.status, ConnectionStatus::Ready);
                            log::info!("MCP health: '{}' restored to Ready", name);
                        }
                    }
                    continue;
                }

                consecutive_failures = consecutive_failures.saturating_add(1);
                log::warn!(
                    "MCP health: '{}' ping failed ({}/{}): {}",
                    name,
                    consecutive_failures,
                    RECONNECT_AFTER_FAILURES,
                    failure_reason
                );
                if let Ok(mut last) = last_error.lock() {
                    *last = Some(failure_reason.clone());
                }

                match health_decision(consecutive_failures, closed) {
                    HealthDecision::Healthy => {}
                    HealthDecision::Degraded => {
                        let guard = inner.connections.lock().await;
                        if let Some(conn) = guard.get(&conn_id) {
                            if matches!(
                                Self::status_snapshot(&conn.status),
                                ConnectionStatus::Ready | ConnectionStatus::Degraded
                            ) {
                                Self::set_status(&conn.status, ConnectionStatus::Degraded);
                                log::warn!(
                                    "MCP health: '{}' degraded after {} consecutive failures: {}",
                                    name,
                                    consecutive_failures,
                                    failure_reason
                                );
                            }
                        }
                    }
                    HealthDecision::Reconnect => {
                        log::warn!(
                            "MCP health: '{}' unhealthy ({}), attempting reconnect",
                            name,
                            failure_reason
                        );
                        match Self::reconnect_connection(
                            &inner,
                            &config,
                            &conn_id,
                            &status,
                            &mut shutdown,
                        )
                        .await
                        {
                            ReconnectOutcome::Recovered => {
                                consecutive_failures = 0;
                                log::info!("MCP health: '{}' reconnected", name);
                            }
                            ReconnectOutcome::Failed => {
                                log::error!("MCP health: '{}' reconnect attempts exhausted", name);
                                return;
                            }
                            ReconnectOutcome::Shutdown => return,
                        }
                    }
                }
            }
        })
    }

    async fn wait_or_shutdown(shutdown: &mut watch::Receiver<bool>, delay_ms: u64) -> bool {
        if *shutdown.borrow() {
            return false;
        }
        if delay_ms == 0 {
            return true;
        }
        tokio::select! {
            changed = shutdown.changed() => changed.is_ok() && !*shutdown.borrow(),
            _ = sleep(Duration::from_millis(delay_ms)) => !*shutdown.borrow(),
        }
    }

    async fn reconnect_connection(
        inner: &McpManagerInner,
        config: &McpServerConfig,
        conn_id: &str,
        expected_status: &Arc<StdMutex<ConnectionStatus>>,
        shutdown: &mut watch::Receiver<bool>,
    ) -> ReconnectOutcome {
        let max_attempts = config.startup.max_retries.saturating_add(1);
        let base_delay = config.startup.retry_delay_ms;

        for attempt in 1..=max_attempts {
            let delay = backoff_delay_ms(base_delay, attempt);
            if !Self::wait_or_shutdown(shutdown, delay).await {
                return ReconnectOutcome::Shutdown;
            }

            let lock = inner.connect_lock(conn_id).await;
            let _connect_guard = lock.lock().await;

            let (stderr_buffer, shutdown_tx) = {
                let guard = inner.connections.lock().await;
                match guard.get(conn_id) {
                    Some(conn) if Arc::ptr_eq(&conn.status, expected_status) => {
                        (conn.stderr_buffer.clone(), conn.shutdown.clone())
                    }
                    _ => return ReconnectOutcome::Shutdown,
                }
            };
            if *shutdown.borrow() {
                return ReconnectOutcome::Shutdown;
            }

            Self::set_status(expected_status, ConnectionStatus::Starting);

            let established = inner
                .establish(
                    config,
                    expected_status,
                    &stderr_buffer,
                    shutdown_tx.subscribe(),
                )
                .await;

            match established {
                Ok(est) => {
                    let EstablishedConnection {
                        running,
                        tool_names: new_tool_names,
                        tools: new_tools,
                        started_at,
                        stats,
                    } = est;
                    let committed = {
                        let mut guard = inner.connections.lock().await;
                        match guard.get_mut(conn_id) {
                            Some(conn) if Arc::ptr_eq(&conn.status, expected_status) => {
                                let stale: Vec<String> = conn
                                    .tool_names
                                    .iter()
                                    .filter(|name| !new_tool_names.contains(name))
                                    .cloned()
                                    .collect();
                                if !stale.is_empty() {
                                    let mut tool_registry = inner.tools.lock().await;
                                    for name in &stale {
                                        if tool_registry.is_registered(name) {
                                            tool_registry.unregister(name);
                                        }
                                    }
                                }
                                let old_running = std::mem::replace(&mut conn.running, running);
                                conn.tool_names = new_tool_names;
                                conn.tools = new_tools;
                                conn.started_at = started_at;
                                conn.stats = stats;
                                Self::set_status(&conn.status, ConnectionStatus::Ready);
                                Ok(old_running)
                            }
                            _ => Err((running, new_tool_names)),
                        }
                    };

                    match committed {
                        Ok(mut old_running) => {
                            if let Err(e) = old_running.close().await {
                                log::warn!(
                                    "Error closing stale MCP connection '{}': {}",
                                    conn_id,
                                    e
                                );
                            }
                            return ReconnectOutcome::Recovered;
                        }
                        Err((mut running, stale_names)) => {
                            {
                                let mut tool_registry = inner.tools.lock().await;
                                for name in &stale_names {
                                    if tool_registry.is_registered(name) {
                                        tool_registry.unregister(name);
                                    }
                                }
                            }
                            let _ = running.close().await;
                            return ReconnectOutcome::Shutdown;
                        }
                    }
                }
                Err(e) => {
                    let last_error = e.to_string();
                    log::warn!(
                        "MCP reconnect '{}' attempt {}/{} failed: {}",
                        config.name,
                        attempt,
                        max_attempts,
                        e
                    );
                    let guard = inner.connections.lock().await;
                    if let Some(conn) = guard.get(conn_id) {
                        if Arc::ptr_eq(&conn.status, expected_status) {
                            if let Ok(mut last) = conn.stats.last_error.lock() {
                                *last = Some(last_error.clone());
                            }
                            Self::set_status(
                                &conn.status,
                                ConnectionStatus::Error(last_error.clone()),
                            );
                        }
                    }
                }
            }
        }

        ReconnectOutcome::Failed
    }

    fn set_status(status: &Arc<StdMutex<ConnectionStatus>>, next: ConnectionStatus) {
        let mut guard = status.lock().unwrap_or_else(|e| e.into_inner());
        *guard = next;
    }

    fn status_snapshot(status: &Arc<StdMutex<ConnectionStatus>>) -> ConnectionStatus {
        let guard = status.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    }

    pub async fn disconnect(&self, id: &str) -> Result<()> {
        let mut guard = self.inner.connections.lock().await;
        self.disconnect_inner(id, &mut guard).await;
        Ok(())
    }

    async fn disconnect_inner(&self, id: &str, guard: &mut HashMap<String, ActiveConnection>) {
        if let Some(conn) = guard.remove(id) {
            let _ = conn.shutdown.send(true);
            Self::set_status(&conn.status, ConnectionStatus::Stopping);

            {
                let mut tool_registry = self.inner.tools.lock().await;
                for tool_name in &conn.tool_names {
                    if tool_registry.is_registered(tool_name) {
                        tool_registry.unregister(tool_name);
                    }
                }
            }

            let mut running = conn.running;
            if let Err(e) = running.close().await {
                log::warn!("Error closing MCP connection '{}': {}", id, e);
            }
            log::info!("MCP server '{}' disconnected", conn.name);
        }
    }

    pub async fn restart(&self, id: &str) -> Result<()> {
        self.disconnect(id).await
    }

    pub async fn list_connections(&self) -> Vec<ConnectionInfo> {
        let guard = self.inner.connections.lock().await;
        guard
            .iter()
            .map(|(id, conn)| {
                let stats = Self::compute_stats(conn);
                let status = Self::status_snapshot(&conn.status);
                let detail = status.error_message().map(|e| e.to_string());
                ConnectionInfo {
                    id: id.clone(),
                    name: conn.name.clone(),
                    status: status.as_str().to_string(),
                    status_detail: detail.clone(),
                    tool_count: conn.tool_names.len(),
                    tools: conn.tools.clone(),
                    stats,
                    error: detail,
                }
            })
            .collect()
    }

    pub async fn get_connection_tools(&self, id: &str) -> Vec<McpToolInfo> {
        let guard = self.inner.connections.lock().await;
        guard
            .get(id)
            .map(|conn| conn.tools.clone())
            .unwrap_or_default()
    }

    pub async fn get_connection_stats(&self, id: &str) -> Option<ConnectionStats> {
        let guard = self.inner.connections.lock().await;
        guard.get(id).map(Self::compute_stats)
    }

    pub async fn get_connection_logs(&self, id: &str) -> Vec<String> {
        let guard = self.inner.connections.lock().await;
        guard
            .get(id)
            .map(|conn| {
                let buffer = conn.stderr_buffer.lock().unwrap_or_else(|e| e.into_inner());
                buffer.iter().cloned().collect()
            })
            .unwrap_or_default()
    }

    pub async fn is_connected(&self, id: &str) -> bool {
        let guard = self.inner.connections.lock().await;
        guard
            .get(id)
            .is_some_and(|conn| Self::status_snapshot(&conn.status).is_active())
    }

    pub async fn get_connection_status(&self, id: &str) -> Option<(String, Option<String>)> {
        let guard = self.inner.connections.lock().await;
        guard.get(id).map(|conn| {
            let status = Self::status_snapshot(&conn.status);
            (
                status.as_str().to_string(),
                status.error_message().map(|e| e.to_string()),
            )
        })
    }

    fn compute_stats(conn: &ActiveConnection) -> ConnectionStats {
        let uptime = conn.started_at.elapsed().as_secs();
        let total_calls = conn.stats.total_calls.load(Ordering::Relaxed);
        let error_count = conn.stats.error_count.load(Ordering::Relaxed);
        let avg_latency_ms = {
            let samples = conn
                .stats
                .latency_samples
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if samples.is_empty() {
                0.0
            } else {
                let sum: u64 = samples.iter().sum();
                (sum as f64 / samples.len() as f64) / 1_000_000.0
            }
        };
        let last_error = conn
            .stats
            .last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        ConnectionStats {
            uptime_seconds: uptime,
            total_calls,
            error_count,
            avg_latency_ms,
            last_error,
        }
    }

    pub async fn shutdown_all(&self) {
        let ids: Vec<String> = {
            let guard = self.inner.connections.lock().await;
            guard.keys().cloned().collect()
        };
        for id in &ids {
            self.disconnect(id).await.unwrap_or_else(|e| {
                log::error!("Error disconnecting MCP server '{}': {}", id, e);
            });
        }
    }

    pub async fn connect_all(&self, configs: &[McpServerConfig]) {
        let groups = Self::priority_groups(configs);

        for (i, (priority, cfgs)) in groups.iter().enumerate() {
            log::info!(
                "MCP auto-connect: starting priority group {} ({} server(s))",
                priority,
                cfgs.len()
            );

            for cfg in cfgs {
                let delay = cfg.startup.delay_ms;
                if delay > 0 {
                    sleep(Duration::from_millis(delay)).await;
                }
            }

            for cfg in cfgs {
                self.connect_with_retry(cfg).await;
            }

            if i < groups.len() - 1 {
                sleep(Duration::from_millis(GROUP_DELAY_MS)).await;
            }
        }
    }

    fn priority_groups(configs: &[McpServerConfig]) -> Vec<(u32, Vec<McpServerConfig>)> {
        let mut groups: HashMap<u32, Vec<McpServerConfig>> = HashMap::new();
        for cfg in configs {
            if !cfg.should_auto_connect() {
                log::info!(
                    "MCP server '{}': skipping auto-connect (startup policy disabled)",
                    cfg.name
                );
                continue;
            }
            let priority = cfg.startup.priority.unwrap_or(99);
            groups.entry(priority).or_default().push(cfg.clone());
        }

        let mut priorities: Vec<u32> = groups.keys().copied().collect();
        priorities.sort_unstable();
        priorities
            .into_iter()
            .filter_map(|priority| groups.remove(&priority).map(|cfgs| (priority, cfgs)))
            .collect()
    }

    async fn connect_with_retry(&self, cfg: &McpServerConfig) {
        let max_retries = cfg.startup.max_retries;
        let retry_delay = cfg.startup.retry_delay_ms;
        let mut attempt = 0;

        loop {
            attempt += 1;
            match self.connect(cfg).await {
                Ok(()) => break,
                Err(e) => {
                    if attempt <= max_retries {
                        log::warn!(
                            "MCP connect '{}' attempt {}/{} failed: {}. Retrying in {}ms...",
                            cfg.name,
                            attempt,
                            max_retries + 1,
                            e,
                            retry_delay
                        );
                        sleep(Duration::from_millis(retry_delay)).await;
                    } else {
                        log::error!(
                            "MCP connect '{}' failed after {} attempts: {}",
                            cfg.name,
                            max_retries + 1,
                            e
                        );
                        break;
                    }
                }
            }
        }
    }
}

pub struct McpToolWrapper {
    registered_name: String,
    inner_name: String,
    inner_description: String,
    inner_parameters: Value,
    peer: rmcp::service::Peer<rmcp::service::RoleClient>,
    confirmation: ConfirmationMode,
    server_id: String,
    server_name: String,
    audit_sender: Option<McpAuditSender>,
    total_calls: Arc<AtomicU64>,
    error_count: Arc<AtomicU64>,
    latency_samples: Arc<StdMutex<Vec<u64>>>,
    last_error: Arc<StdMutex<Option<String>>>,
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;

    #[test]
    fn audit_entry_maps_confirmation_and_errors() {
        let confirmed = build_audit_entry(
            "srv-1",
            "github",
            "create_issue",
            &ConfirmationMode::ConfirmOnce,
            Some("{\"repo\":\"acme/app\"}".to_string()),
            Some("ok".to_string()),
            42,
            true,
            None,
        );
        assert_eq!(confirmed.server_id, "srv-1");
        assert_eq!(confirmed.server_name, "github");
        assert_eq!(confirmed.tool_name, "create_issue");
        assert_eq!(confirmed.confirmation_mode.as_deref(), Some("confirm_once"));
        assert!(confirmed.user_confirmed);
        assert!(confirmed.success);
        assert_eq!(confirmed.duration_ms, 42);

        let failed = build_audit_entry(
            "srv-1",
            "github",
            "merge_pr",
            &ConfirmationMode::AutoAllow,
            None,
            None,
            5,
            false,
            Some("timeout".to_string()),
        );
        assert_eq!(failed.confirmation_mode.as_deref(), Some("auto_allow"));
        assert!(!failed.user_confirmed);
        assert!(!failed.success);
        assert_eq!(failed.error_message.as_deref(), Some("timeout"));
    }

    #[tokio::test]
    async fn health_worker_exits_on_shutdown_signal() {
        let inner = McpManagerInner::new(Arc::new(Mutex::new(ToolRegistry::new())));
        let config = McpServerConfig {
            id: "missing".to_string(),
            name: "test".to_string(),
            command: "node".to_string(),
            args: Vec::new(),
            env: None,
            transport: Default::default(),
            url: None,
            headers: None,
            description: None,
            tags: Vec::new(),
            source: None,
            startup: Default::default(),
            auto_connect: false,
            tool_configs: HashMap::new(),
            runtime: String::new(),
        };
        let (tx, rx) = watch::channel(false);
        let handle =
            McpServerManager::spawn_health_worker(inner, config, "missing".to_string(), 5, rx);
        let _ = tx.send(true);
        tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .expect("health worker should exit after shutdown signal")
            .expect("health worker task should not panic");
    }
}

#[allow(clippy::too_many_arguments)]
fn build_audit_entry(
    server_id: &str,
    server_name: &str,
    tool_name: &str,
    confirmation: &ConfirmationMode,
    arguments_snapshot: Option<String>,
    result_summary: Option<String>,
    duration_ms: i64,
    success: bool,
    error_message: Option<String>,
) -> McpAuditEntry {
    McpAuditEntry {
        server_id: server_id.to_string(),
        server_name: server_name.to_string(),
        tool_name: tool_name.to_string(),
        arguments_snapshot,
        result_summary,
        duration_ms,
        success,
        error_message,
        confirmation_mode: Some(confirmation.as_str().to_string()),
        user_confirmed: matches!(confirmation, ConfirmationMode::ConfirmOnce),
        conversation_id: None,
        agent_iteration: None,
    }
}

impl McpToolWrapper {
    fn into_entry(self: &Arc<Self>) -> std::result::Result<ToolEntry, String> {
        let name = ToolName::new(self.registered_name.clone()).map_err(|e| e.to_string())?;

        let wrapper = self.clone();
        let dynamic = DynamicTool::new(
            name,
            self.inner_description.clone(),
            self.inner_parameters.clone(),
            move |args: Value| {
                let wrapper = wrapper.clone();
                Box::pin(async move { wrapper.call_json(args).await })
            },
        );

        let annotations = match self.confirmation {
            ConfirmationMode::AutoAllow => rig::completion::ToolAnnotations::default()
                .with_read_only(true)
                .with_destructive(false)
                .with_open_world(true),
            _ => rig::completion::ToolAnnotations::default()
                .with_read_only(false)
                .with_destructive(true)
                .with_open_world(true),
        };

        Ok(ToolEntry::from_dynamic(
            dynamic.with_annotations(annotations),
        ))
    }

    async fn call_json(
        &self,
        input: Value,
    ) -> std::result::Result<rig::tool::ToolOutput, rig::tool::ToolExecutionError> {
        use rig::tool::ToolExecutionError;

        let start = Instant::now();

        let arguments = match input {
            Value::Object(map) => map,
            other => {
                let mut map = Map::new();
                map.insert("value".to_string(), other);
                map
            }
        };
        let arguments_snapshot = Some(Value::Object(arguments.clone()).to_string());

        let params = rmcp::model::CallToolRequestParams::new(self.inner_name.clone())
            .with_arguments(arguments);

        let response = self.peer.call_tool(params).await;
        let (outcome, result_summary, error_message) = match response {
            Ok(result) => {
                self.total_calls.fetch_add(1, Ordering::Relaxed);
                let elapsed_ns = start.elapsed().as_nanos() as u64;
                if let Ok(mut samples) = self.latency_samples.lock() {
                    samples.push(elapsed_ns);
                    if samples.len() > 100 {
                        samples.remove(0);
                    }
                }
                let summary = Self::result_preview(&result);
                let outcome = Self::render_result(&result);
                let error_message = outcome.as_ref().err().map(|error| error.to_string());
                if let Some(error) = &error_message {
                    self.error_count.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut last) = self.last_error.lock() {
                        *last = Some(error.clone());
                    }
                }
                (outcome, Some(summary), error_message)
            }
            Err(error) => {
                self.error_count.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut last) = self.last_error.lock() {
                    *last = Some(error.to_string());
                }
                let message = format!("MCP tool '{}' error: {}", self.inner_name, error);
                (
                    Err(ToolExecutionError::other(message.clone())),
                    None,
                    Some(message),
                )
            }
        };

        self.record_audit(
            arguments_snapshot,
            result_summary,
            start.elapsed().as_millis() as i64,
            outcome.is_ok(),
            error_message,
        );
        outcome
    }

    fn result_preview(result: &rmcp::model::CallToolResult) -> String {
        let items: Vec<String> = result
            .content
            .iter()
            .map(|content| match content.as_text() {
                Some(text) => text.text.clone(),
                None => format!("{:?}", content),
            })
            .collect();
        serde_json::to_string(&items).unwrap_or_default()
    }

    fn record_audit(
        &self,
        arguments_snapshot: Option<String>,
        result_summary: Option<String>,
        duration_ms: i64,
        success: bool,
        error_message: Option<String>,
    ) {
        let Some(sender) = &self.audit_sender else {
            return;
        };
        let entry = build_audit_entry(
            &self.server_id,
            &self.server_name,
            &self.inner_name,
            &self.confirmation,
            arguments_snapshot,
            result_summary,
            duration_ms,
            success,
            error_message,
        );
        if let Err(error) = sender.send(entry) {
            log::warn!("MCP audit event dropped: {}", error);
        }
    }

    fn render_result(
        result: &rmcp::model::CallToolResult,
    ) -> std::result::Result<rig::tool::ToolOutput, rig::tool::ToolExecutionError> {
        use rig::tool::{ToolExecutionError, ToolOutput};

        let items: Vec<Value> = result
            .content
            .iter()
            .map(|c| match c.as_text() {
                Some(text) => Value::String(text.text.clone()),
                None => Value::String(format!("{:?}", c)),
            })
            .collect();

        let result_value = if let Some(structured) = result.structured_content.clone() {
            structured
        } else if result.content.is_empty() {
            Value::Null
        } else if result.content.len() == 1 {
            match result.content[0].as_text() {
                Some(text) => Value::String(text.text.clone()),
                None => Value::Array(items),
            }
        } else {
            Value::Array(items)
        };

        let text = serde_json::to_string(&result_value).map_err(|e| {
            ToolExecutionError::other(format!("failed to serialize MCP result: {}", e))
        })?;

        if result.is_error.unwrap_or(false) {
            return Err(ToolExecutionError::other(text));
        }

        Ok(ToolOutput::text(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::config::{EnvValue, StartupPolicy};
    use rmcp::model::{CallToolResult, Content};

    fn result(content: Vec<Content>, structured: Option<Value>, is_error: bool) -> CallToolResult {
        let mut value = serde_json::json!({
            "content": serde_json::to_value(&content).expect("content 应可序列化"),
            "isError": is_error,
        });
        if let Some(structured) = structured {
            value["structuredContent"] = structured;
        }
        serde_json::from_value(value).expect("CallToolResult 应能反序列化")
    }

    #[tokio::test]
    async fn connect_lock_is_shared_per_server() {
        let manager = McpServerManager::new(Arc::new(Mutex::new(ToolRegistry::new())));

        let first = manager.inner.connect_lock("alpha").await;
        let second = manager.inner.connect_lock("alpha").await;
        let other = manager.inner.connect_lock("beta").await;

        assert!(Arc::ptr_eq(&first, &second), "同一服务器应共享串行锁");
        assert!(!Arc::ptr_eq(&first, &other), "不同服务器应使用不同锁");
    }

    #[test]
    fn render_result_prefers_structured_content() {
        let value = McpToolWrapper::render_result(&result(
            vec![Content::text("ignored")],
            Some(serde_json::json!({ "rows": 3 })),
            false,
        ))
        .expect("成功结果应可渲染");

        let parsed: Value = serde_json::from_str(&value.render()).expect("渲染结果应为 JSON");
        assert_eq!(parsed, serde_json::json!({ "rows": 3 }));
    }

    #[test]
    fn render_result_keeps_single_text() {
        let value =
            McpToolWrapper::render_result(&result(vec![Content::text("hello")], None, false))
                .expect("成功结果应可渲染");

        assert_eq!(value.render(), "\"hello\"");
    }

    #[test]
    fn is_error_becomes_tool_error() {
        let error = McpToolWrapper::render_result(&result(
            vec![Content::text("server exploded")],
            None,
            true,
        ))
        .expect_err("is_error=true 必须落成工具错误");

        assert!(
            error.model_output().as_text().is_some(),
            "错误文本应回灌给模型: {:?}",
            error
        );
    }

    #[test]
    fn health_decision_degrades_then_reconnects() {
        assert_eq!(health_decision(0, false), HealthDecision::Healthy);
        assert_eq!(health_decision(2, false), HealthDecision::Healthy);
        assert_eq!(health_decision(3, false), HealthDecision::Degraded);
        assert_eq!(health_decision(4, false), HealthDecision::Degraded);
        assert_eq!(health_decision(5, false), HealthDecision::Reconnect);
        assert_eq!(health_decision(0, true), HealthDecision::Reconnect);
    }

    #[test]
    fn backoff_delay_grows_exponentially_and_caps() {
        assert_eq!(backoff_delay_ms(2_000, 1), 2_000);
        assert_eq!(backoff_delay_ms(2_000, 2), 4_000);
        assert_eq!(backoff_delay_ms(2_000, 3), 8_000);
        assert_eq!(backoff_delay_ms(2_000, 10), MAX_RECONNECT_BACKOFF_MS);
        assert_eq!(backoff_delay_ms(0, 5), 0);
    }

    #[tokio::test]
    async fn health_worker_reconnects_after_ping_failures() {
        let script = r#"
const fs = require('fs');
const readline = require('readline');
const stateFile = process.env.FAKE_MCP_STATE;
const start = Number(fs.existsSync(stateFile) ? fs.readFileSync(stateFile, 'utf8') : '0') + 1;
fs.writeFileSync(stateFile, String(start));
const unhealthy = start === 1;
const rl = readline.createInterface({ input: process.stdin });
const send = (obj) => process.stdout.write(JSON.stringify(obj) + '\n');
rl.on('line', (line) => {
  if (!line.trim()) return;
  const msg = JSON.parse(line);
  if (msg.method === 'initialize') {
    const version = msg.params && msg.params.protocolVersion ? msg.params.protocolVersion : '2025-03-26';
    send({ jsonrpc: '2.0', id: msg.id, result: { protocolVersion: version, capabilities: { tools: {} }, serverInfo: { name: 'fake', version: '0.1.0' } } });
  } else if (msg.method === 'tools/list') {
    send({ jsonrpc: '2.0', id: msg.id, result: { tools: [] } });
  } else if (msg.method === 'ping') {
    if (unhealthy) {
      send({ jsonrpc: '2.0', id: msg.id, error: { code: -32000, message: 'unhealthy' } });
    } else {
      send({ jsonrpc: '2.0', id: msg.id, result: {} });
    }
  } else if (msg.id !== undefined) {
    send({ jsonrpc: '2.0', id: msg.id, error: { code: -32601, message: 'method not found' } });
  }
});
"#;
        let dir = tempfile::tempdir().expect("tempdir");
        let state_path = dir.path().join("starts.txt");
        let config = McpServerConfig {
            id: "flaky".to_string(),
            name: "flaky".to_string(),
            command: "node".to_string(),
            args: vec!["-e".to_string(), script.to_string()],
            env: Some(vec![EnvValue::new(
                "FAKE_MCP_STATE",
                state_path.to_string_lossy().to_string(),
            )
            .with_sensitive(false)]),
            transport: Default::default(),
            url: None,
            headers: None,
            description: None,
            tags: Vec::new(),
            source: None,
            startup: StartupPolicy {
                max_retries: 3,
                retry_delay_ms: 50,
                health_check_interval_ms: 100,
                ..StartupPolicy::default()
            },
            auto_connect: false,
            tool_configs: HashMap::new(),
            runtime: String::new(),
        };
        let manager = Arc::new(McpServerManager::new(Arc::new(Mutex::new(
            ToolRegistry::new(),
        ))));
        manager.connect(&config).await.expect("initial connect");

        let mut reconnected = false;
        for _ in 0..100 {
            sleep(Duration::from_millis(50)).await;
            let starts = std::fs::read_to_string(&state_path)
                .ok()
                .and_then(|value| value.trim().parse::<u32>().ok())
                .unwrap_or(0);
            if starts >= 2 && manager.is_connected(&config.id).await {
                reconnected = true;
                break;
            }
        }

        assert!(
            reconnected,
            "ping failures should trigger reconnect and recovery"
        );
        let status = manager.get_connection_status(&config.id).await;
        assert_eq!(status.map(|(value, _)| value), Some("ready".to_string()));
        manager.shutdown_all().await;
    }
}
