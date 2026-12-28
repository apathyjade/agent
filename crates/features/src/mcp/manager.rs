use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::time::Instant;

use rig::message::ToolName;
use rig::tool::DynamicTool;
use rmcp::model::Tool as McpTool;
use rmcp::service::{RoleClient, RunningService, ServiceExt};
use rmcp::transport::TokioChildProcess;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{ChildStderr, Command};
use tokio::sync::{watch, Mutex};
use tokio::time::{sleep, Duration};

use agent_engine::tools::convert::ToolEntry;

use crate::mcp::config::{ConfirmationMode, ConnectionStatus, McpServerConfig};
use agent_core::error::{AppError, Result};
use agent_engine::tools::registry::ToolRegistry;
use agent_runtime::toolchain::RuntimeManager;

const STDERR_BUFFER_LINES: usize = 1000;
const MIN_HEALTH_INTERVAL_MS: u64 = 5_000;
const GROUP_DELAY_MS: u64 = 500;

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

pub struct McpServerManager {
    connections: Arc<Mutex<HashMap<String, ActiveConnection>>>,
    tools: Arc<Mutex<ToolRegistry>>,
    runtime_manager: Option<Arc<RuntimeManager>>,
    connect_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl McpServerManager {
    pub fn new(tools: Arc<Mutex<ToolRegistry>>) -> Self {
        Self {
            connections: Arc::new(Mutex::new(HashMap::new())),
            tools,
            runtime_manager: None,
            connect_locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn with_runtime_manager(mut self, rm: Arc<RuntimeManager>) -> Self {
        self.runtime_manager = Some(rm);
        self
    }

    pub async fn connect(&self, config: &McpServerConfig) -> Result<()> {
        let mut guard = self.connections.lock().await;
        self.connect_with_guard(config, &mut guard).await
    }

    pub async fn connect_if_absent(&self, config: &McpServerConfig) -> Result<()> {
        let lock = self.connect_lock(&config.id).await;
        let _guard = lock.lock().await;

        if self.is_connected(&config.id).await {
            return Ok(());
        }

        self.connect(config).await
    }

    async fn connect_lock(&self, id: &str) -> Arc<Mutex<()>> {
        let mut locks = self.connect_locks.lock().await;
        locks
            .entry(id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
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
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let health_rx = shutdown_tx.subscribe();

        self.validate_runtime(config, &status).await?;

        let cmd = Self::build_command(config);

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

        Self::capture_stderr(
            stderr_opt,
            stderr_buffer.clone(),
            config.name.clone(),
            shutdown_rx,
        );

        let cmd_display = format!("{} {:?}", config.command, config.args);
        let running = ().serve(transport).await.map_err(|e| {
            Self::set_status(
                &status,
                ConnectionStatus::Error(format!("MCP handshake failed: {}", e)),
            );
            AppError::Mcp(format!(
                "MCP handshake failed for '{}' (command: `{}`): {}",
                config.name, cmd_display, e
            ))
        })?;

        let mcp_tools: Vec<McpTool> = running.list_all_tools().await.map_err(|e| {
            Self::set_status(
                &status,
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

        let (tool_names, tool_details) = self
            .register_tools(config, &mcp_tools, peer.clone(), &stats)
            .await;

        Self::set_status(&status, ConnectionStatus::Ready);

        let connection = ActiveConnection {
            name: config.name.clone(),
            running,
            tool_names,
            tools: tool_details,
            started_at,
            stats,
            status: status.clone(),
            stderr_buffer: stderr_buffer.clone(),
            shutdown: shutdown_tx,
        };

        let conn_id = config.id.clone();
        guard.insert(conn_id.clone(), connection);

        let _health_handle = Self::spawn_health_worker(
            self.connections.clone(),
            conn_id,
            config.name.clone(),
            config
                .startup
                .health_check_interval_ms
                .max(MIN_HEALTH_INTERVAL_MS),
            health_rx,
        );

        log::info!(
            "MCP server '{}' connected with {} tools",
            config.name,
            mcp_tools.len()
        );
        Ok(())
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
            Self::set_status(status, ConnectionStatus::Error(err_msg.clone()));
            return Err(AppError::Mcp(err_msg));
        }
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
            for (k, v) in env_vars {
                cmd.env(k, v);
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

    fn spawn_health_worker(
        connections: Arc<Mutex<HashMap<String, ActiveConnection>>>,
        conn_id: String,
        name: String,
        interval_ms: u64,
        mut shutdown: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = shutdown.changed() => {
                        if changed.is_err() || *shutdown.borrow() {
                            break;
                        }
                        continue;
                    }
                    _ = sleep(Duration::from_millis(interval_ms)) => {}
                }

                let snapshot = {
                    let guard = connections.lock().await;
                    guard.get(&conn_id).map(|conn| {
                        (
                            conn.running.is_closed(),
                            conn.status.clone(),
                            conn.stats.last_error.clone(),
                        )
                    })
                };
                let Some((closed, status, last_error)) = snapshot else {
                    break;
                };

                if closed {
                    let mut guard = connections.lock().await;
                    let Some(conn) = guard.get_mut(&conn_id) else {
                        break;
                    };
                    if Self::status_snapshot(&conn.status).is_active() {
                        let error_msg =
                            "Connection closed unexpectedly (process may have crashed)".to_string();
                        if let Ok(mut last) = last_error.lock() {
                            *last = Some(error_msg.clone());
                        }
                        Self::set_status(&conn.status, ConnectionStatus::Error(error_msg));
                        log::warn!("MCP health: '{}' connection lost, marked as Error", name);
                    }
                    break;
                }

                if matches!(Self::status_snapshot(&status), ConnectionStatus::Degraded) {
                    let mut guard = connections.lock().await;
                    let Some(conn) = guard.get_mut(&conn_id) else {
                        break;
                    };
                    if matches!(
                        Self::status_snapshot(&conn.status),
                        ConnectionStatus::Degraded
                    ) {
                        Self::set_status(&conn.status, ConnectionStatus::Ready);
                        log::info!("MCP health: '{}' restored to Ready", name);
                    }
                }
            }
        })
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
        let mut guard = self.connections.lock().await;
        self.disconnect_inner(id, &mut guard).await;
        Ok(())
    }

    async fn disconnect_inner(&self, id: &str, guard: &mut HashMap<String, ActiveConnection>) {
        if let Some(conn) = guard.remove(id) {
            let _ = conn.shutdown.send(true);
            Self::set_status(&conn.status, ConnectionStatus::Stopping);

            {
                let mut tool_registry = self.tools.lock().await;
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
        let guard = self.connections.lock().await;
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
        let guard = self.connections.lock().await;
        guard
            .get(id)
            .map(|conn| conn.tools.clone())
            .unwrap_or_default()
    }

    pub async fn get_connection_stats(&self, id: &str) -> Option<ConnectionStats> {
        let guard = self.connections.lock().await;
        guard.get(id).map(Self::compute_stats)
    }

    pub async fn get_connection_logs(&self, id: &str) -> Vec<String> {
        let guard = self.connections.lock().await;
        guard
            .get(id)
            .map(|conn| {
                let buffer = conn.stderr_buffer.lock().unwrap_or_else(|e| e.into_inner());
                buffer.iter().cloned().collect()
            })
            .unwrap_or_default()
    }

    pub async fn is_connected(&self, id: &str) -> bool {
        let guard = self.connections.lock().await;
        guard
            .get(id)
            .is_some_and(|conn| Self::status_snapshot(&conn.status).is_active())
    }

    pub async fn get_connection_status(&self, id: &str) -> Option<(String, Option<String>)> {
        let guard = self.connections.lock().await;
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
            let guard = self.connections.lock().await;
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
    total_calls: Arc<AtomicU64>,
    error_count: Arc<AtomicU64>,
    latency_samples: Arc<StdMutex<Vec<u64>>>,
    last_error: Arc<StdMutex<Option<String>>>,
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;

    #[tokio::test]
    async fn health_worker_exits_on_shutdown_signal() {
        let connections: Arc<Mutex<HashMap<String, ActiveConnection>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = watch::channel(false);
        let handle = McpServerManager::spawn_health_worker(
            connections,
            "missing".to_string(),
            "test".to_string(),
            5,
            rx,
        );
        let _ = tx.send(true);
        tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .expect("health worker should exit after shutdown signal")
            .expect("health worker task should not panic");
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

        let params = rmcp::model::CallToolRequestParams::new(self.inner_name.clone())
            .with_arguments(arguments);

        let result = self.peer.call_tool(params).await.map_err(|e| {
            self.error_count.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut last) = self.last_error.lock() {
                *last = Some(e.to_string());
            }
            ToolExecutionError::other(format!("MCP tool '{}' error: {}", self.inner_name, e))
        })?;

        self.total_calls.fetch_add(1, Ordering::Relaxed);
        let elapsed_ns = start.elapsed().as_nanos() as u64;
        if let Ok(mut samples) = self.latency_samples.lock() {
            samples.push(elapsed_ns);
            if samples.len() > 100 {
                samples.remove(0);
            }
        }

        let outcome = Self::render_result(&result);
        if outcome.is_err() {
            self.error_count.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut last) = self.last_error.lock() {
                *last = outcome.as_ref().err().map(|e| e.to_string());
            }
        }
        outcome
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

        let first = manager.connect_lock("alpha").await;
        let second = manager.connect_lock("alpha").await;
        let other = manager.connect_lock("beta").await;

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
}
