use std::collections::HashMap;

use agent_core::db::models::{McpAuditLogFilter, McpAuditLogRecord, McpTrustedServer};
use agent_core::error::{AppError, Result};
use agent_features::mcp::audit::McpAuditEntry;
use agent_features::mcp::config::{
    is_sensitive_key, ConfirmationMode, EnvValue, McpServerConfig, StartupPolicy, ToolConfig,
    TransportType,
};
use agent_features::mcp::manager::{ConnectionInfo, ConnectionStats, McpToolInfo};
use agent_features::mcp::market::{
    find_builtin_market_item, search_builtin_market, search_market_source, MarketSource,
    McpMarketItem, McpMarketSearchResult,
};
use agent_features::mcp::parser::{parse_command, ParsedMcpCommand};
use agent_features::mcp::templates::{
    builtin_templates, default_confirmation_for_risk, find_template, template_tool_configs,
    McpTemplate, McpTemplateEnv, TOOL_RISK_HIGH,
};
use agent_features::mcp::trust::server_hash;
use serde::{Deserialize, Serialize};

use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpConnectionView {
    pub id: String,
    pub name: String,
    pub status: String,
    pub status_detail: Option<String>,
    pub tool_count: usize,
    pub tools: Vec<McpToolInfo>,
    pub stats: ConnectionStats,
    pub error: Option<String>,
    pub server_hash: String,
    pub trusted: bool,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub env: Vec<EnvValue>,
    pub headers: Vec<EnvValue>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTestResult {
    pub ok: bool,
    pub transport: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateMcpServerRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub transport: Option<TransportType>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: Option<Vec<EnvValue>>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub env: Option<Vec<EnvValue>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTrustInfo {
    pub server_hash: String,
    pub server_name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<EnvValue>,
    pub tools: Vec<McpToolInfo>,
    pub trusted: bool,
    pub trust_level: Option<i64>,
    pub first_trusted_at: Option<String>,
    pub last_connected_at: Option<String>,
}

pub fn audit_entry_to_record(entry: McpAuditEntry) -> McpAuditLogRecord {
    McpAuditLogRecord {
        id: uuid::Uuid::new_v4().to_string(),
        server_id: entry.server_id,
        server_name: entry.server_name,
        tool_name: entry.tool_name,
        arguments_snapshot: entry.arguments_snapshot,
        result_summary: entry.result_summary,
        duration_ms: entry.duration_ms,
        success: entry.success,
        error_message: entry.error_message,
        confirmation_mode: entry.confirmation_mode,
        user_confirmed: entry.user_confirmed,
        conversation_id: entry.conversation_id,
        agent_iteration: entry.agent_iteration,
        created_at: chrono::Utc::now().to_rfc3339(),
    }
}

pub fn spawn_audit_consumer(
    db: std::sync::Arc<tokio::sync::Mutex<agent_core::db::repository::Database>>,
    mut receiver: tokio::sync::mpsc::UnboundedReceiver<McpAuditEntry>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(entry) = receiver.recv().await {
            let record = audit_entry_to_record(entry);
            let db = db.lock().await;
            if let Err(error) = db.insert_mcp_audit_log(&record) {
                log::warn!("MCP audit write failed: {error}");
            }
        }
    })
}

async fn write_audit_record(state: &AppState, record: &McpAuditLogRecord) -> Result<()> {
    let db = state.db.lock().await;
    db.insert_mcp_audit_log(record)
}

async fn record_config_audit(
    state: &AppState,
    server_id: &str,
    server_name: &str,
    action: &str,
    detail: Option<serde_json::Value>,
) {
    let record = McpAuditLogRecord {
        id: uuid::Uuid::new_v4().to_string(),
        server_id: server_id.to_string(),
        server_name: server_name.to_string(),
        tool_name: action.to_string(),
        arguments_snapshot: detail.map(|value| value.to_string()),
        result_summary: None,
        duration_ms: 0,
        success: true,
        error_message: None,
        confirmation_mode: None,
        user_confirmed: false,
        conversation_id: None,
        agent_iteration: None,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    if let Err(error) = write_audit_record(state, &record).await {
        log::warn!("MCP config audit write failed: {error}");
    }
}

fn empty_stats() -> ConnectionStats {
    ConnectionStats {
        uptime_seconds: 0,
        total_calls: 0,
        error_count: 0,
        avg_latency_ms: 0.0,
        last_error: None,
    }
}

fn build_view(
    config: &McpServerConfig,
    active: Option<&ConnectionInfo>,
    trusted: bool,
) -> McpConnectionView {
    let hash = server_hash(config);
    match active {
        Some(info) => McpConnectionView {
            id: info.id.clone(),
            name: info.name.clone(),
            status: info.status.clone(),
            status_detail: info.status_detail.clone(),
            tool_count: info.tool_count,
            tools: info.tools.clone(),
            stats: info.stats.clone(),
            error: info.error.clone(),
            server_hash: hash,
            trusted,
            transport: config.transport.as_str().to_string(),
            command: config.command.clone(),
            args: config.args.clone(),
            url: config.url.clone(),
            env: config.masked_env(),
            headers: config.masked_headers(),
            description: config.description.clone(),
            tags: config.tags.clone(),
            source: config.source.clone(),
        },
        None => McpConnectionView {
            id: config.id.clone(),
            name: config.name.clone(),
            status: if trusted { "stopped" } else { "untrusted" }.to_string(),
            status_detail: None,
            tool_count: 0,
            tools: Vec::new(),
            stats: empty_stats(),
            error: None,
            server_hash: hash,
            trusted,
            transport: config.transport.as_str().to_string(),
            command: config.command.clone(),
            args: config.args.clone(),
            url: config.url.clone(),
            env: config.masked_env(),
            headers: config.masked_headers(),
            description: config.description.clone(),
            tags: config.tags.clone(),
            source: config.source.clone(),
        },
    }
}

async fn find_mcp_config(state: &AppState, id: &str) -> Result<McpServerConfig> {
    let config = state.config.lock().await;
    config
        .mcp_servers
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .ok_or_else(|| AppError::NotFound(format!("MCP server '{}' not found", id)))
}

pub(crate) async fn is_server_trusted(state: &AppState, config: &McpServerConfig) -> bool {
    let hash = server_hash(config);
    let db = state.db.lock().await;
    matches!(db.get_mcp_trusted_server(&hash), Ok(Some(_)))
}

async fn ensure_trusted_and_touch(state: &AppState, config: &McpServerConfig) -> Result<()> {
    let hash = server_hash(config);
    let now = chrono::Utc::now().to_rfc3339();
    let db = state.db.lock().await;
    match db.get_mcp_trusted_server(&hash)? {
        Some(_) => {
            db.touch_mcp_trusted_server(&hash, &now)?;
            Ok(())
        }
        None => Err(AppError::InvalidInput(format!(
            "MCP server '{}' requires trust confirmation",
            config.name
        ))),
    }
}

async fn build_connection_views(state: &AppState) -> Vec<McpConnectionView> {
    let active: HashMap<String, ConnectionInfo> = state
        .mcp
        .list_connections()
        .await
        .into_iter()
        .map(|info| (info.id.clone(), info))
        .collect();
    let configs = state.config.lock().await.mcp_servers.clone();
    let trusted_hashes = {
        let db = state.db.lock().await;
        let mut trusted = std::collections::HashSet::new();
        for config in &configs {
            let hash = server_hash(config);
            if matches!(db.get_mcp_trusted_server(&hash), Ok(Some(_))) {
                trusted.insert(hash);
            }
        }
        trusted
    };
    configs
        .iter()
        .map(|config| {
            let hash = server_hash(config);
            let trusted = trusted_hashes.contains(&hash);
            build_view(config, active.get(&config.id), trusted)
        })
        .collect()
}

pub async fn list_mcp_connections(state: &AppState) -> Result<Vec<McpConnectionView>> {
    Ok(build_connection_views(state).await)
}

pub fn list_mcp_templates() -> Vec<McpTemplate> {
    builtin_templates()
}

pub fn parse_mcp_command(input: &str) -> Result<ParsedMcpCommand> {
    parse_command(input).map_err(AppError::InvalidInput)
}

fn normalize_env(env: Vec<EnvValue>) -> Option<Vec<EnvValue>> {
    let mut entries: Vec<EnvValue> = Vec::new();
    for incoming in env {
        let key = incoming.key.trim().to_string();
        if key.is_empty() {
            continue;
        }
        let value = incoming.value.filter(|text| !text.trim().is_empty());
        let sensitive = incoming.sensitive || is_sensitive_key(&key);
        match entries.iter_mut().find(|entry| entry.key == key) {
            Some(existing) => {
                if value.is_some() {
                    existing.value = value;
                }
                existing.sensitive = existing.sensitive || sensitive;
            }
            None => entries.push(EnvValue {
                key,
                value,
                sensitive,
            }),
        }
    }
    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

fn ensure_required_env(required: &[McpTemplateEnv], env: &[EnvValue]) -> Result<()> {
    for item in required.iter().filter(|item| item.required) {
        let provided = env
            .iter()
            .any(|entry| entry.key == item.key && entry.plaintext().is_some());
        if !provided {
            return Err(AppError::InvalidInput(format!(
                "missing required environment variable '{}'",
                item.key
            )));
        }
    }
    Ok(())
}

struct AddMcpServerConfig {
    name: String,
    command: String,
    args: Vec<String>,
    env: Vec<EnvValue>,
    transport: TransportType,
    url: Option<String>,
    headers: Vec<EnvValue>,
    description: Option<String>,
    tags: Vec<String>,
    source: Option<String>,
    tool_configs: HashMap<String, ToolConfig>,
    runtime: Option<String>,
    audit_detail: Option<serde_json::Value>,
}

impl AddMcpServerConfig {
    fn stdio(name: String, command: String, args: Vec<String>, env: Vec<EnvValue>) -> Self {
        Self {
            name,
            command,
            args,
            env,
            transport: TransportType::Stdio,
            url: None,
            headers: Vec::new(),
            description: None,
            tags: Vec::new(),
            source: None,
            tool_configs: HashMap::new(),
            runtime: None,
            audit_detail: None,
        }
    }
}

async fn add_mcp_server_config(
    state: &AppState,
    request: AddMcpServerConfig,
) -> Result<McpConnectionView> {
    let AddMcpServerConfig {
        name,
        command,
        args,
        env,
        transport,
        url,
        headers,
        description,
        tags,
        source,
        tool_configs,
        runtime,
        audit_detail,
    } = request;
    let url = url.map(|value| value.trim().to_string());
    let url = match url {
        Some(value) if value.is_empty() => None,
        other => other,
    };
    if transport.is_http() && url.is_none() {
        return Err(AppError::InvalidInput(
            "streamable_http MCP server requires a url".to_string(),
        ));
    }
    if !transport.is_http() {
        if let Some(ref rt_str) = runtime {
            if !rt_str.is_empty() && rt_str != "auto" {
                if let Ok(rt) = rt_str.parse::<agent_runtime::toolchain::RuntimeType>() {
                    if let Err(msg) = state.toolchain.manager.validate_runtime(&rt).await {
                        return Err(AppError::InvalidInput(msg));
                    }
                }
            }
        }
    }

    let id = uuid::Uuid::new_v4().to_string();
    let config = McpServerConfig {
        id: id.clone(),
        name: name.clone(),
        command,
        args,
        env: normalize_env(env),
        transport,
        url,
        headers: normalize_env(headers),
        description: description.filter(|value| !value.trim().is_empty()),
        tags,
        source,
        startup: StartupPolicy::default(),
        auto_connect: true,
        tool_configs,
        runtime: runtime.unwrap_or_default(),
    };
    let hash = server_hash(&config);

    {
        let mut app_config = state.config.lock().await;
        app_config.mcp_servers.push(config.clone());
        app_config.save()?;
    }
    let mut detail = serde_json::json!({
        "server_hash": hash,
        "command": config.command,
        "args": config.args
    });
    if let (Some(target), Some(extra)) = (detail.as_object_mut(), audit_detail) {
        if let Some(extra_map) = extra.as_object() {
            for (key, value) in extra_map {
                target.insert(key.clone(), value.clone());
            }
        }
    }
    record_config_audit(state, &id, &name, "config.add_server", Some(detail)).await;

    let trusted = {
        let now = chrono::Utc::now().to_rfc3339();
        let db = state.db.lock().await;
        match db.get_mcp_trusted_server(&hash)? {
            Some(_) => {
                db.touch_mcp_trusted_server(&hash, &now)?;
                true
            }
            None => false,
        }
    };

    if trusted {
        state.mcp.connect(&config).await?;
    }

    let views = build_connection_views(state).await;
    views
        .into_iter()
        .find(|view| view.id == id)
        .ok_or_else(|| AppError::NotFound(format!("MCP server '{}' not found after add", id)))
}

pub async fn add_mcp_server(
    state: &AppState,
    name: String,
    command: String,
    args: Vec<String>,
    runtime: Option<String>,
) -> Result<McpConnectionView> {
    add_mcp_server_config(
        state,
        AddMcpServerConfig {
            runtime,
            ..AddMcpServerConfig::stdio(name, command, args, Vec::new())
        },
    )
    .await
}

pub async fn install_mcp_template(
    state: &AppState,
    template_id: String,
    name: Option<String>,
    env: Vec<EnvValue>,
) -> Result<McpConnectionView> {
    let template = find_template(&template_id)
        .ok_or_else(|| AppError::NotFound(format!("MCP template '{}' not found", template_id)))?;
    ensure_required_env(&template.required_env, &env)?;
    let name = name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| template.name.clone());
    let tool_configs = template_tool_configs(&template);
    add_mcp_server_config(
        state,
        AddMcpServerConfig {
            tool_configs,
            audit_detail: Some(serde_json::json!({
                "template_id": template.id,
                "package": template.package
            })),
            ..AddMcpServerConfig::stdio(name, template.command.clone(), template.args.clone(), env)
        },
    )
    .await
}

pub async fn add_mcp_server_from_command(
    state: &AppState,
    input: String,
    name: Option<String>,
    env: Vec<EnvValue>,
) -> Result<McpConnectionView> {
    let parsed = parse_mcp_command(&input)?;
    ensure_required_env(&parsed.required_env, &env)?;
    let template = parsed.template_id.as_deref().and_then(find_template);
    let tool_configs = template
        .as_ref()
        .map(template_tool_configs)
        .unwrap_or_default();
    let name = name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| parsed.suggested_name.clone());
    add_mcp_server_config(
        state,
        AddMcpServerConfig {
            tool_configs,
            audit_detail: Some(serde_json::json!({
                "template_id": parsed.template_id,
                "raw_input": parsed.raw_input
            })),
            ..AddMcpServerConfig::stdio(name, parsed.command.clone(), parsed.args.clone(), env)
        },
    )
    .await
}

fn market_tool_configs(item: &McpMarketItem) -> HashMap<String, ToolConfig> {
    item.tools
        .iter()
        .map(|tool| {
            (
                tool.name.clone(),
                ToolConfig {
                    enabled: tool.risk != TOOL_RISK_HIGH,
                    confirmation: default_confirmation_for_risk(&tool.risk),
                },
            )
        })
        .collect()
}

pub async fn search_mcp_market(
    state: &AppState,
    query: String,
    source: Option<String>,
    page: u32,
    page_size: u32,
) -> Result<McpMarketSearchResult> {
    let source = MarketSource::parse(source.as_deref());
    let page = page.max(1);
    let page_size = page_size.clamp(1, 100);
    if source == MarketSource::Builtin {
        return Ok(search_builtin_market(&query, page, page_size));
    }
    let cache_key = format!(
        "{}|{}|{}",
        query.trim().to_ascii_lowercase(),
        page,
        page_size
    );
    let now = chrono::Utc::now();
    let cached = {
        let db = state.db.lock().await;
        db.get_mcp_market_cache(source.as_str(), &cache_key)?
    };
    if let Some((json, expires_at)) = cached {
        if expires_at.as_str() > now.to_rfc3339().as_str() {
            if let Ok(result) = serde_json::from_str::<McpMarketSearchResult>(&json) {
                return Ok(result);
            }
        }
    }
    let items = search_market_source(source, &query, page, page_size, None).await;
    let degraded = items.is_empty();
    let result = McpMarketSearchResult {
        total: items.len(),
        items,
        page,
        page_size,
        source: source.as_str().to_string(),
        degraded,
    };
    if !result.degraded {
        let expires_at = (now + chrono::Duration::hours(1)).to_rfc3339();
        let json = serde_json::to_string(&result)
            .map_err(|error| AppError::InvalidInput(error.to_string()))?;
        let db = state.db.lock().await;
        if let Err(error) = db.put_mcp_market_cache(source.as_str(), &cache_key, &json, &expires_at)
        {
            log::warn!("MCP market cache write failed: {error}");
        }
    }
    Ok(result)
}

pub async fn get_mcp_market_detail(
    _state: &AppState,
    source: String,
    server_id: String,
) -> Result<McpMarketItem> {
    let _ = source;
    find_builtin_market_item(&server_id)
        .ok_or_else(|| AppError::NotFound(format!("MCP market server '{}' not found", server_id)))
}

pub async fn install_mcp_from_market(
    state: &AppState,
    server_id: String,
    name: Option<String>,
    env: Vec<EnvValue>,
    headers: Vec<EnvValue>,
) -> Result<McpConnectionView> {
    let item = find_builtin_market_item(&server_id).ok_or_else(|| {
        AppError::NotFound(format!("MCP market server '{}' not found", server_id))
    })?;
    ensure_required_env(&item.required_env, &env)?;
    let name = name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| item.name.clone());
    let tool_configs = market_tool_configs(&item);
    add_mcp_server_config(
        state,
        AddMcpServerConfig {
            name,
            command: item.command.clone(),
            args: item.args.clone(),
            env,
            transport: item.transport,
            url: item.url.clone(),
            headers,
            description: Some(item.description.clone()),
            tags: item.tags.clone(),
            source: Some("market".to_string()),
            tool_configs,
            runtime: None,
            audit_detail: Some(serde_json::json!({
                "market_id": item.id,
                "market_source": item.source,
                "package": item.package
            })),
        },
    )
    .await
}

pub async fn update_mcp_server(
    state: &AppState,
    id: String,
    request: UpdateMcpServerRequest,
) -> Result<McpConnectionView> {
    let server_name;
    {
        let mut config = state.config.lock().await;
        let server = config
            .mcp_servers
            .iter_mut()
            .find(|server| server.id == id)
            .ok_or_else(|| AppError::NotFound(format!("MCP server '{}' not found", id)))?;
        if let Some(name) = request.name {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                server.name = trimmed.to_string();
            }
        }
        if let Some(description) = request.description {
            server.description = if description.trim().is_empty() {
                None
            } else {
                Some(description)
            };
        }
        if let Some(tags) = request.tags {
            server.tags = tags;
        }
        if let Some(transport) = request.transport {
            server.transport = transport;
        }
        if let Some(url) = request.url {
            let trimmed = url.trim().to_string();
            if trimmed.is_empty() {
                if server.is_http() {
                    return Err(AppError::InvalidInput(
                        "streamable_http MCP server requires a url".to_string(),
                    ));
                }
                server.url = None;
            } else {
                server.url = Some(trimmed);
            }
        }
        if let Some(headers) = request.headers {
            server.headers = normalize_env(headers);
        }
        if let Some(command) = request.command {
            server.command = command;
        }
        if let Some(args) = request.args {
            server.args = args;
        }
        if let Some(env) = request.env {
            server.env = normalize_env(env);
        }
        if server.is_http() && server.url.as_deref().unwrap_or_default().trim().is_empty() {
            return Err(AppError::InvalidInput(
                "streamable_http MCP server requires a url".to_string(),
            ));
        }
        server_name = server.name.clone();
        config.save()?;
    }
    record_config_audit(state, &id, &server_name, "config.update_server", None).await;
    let views = build_connection_views(state).await;
    views
        .into_iter()
        .find(|view| view.id == id)
        .ok_or_else(|| AppError::NotFound(format!("MCP server '{}' not found after update", id)))
}

pub async fn test_mcp_connection(state: &AppState, id: String) -> Result<McpTestResult> {
    let config = find_mcp_config(state, &id).await?;
    let transport = config.transport.as_str().to_string();
    if config.is_http() {
        let url = config.url.as_deref().map(str::trim).unwrap_or_default();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Ok(McpTestResult {
                ok: false,
                transport,
                message: Some("invalid or missing HTTP url".to_string()),
            });
        }
        return Ok(McpTestResult {
            ok: true,
            transport,
            message: None,
        });
    }
    if config.command.trim().is_empty() {
        return Ok(McpTestResult {
            ok: false,
            transport,
            message: Some("missing server command".to_string()),
        });
    }
    if let Some(rt) = config.effective_runtime() {
        if let Err(msg) = state.toolchain.manager.validate_runtime(&rt).await {
            return Ok(McpTestResult {
                ok: false,
                transport,
                message: Some(msg),
            });
        }
    }
    Ok(McpTestResult {
        ok: true,
        transport,
        message: None,
    })
}

pub async fn update_conversation_mcp(
    state: &AppState,
    session_id: String,
    linked_mcp_servers: Vec<String>,
) -> Result<Vec<String>> {
    let servers = state.config.lock().await.mcp_servers.clone();
    let mut normalized: Vec<String> = Vec::new();
    for requested in linked_mcp_servers {
        let target = requested.trim();
        if target.is_empty() {
            continue;
        }
        let matched = servers
            .iter()
            .find(|server| {
                server.id.eq_ignore_ascii_case(target) || server.name.eq_ignore_ascii_case(target)
            })
            .ok_or_else(|| AppError::InvalidInput(format!("unknown MCP server '{target}'")))?;
        if !normalized.iter().any(|name| name == &matched.name) {
            normalized.push(matched.name.clone());
        }
    }
    let db = state.db.lock().await;
    let session = db
        .get_session(&session_id)?
        .ok_or_else(|| AppError::NotFound(format!("session '{}' not found", session_id)))?;
    let _ = session;
    db.update_session_linked_mcp_servers(&session_id, &normalized)?;
    Ok(normalized)
}

pub async fn remove_mcp_server(state: &AppState, id: String) -> Result<()> {
    state.mcp.disconnect(&id).await?;

    let server_name = {
        let mut app_config = state.config.lock().await;
        let name = app_config
            .mcp_servers
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| id.clone());
        app_config.mcp_servers.retain(|s| s.id != id);
        app_config.save()?;
        name
    };
    record_config_audit(state, &id, &server_name, "config.remove_server", None).await;

    Ok(())
}

pub async fn connect_mcp_server(state: &AppState, id: String) -> Result<()> {
    let config = find_mcp_config(state, &id).await?;
    ensure_trusted_and_touch(state, &config).await?;
    state.mcp.connect(&config).await
}

pub async fn disconnect_mcp_server(state: &AppState, id: String) -> Result<()> {
    state.mcp.disconnect(&id).await
}

pub async fn restart_mcp_server(state: &AppState, id: String) -> Result<()> {
    let config = find_mcp_config(state, &id).await?;
    ensure_trusted_and_touch(state, &config).await?;
    state.mcp.disconnect(&id).await?;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    state.mcp.connect(&config).await
}

pub async fn get_mcp_server_logs(state: &AppState, id: String) -> Result<Vec<String>> {
    Ok(state.mcp.get_connection_logs(&id).await)
}

pub async fn update_mcp_tool_config(
    state: &AppState,
    connection_id: String,
    tool_name: String,
    enabled: bool,
    confirmation: String,
) -> Result<()> {
    let mode = ConfirmationMode::parse(&confirmation);

    let (needs_reconnect, server_name) = {
        let mut config = state.config.lock().await;
        if let Some(server) = config
            .mcp_servers
            .iter_mut()
            .find(|s| s.id == connection_id)
        {
            let name = server.name.clone();
            let changed = server
                .tool_configs
                .get(&tool_name)
                .map(|c| c.enabled != enabled || c.confirmation != mode)
                .unwrap_or(true);
            server.tool_configs.insert(
                tool_name.clone(),
                ToolConfig {
                    enabled,
                    confirmation: mode,
                },
            );
            config.save()?;
            (changed, Some(name))
        } else {
            (false, None)
        }
    };

    if let Some(name) = &server_name {
        record_config_audit(
            state,
            &connection_id,
            name,
            "config.update_tool_config",
            Some(serde_json::json!({
                "tool_name": tool_name,
                "enabled": enabled,
                "confirmation": confirmation
            })),
        )
        .await;
    }

    if needs_reconnect {
        if let Some((is_active, _)) = state.mcp.get_connection_status(&connection_id).await {
            if is_active == "ready" || is_active == "degraded" {
                log::info!(
                    "Tool config changed for '{}', hot-reloading MCP server",
                    connection_id
                );
                let config = {
                    let app_config = state.config.lock().await;
                    app_config
                        .mcp_servers
                        .iter()
                        .find(|s| s.id == connection_id)
                        .cloned()
                };
                if let Some(cfg) = config {
                    if is_server_trusted(state, &cfg).await {
                        state.mcp.disconnect(&connection_id).await?;
                        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                        state.mcp.connect(&cfg).await?;
                    }
                }
            }
        }
    }

    Ok(())
}

pub async fn update_mcp_startup_policy(
    state: &AppState,
    id: String,
    launch_on_startup: Option<bool>,
    launch_on_demand: Option<bool>,
    priority: Option<i32>,
    max_retries: Option<u32>,
    health_check_interval_ms: Option<u64>,
) -> Result<()> {
    let mut config = state.config.lock().await;
    let mut changed_name = None;
    if let Some(server) = config.mcp_servers.iter_mut().find(|s| s.id == id) {
        changed_name = Some(server.name.clone());
        if let Some(v) = launch_on_startup {
            server.startup.launch_on_startup = v;
        }
        if let Some(v) = launch_on_demand {
            server.startup.launch_on_demand = v;
        }
        if let Some(v) = priority {
            server.startup.priority = if v < 0 { None } else { Some(v as u32) };
        }
        if let Some(v) = max_retries {
            server.startup.max_retries = v;
        }
        if let Some(v) = health_check_interval_ms {
            server.startup.health_check_interval_ms = v;
        }
        config.save()?;
    }
    drop(config);
    if let Some(name) = changed_name {
        record_config_audit(state, &id, &name, "config.update_startup_policy", None).await;
    }
    Ok(())
}

pub async fn get_mcp_connection_stats(state: &AppState, id: String) -> Result<ConnectionStats> {
    state
        .mcp
        .get_connection_stats(&id)
        .await
        .ok_or_else(|| AppError::NotFound(format!("MCP connection '{}' not found", id)))
}

pub async fn get_mcp_audit_logs(
    state: &AppState,
    filter: McpAuditLogFilter,
) -> Result<Vec<McpAuditLogRecord>> {
    let db = state.db.lock().await;
    db.list_mcp_audit_logs(&filter)
}

pub async fn clear_mcp_audit_logs(state: &AppState, older_than_days: Option<u32>) -> Result<usize> {
    let db = state.db.lock().await;
    db.clear_mcp_audit_logs(older_than_days)
}

pub async fn purge_expired_mcp_audit_logs(state: &AppState) -> Result<usize> {
    let retention_days = state.config.lock().await.mcp_audit_retention_days;
    if retention_days == 0 {
        return Ok(0);
    }
    clear_mcp_audit_logs(state, Some(retention_days)).await
}

fn csv_escape(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn audit_logs_to_csv(records: &[McpAuditLogRecord]) -> String {
    const HEADER: &str = "id,server_id,server_name,tool_name,arguments_snapshot,result_summary,duration_ms,success,error_message,confirmation_mode,user_confirmed,conversation_id,agent_iteration,created_at";
    let mut lines = vec![HEADER.to_string()];
    for record in records {
        let fields = [
            record.id.clone(),
            record.server_id.clone(),
            record.server_name.clone(),
            record.tool_name.clone(),
            record.arguments_snapshot.clone().unwrap_or_default(),
            record.result_summary.clone().unwrap_or_default(),
            record.duration_ms.to_string(),
            record.success.to_string(),
            record.error_message.clone().unwrap_or_default(),
            record.confirmation_mode.clone().unwrap_or_default(),
            record.user_confirmed.to_string(),
            record.conversation_id.clone().unwrap_or_default(),
            record
                .agent_iteration
                .map(|value| value.to_string())
                .unwrap_or_default(),
            record.created_at.clone(),
        ];
        let escaped: Vec<String> = fields.iter().map(|field| csv_escape(field)).collect();
        lines.push(escaped.join(","));
    }
    lines.join("\n")
}

pub async fn export_mcp_audit_logs(
    state: &AppState,
    filter: McpAuditLogFilter,
    format: &str,
) -> Result<String> {
    let records = get_mcp_audit_logs(state, filter).await?;
    match format.to_ascii_lowercase().as_str() {
        "csv" => Ok(audit_logs_to_csv(&records)),
        "json" => serde_json::to_string_pretty(&records)
            .map_err(|error| AppError::InvalidInput(error.to_string())),
        other => Err(AppError::InvalidInput(format!(
            "unsupported MCP audit export format '{other}'"
        ))),
    }
}

pub async fn update_mcp_env(
    state: &AppState,
    id: String,
    env: Vec<EnvValue>,
    remove: Vec<String>,
) -> Result<Vec<EnvValue>> {
    let (masked, keys, server_name) = {
        let mut config = state.config.lock().await;
        let server = config
            .mcp_servers
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| AppError::NotFound(format!("MCP server '{}' not found", id)))?;
        let server_name = server.name.clone();
        let mut entries = server.env.clone().unwrap_or_default();
        entries.retain(|entry| !remove.iter().any(|key| key == &entry.key));
        for incoming in env {
            let key = incoming.key.trim().to_string();
            if key.is_empty() {
                continue;
            }
            let sensitive = incoming.sensitive || is_sensitive_key(&key);
            let existing_index = entries.iter().position(|entry| entry.key == key);
            let provided = incoming
                .value
                .as_deref()
                .filter(|value| !value.is_empty() && !value.starts_with("***"));
            let value = match provided {
                Some(value) => Some(value.to_string()),
                None => existing_index.and_then(|idx| entries[idx].value.clone()),
            };
            let entry = EnvValue {
                key,
                value,
                sensitive,
            };
            match existing_index {
                Some(idx) => entries[idx] = entry,
                None => entries.push(entry),
            }
        }
        server.env = if entries.is_empty() {
            None
        } else {
            Some(entries)
        };
        let masked = server.masked_env();
        let keys: Vec<String> = masked.iter().map(|entry| entry.key.clone()).collect();
        let save_result = config.save();
        drop(config);
        save_result?;
        (masked, keys, server_name)
    };
    record_config_audit(
        state,
        &id,
        &server_name,
        "config.update_mcp_env",
        Some(serde_json::json!({ "keys": keys })),
    )
    .await;
    Ok(masked)
}

pub async fn get_mcp_trust_info(state: &AppState, id: String) -> Result<McpTrustInfo> {
    let config = find_mcp_config(state, &id).await?;
    let hash = server_hash(&config);
    let trusted_row = {
        let db = state.db.lock().await;
        db.get_mcp_trusted_server(&hash)?
    };
    let tools = state.mcp.get_connection_tools(&id).await;
    Ok(McpTrustInfo {
        server_hash: hash,
        server_name: config.name.clone(),
        command: config.command.clone(),
        args: config.args.clone(),
        env: config.masked_env(),
        tools,
        trusted: trusted_row.is_some(),
        trust_level: trusted_row.as_ref().map(|row| row.trust_level),
        first_trusted_at: trusted_row.as_ref().map(|row| row.first_trusted_at.clone()),
        last_connected_at: trusted_row
            .as_ref()
            .map(|row| row.last_connected_at.clone()),
    })
}

pub async fn trust_mcp_server(
    state: &AppState,
    id: String,
    trust_level: Option<i64>,
) -> Result<McpConnectionView> {
    let level = trust_level.unwrap_or(1);
    if level != 1 && level != 2 {
        return Err(AppError::InvalidInput(format!(
            "invalid MCP trust level '{level}'"
        )));
    }
    let config = find_mcp_config(state, &id).await?;
    let hash = server_hash(&config);
    let now = chrono::Utc::now().to_rfc3339();
    {
        let db = state.db.lock().await;
        db.upsert_mcp_trusted_server(&hash, &now, level)?;
    }
    record_config_audit(
        state,
        &id,
        &config.name,
        "config.trust_server",
        Some(serde_json::json!({ "server_hash": hash, "trust_level": level })),
    )
    .await;
    state.mcp.connect(&config).await?;
    let views = build_connection_views(state).await;
    views
        .into_iter()
        .find(|view| view.id == id)
        .ok_or_else(|| AppError::NotFound(format!("MCP server '{}' not found after trust", id)))
}

pub async fn revoke_mcp_trust(state: &AppState, server_hash: String) -> Result<()> {
    let affected = {
        let db = state.db.lock().await;
        db.delete_mcp_trusted_server(&server_hash)?
    };
    let matching: Vec<McpServerConfig> = {
        let config = state.config.lock().await;
        config
            .mcp_servers
            .iter()
            .filter(|server| self::server_hash(server) == server_hash)
            .cloned()
            .collect()
    };
    for config in &matching {
        if let Err(error) = state.mcp.disconnect(&config.id).await {
            log::warn!(
                "MCP disconnect after trust revoke failed for '{}': {error}",
                config.name
            );
        }
    }
    if affected > 0 {
        let name = matching
            .first()
            .map(|config| config.name.clone())
            .unwrap_or_else(|| "trust".to_string());
        record_config_audit(
            state,
            &server_hash,
            &name,
            "config.revoke_trust",
            Some(serde_json::json!({ "server_hash": server_hash })),
        )
        .await;
    }
    Ok(())
}

pub async fn list_mcp_trusted_servers(state: &AppState) -> Result<Vec<McpTrustedServer>> {
    let db = state.db.lock().await;
    db.list_mcp_trusted_servers()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::db::models::McpAuditLogFilter;
    use agent_core::events::RecordingSink;
    use agent_features::mcp::audit::McpAuditEntry;
    use agent_features::mcp::config::EnvValue;
    use agent_features::mcp::trust::server_hash_for;
    use std::sync::Arc;

    fn test_state(dir: &std::path::Path) -> AppState {
        let paths = crate::state::Paths {
            data_dir: dir.join("data"),
            config_dir: dir.join("config"),
            resource_dir: dir.join("resource"),
        };
        AppState::new(Arc::new(RecordingSink::default()), paths).expect("AppState should build")
    }

    fn server_config(id: &str, name: &str, command: &str, args: &[&str]) -> McpServerConfig {
        McpServerConfig {
            id: id.to_string(),
            name: name.to_string(),
            command: command.to_string(),
            args: args.iter().map(|arg| (*arg).to_string()).collect(),
            env: None,
            transport: TransportType::Stdio,
            url: None,
            headers: None,
            description: None,
            tags: Vec::new(),
            source: None,
            startup: StartupPolicy::default(),
            auto_connect: true,
            tool_configs: HashMap::new(),
            runtime: String::new(),
        }
    }

    fn seed_record(id: &str, tool: &str, created_at: &str) -> McpAuditLogRecord {
        McpAuditLogRecord {
            id: id.to_string(),
            server_id: "s1".to_string(),
            server_name: "github".to_string(),
            tool_name: tool.to_string(),
            arguments_snapshot: Some("{\"repo\":\"acme/app\",\"token\":\"***bcde\"}".to_string()),
            result_summary: Some("ok".to_string()),
            duration_ms: 8,
            success: true,
            error_message: None,
            confirmation_mode: Some("auto_allow".to_string()),
            user_confirmed: false,
            conversation_id: Some("conv-1".to_string()),
            agent_iteration: Some(1),
            created_at: created_at.to_string(),
        }
    }

    #[test]
    fn audit_entry_to_record_maps_fields() {
        let entry = McpAuditEntry {
            server_id: "s1".to_string(),
            server_name: "github".to_string(),
            tool_name: "create_issue".to_string(),
            arguments_snapshot: Some("{\"repo\":\"acme/app\"}".to_string()),
            result_summary: Some("created".to_string()),
            duration_ms: 33,
            success: false,
            error_message: Some("denied".to_string()),
            confirmation_mode: Some("confirm_once".to_string()),
            user_confirmed: true,
            conversation_id: Some("conv-9".to_string()),
            agent_iteration: Some(2),
        };
        let record = audit_entry_to_record(entry);
        assert!(!record.id.is_empty());
        assert_eq!(record.server_id, "s1");
        assert_eq!(record.server_name, "github");
        assert_eq!(record.tool_name, "create_issue");
        assert_eq!(
            record.arguments_snapshot.as_deref(),
            Some("{\"repo\":\"acme/app\"}")
        );
        assert_eq!(record.duration_ms, 33);
        assert!(!record.success);
        assert_eq!(record.error_message.as_deref(), Some("denied"));
        assert_eq!(record.confirmation_mode.as_deref(), Some("confirm_once"));
        assert!(record.user_confirmed);
        assert_eq!(record.conversation_id.as_deref(), Some("conv-9"));
        assert_eq!(record.agent_iteration, Some(2));
        assert!(!record.created_at.is_empty());
    }

    #[tokio::test]
    async fn audit_queries_clear_and_export() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = test_state(dir.path());
        {
            let db = state.db.lock().await;
            db.insert_mcp_audit_log(&seed_record("a1", "search", "2026-12-03T00:00:00Z"))
                .expect("insert a1");
            let mut failed = seed_record("a2", "create_issue, \"urgent\"", "2026-12-02T00:00:00Z");
            failed.success = false;
            failed.error_message = Some("line1\nline2".to_string());
            db.insert_mcp_audit_log(&failed).expect("insert a2");
            let old = seed_record("a0", "search", "2026-01-01T00:00:00Z");
            db.insert_mcp_audit_log(&old).expect("insert old");
        }

        let logs = get_mcp_audit_logs(
            &state,
            McpAuditLogFilter {
                tool_name: Some("issue".to_string()),
                ..McpAuditLogFilter::default()
            },
        )
        .await
        .expect("filtered logs");
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].id, "a2");

        let csv = export_mcp_audit_logs(&state, McpAuditLogFilter::default(), "csv")
            .await
            .expect("csv export");
        assert!(csv.starts_with("id,server_id,server_name,tool_name,"));
        assert!(csv.contains("\"create_issue, \"\"urgent\"\"\""));
        assert!(csv.contains("\"line1\nline2\""));

        let json = export_mcp_audit_logs(&state, McpAuditLogFilter::default(), "json")
            .await
            .expect("json export");
        let parsed: Vec<McpAuditLogRecord> = serde_json::from_str(&json).expect("json records");
        assert_eq!(parsed.len(), 3);

        assert!(
            export_mcp_audit_logs(&state, McpAuditLogFilter::default(), "xml")
                .await
                .is_err()
        );

        let cleared = clear_mcp_audit_logs(&state, Some(90))
            .await
            .expect("clear old");
        assert_eq!(cleared, 1);
        let remaining = get_mcp_audit_logs(&state, McpAuditLogFilter::default())
            .await
            .expect("remaining");
        assert_eq!(remaining.len(), 2);
        let cleared_all = clear_mcp_audit_logs(&state, None).await.expect("clear all");
        assert_eq!(cleared_all, 2);
    }

    #[tokio::test]
    async fn purge_expired_mcp_audit_logs_uses_configured_retention() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = test_state(dir.path());
        state.config.lock().await.mcp_audit_retention_days = 30;
        let now = chrono::Utc::now();
        let old_ts = (now - chrono::Duration::days(60)).to_rfc3339();
        let recent_ts = (now - chrono::Duration::days(5)).to_rfc3339();
        {
            let db = state.db.lock().await;
            db.insert_mcp_audit_log(&seed_record("old", "search", &old_ts))
                .expect("insert old");
            db.insert_mcp_audit_log(&seed_record("recent", "search", &recent_ts))
                .expect("insert recent");
        }

        let purged = purge_expired_mcp_audit_logs(&state)
            .await
            .expect("purge expired");
        assert_eq!(purged, 1);
        let remaining = get_mcp_audit_logs(&state, McpAuditLogFilter::default())
            .await
            .expect("remaining");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "recent");

        state.config.lock().await.mcp_audit_retention_days = 0;
        {
            let db = state.db.lock().await;
            db.insert_mcp_audit_log(&seed_record("old-2", "search", &old_ts))
                .expect("insert old again");
        }
        assert_eq!(
            purge_expired_mcp_audit_logs(&state)
                .await
                .expect("disabled purge"),
            0
        );
    }

    #[tokio::test]
    async fn update_mcp_env_masks_preserves_removes_and_encrypts() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = test_state(dir.path());
        let mut server = server_config("s1", "github", "npx", &["-y", "pkg"]);
        server.env = Some(vec![
            EnvValue::new("GITHUB_TOKEN", "ghp-123456"),
            EnvValue::new("LOG_LEVEL", "info").with_sensitive(false),
        ]);
        state.config.lock().await.mcp_servers.push(server);

        let masked = update_mcp_env(
            &state,
            "s1".to_string(),
            vec![
                EnvValue::new("GITHUB_TOKEN", "***3456"),
                EnvValue::new("NEW_TOKEN", "sk-new-9876"),
                EnvValue::new("LOG_LEVEL", "debug").with_sensitive(false),
            ],
            Vec::new(),
        )
        .await
        .expect("update env");
        let by_key = |key: &str| {
            masked
                .iter()
                .find(|entry| entry.key == key)
                .cloned()
                .expect("entry present")
        };
        assert_eq!(by_key("GITHUB_TOKEN").value.as_deref(), Some("***3456"));
        assert_eq!(by_key("NEW_TOKEN").value.as_deref(), Some("***9876"));
        assert_eq!(by_key("LOG_LEVEL").value.as_deref(), Some("debug"));

        {
            let config = state.config.lock().await;
            let server = config
                .mcp_servers
                .iter()
                .find(|s| s.id == "s1")
                .expect("server");
            assert_eq!(
                server
                    .env_value("GITHUB_TOKEN")
                    .and_then(EnvValue::plaintext),
                Some("ghp-123456")
            );
            assert_eq!(
                server.env_value("NEW_TOKEN").and_then(EnvValue::plaintext),
                Some("sk-new-9876")
            );
        }
        let disk = std::fs::read_to_string(dir.path().join("config").join("config.json"))
            .expect("config on disk");
        assert!(!disk.contains("ghp-123456"));
        assert!(!disk.contains("sk-new-9876"));
        assert!(disk.contains("enc:v1:"));

        let masked = update_mcp_env(
            &state,
            "s1".to_string(),
            vec![EnvValue::new("NEW_TOKEN", "***9876")],
            vec!["LOG_LEVEL".to_string()],
        )
        .await
        .expect("remove env");
        assert!(masked.iter().all(|entry| entry.key != "LOG_LEVEL"));
        assert_eq!(
            masked
                .iter()
                .find(|entry| entry.key == "NEW_TOKEN")
                .and_then(|entry| entry.value.as_deref()),
            Some("***9876")
        );

        let missing = update_mcp_env(&state, "missing".to_string(), Vec::new(), Vec::new()).await;
        assert!(missing.is_err());
    }

    #[tokio::test]
    async fn add_server_awaits_trust_then_records_and_revokes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = test_state(dir.path());
        let args = vec!["-y".to_string(), "@scope/fake-mcp".to_string()];
        let expected_hash = server_hash_for("definitely-not-real-mcp", &args);
        let probe = server_config(
            "x",
            "fake",
            "definitely-not-real-mcp",
            &["-y", "@scope/fake-mcp"],
        );

        let added = add_mcp_server(
            &state,
            "fake".to_string(),
            "definitely-not-real-mcp".to_string(),
            args.clone(),
            None,
        )
        .await
        .expect("add server");
        assert_eq!(added.server_hash, expected_hash);
        assert!(!added.trusted);
        assert_eq!(added.status, "untrusted");
        assert_eq!(added.name, "fake");
        assert!(!is_server_trusted(&state, &probe).await);

        let listed = list_mcp_connections(&state).await.expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, added.id);
        assert!(!listed[0].trusted);

        let connect_err = connect_mcp_server(&state, added.id.clone()).await;
        assert!(connect_err.is_err());

        let trust_connect_err = trust_mcp_server(&state, added.id.clone(), None).await;
        let trust_connect_message = trust_connect_err
            .as_ref()
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(!trust_connect_message.contains("requires trust confirmation"));
        assert!(trust_connect_err.is_err());

        let info = get_mcp_trust_info(&state, added.id.clone())
            .await
            .expect("trust info");
        assert!(info.trusted);
        assert_eq!(info.trust_level, Some(1));
        assert_eq!(info.server_hash, expected_hash);
        assert_eq!(info.command, "definitely-not-real-mcp");
        assert_eq!(info.args, args);
        assert!(is_server_trusted(&state, &probe).await);

        let second_connect_err = add_mcp_server(
            &state,
            "fake-2".to_string(),
            "definitely-not-real-mcp".to_string(),
            args.clone(),
            None,
        )
        .await;
        let second_message = second_connect_err
            .as_ref()
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(!second_message.contains("requires trust confirmation"));
        assert!(second_connect_err.is_err());
        let listed = list_mcp_connections(&state).await.expect("list two");
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|entry| entry.trusted));

        let trusted = list_mcp_trusted_servers(&state)
            .await
            .expect("trusted list");
        assert_eq!(trusted.len(), 1);
        assert_eq!(trusted[0].server_hash, expected_hash);

        revoke_mcp_trust(&state, expected_hash.clone())
            .await
            .expect("revoke");
        assert!(!is_server_trusted(&state, &probe).await);

        let logs = get_mcp_audit_logs(
            &state,
            McpAuditLogFilter {
                server_id: Some(added.id.clone()),
                ..McpAuditLogFilter::default()
            },
        )
        .await
        .expect("config audit logs");
        assert!(logs.iter().any(|log| log.tool_name == "config.add_server"));
        assert!(logs
            .iter()
            .any(|log| log.tool_name == "config.trust_server"));
        let revoke_logs = get_mcp_audit_logs(
            &state,
            McpAuditLogFilter {
                tool_name: Some("revoke_trust".to_string()),
                ..McpAuditLogFilter::default()
            },
        )
        .await
        .expect("revoke logs");
        assert_eq!(revoke_logs.len(), 1);
    }

    #[tokio::test]
    async fn market_search_detail_and_install_http_entry() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = test_state(dir.path());

        let searched = search_mcp_market(
            &state,
            "linear".to_string(),
            Some("builtin".to_string()),
            1,
            20,
        )
        .await
        .expect("market search");
        assert!(searched.items.iter().any(|item| item.id == "linear-http"));
        assert!(searched.total >= 1);

        let detail =
            get_mcp_market_detail(&state, "builtin".to_string(), "linear-http".to_string())
                .await
                .expect("market detail");
        assert_eq!(detail.id, "linear-http");
        assert!(!detail.tools.is_empty());

        let installed = install_mcp_from_market(
            &state,
            "linear-http".to_string(),
            Some("linear".to_string()),
            vec![EnvValue::new("LINEAR_API_KEY", "lin_api_1234")],
            Vec::new(),
        )
        .await
        .expect("install from market");
        assert_eq!(installed.name, "linear");
        assert_eq!(installed.transport, "streamable_http");
        assert_eq!(installed.url.as_deref(), Some("https://mcp.linear.app/mcp"));
        let stored = state
            .config
            .lock()
            .await
            .mcp_servers
            .iter()
            .find(|server| server.id == installed.id)
            .cloned()
            .expect("stored server");
        assert_eq!(stored.source.as_deref(), Some("market"));
        assert_eq!(stored.url.as_deref(), Some("https://mcp.linear.app/mcp"));
        assert!(stored
            .env_value("LINEAR_API_KEY")
            .and_then(EnvValue::plaintext)
            .is_some());

        let missing = install_mcp_from_market(
            &state,
            "does-not-exist".to_string(),
            None,
            Vec::new(),
            Vec::new(),
        )
        .await;
        assert!(matches!(missing, Err(AppError::NotFound(_))));
    }

    #[tokio::test]
    async fn update_mcp_server_and_test_connection() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = test_state(dir.path());
        let mut server = server_config("h1", "remote", "", &[]);
        server.transport = agent_features::mcp::config::TransportType::StreamableHttp;
        server.url = Some("https://example.com/mcp".to_string());
        state.config.lock().await.mcp_servers.push(server);

        let updated = update_mcp_server(
            &state,
            "h1".to_string(),
            UpdateMcpServerRequest {
                name: Some("renamed".to_string()),
                description: Some("new description".to_string()),
                tags: Some(vec!["remote".to_string()]),
                url: Some("https://example.com/v2".to_string()),
                headers: Some(vec![EnvValue::new("Authorization", "Bearer abc1234")]),
                ..UpdateMcpServerRequest::default()
            },
        )
        .await
        .expect("update server");
        assert_eq!(updated.name, "renamed");
        assert_eq!(updated.url.as_deref(), Some("https://example.com/v2"));
        assert!(
            updated
                .headers
                .iter()
                .any(|entry| entry.key == "Authorization"
                    && entry.value.as_deref() == Some("***1234"))
        );

        let checked = test_mcp_connection(&state, "h1".to_string())
            .await
            .expect("test connection");
        assert!(checked.ok);
        assert!(checked.transport == "streamable_http");

        let invalid = update_mcp_server(
            &state,
            "h1".to_string(),
            UpdateMcpServerRequest {
                url: Some(String::new()),
                ..UpdateMcpServerRequest::default()
            },
        )
        .await;
        assert!(invalid.is_err());
    }

    #[tokio::test]
    async fn update_conversation_mcp_validates_and_persists_bindings() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = test_state(dir.path());
        state.config.lock().await.mcp_servers.push(server_config(
            "s1",
            "github",
            "npx",
            &["-y", "pkg"],
        ));
        let session: agent_core::db::models::Session = serde_json::from_value(serde_json::json!({
            "id": "sess-bind",
            "title": "bind",
            "model_id": "m1",
            "provider": "openai",
            "system_prompt": null,
            "persona_id": null,
            "config": null,
            "title_source": "manual",
            "archived": false,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z",
            "mode": "chat",
            "kind": "chat",
            "task_mode": "auto"
        }))
        .expect("session fixture");
        state
            .db
            .lock()
            .await
            .create_session(&session)
            .expect("create session");

        let saved =
            update_conversation_mcp(&state, "sess-bind".to_string(), vec!["github".to_string()])
                .await
                .expect("bind server");
        assert_eq!(saved, vec!["github".to_string()]);
        let loaded = state
            .db
            .lock()
            .await
            .get_session("sess-bind")
            .expect("get session")
            .expect("session present");
        assert_eq!(loaded.linked_mcp_servers, vec!["github".to_string()]);

        let unknown =
            update_conversation_mcp(&state, "sess-bind".to_string(), vec!["missing".to_string()])
                .await;
        assert!(unknown.is_err());
    }
}
