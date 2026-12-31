use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::models::{normalize_mcp_servers, SessionConfig};
use crate::error::{AppError, Result};

pub const SCHEMA_VERSION: i32 = 2;

const BASE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS system_prompts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    content TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_runs (
    id TEXT PRIMARY KEY,
    workflow_name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'running',
    step_results TEXT,
    step_progress TEXT,
    error TEXT,
    trigger_type TEXT NOT NULL DEFAULT 'manual',
    started_at TEXT NOT NULL,
    finished_at TEXT
);

CREATE TABLE IF NOT EXISTS runtime_version_cache (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    runtime_type TEXT NOT NULL,
    version TEXT NOT NULL,
    display_name TEXT NOT NULL,
    url TEXT NOT NULL,
    lts TEXT,
    is_stable INTEGER NOT NULL DEFAULT 1,
    release_date TEXT,
    file_size INTEGER,
    fetched_at TEXT NOT NULL,
    UNIQUE(runtime_type, version)
);

CREATE TABLE IF NOT EXISTS bound_projects (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    auto_sync INTEGER NOT NULL DEFAULT 1,
    last_scan TEXT,
    requirements TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS personas (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL DEFAULT '',
    emoji TEXT NOT NULL DEFAULT '🧑‍💻',
    description TEXT NOT NULL DEFAULT '',
    system_prompt TEXT NOT NULL,
    temperature REAL NOT NULL DEFAULT 0.3,
    response_style TEXT NOT NULL DEFAULT 'concise',
    model_provider TEXT NOT NULL DEFAULT '',
    model_name TEXT NOT NULL DEFAULT '',
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS persona_projects (
    persona_id TEXT NOT NULL REFERENCES personas(id) ON DELETE CASCADE,
    project_path TEXT NOT NULL,
    auto_select INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (persona_id, project_path)
);

CREATE TABLE IF NOT EXISTS mcp_audit_log (
    id TEXT PRIMARY KEY,
    server_id TEXT NOT NULL,
    server_name TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    arguments_snapshot TEXT,
    result_summary TEXT,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    success INTEGER NOT NULL,
    error_message TEXT,
    confirmation_mode TEXT,
    user_confirmed INTEGER NOT NULL DEFAULT 0,
    conversation_id TEXT,
    agent_iteration INTEGER,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_server ON mcp_audit_log(server_id, created_at);
CREATE INDEX IF NOT EXISTS idx_audit_tool ON mcp_audit_log(tool_name, created_at);
CREATE INDEX IF NOT EXISTS idx_audit_conv ON mcp_audit_log(conversation_id);

CREATE TABLE IF NOT EXISTS mcp_trusted_servers (
    server_hash TEXT PRIMARY KEY,
    first_trusted_at TEXT NOT NULL,
    last_connected_at TEXT NOT NULL,
    trust_level INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS mcp_market_cache (
    source TEXT NOT NULL,
    server_id TEXT NOT NULL,
    cache_json TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    PRIMARY KEY (source, server_id)
);
";

const SESSION_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    title_source TEXT NOT NULL DEFAULT 'manual',
    model_id TEXT NOT NULL,
    provider TEXT NOT NULL DEFAULT '',
    system_prompt TEXT,
    persona_id TEXT REFERENCES personas(id) ON DELETE SET NULL,
    project_id TEXT REFERENCES projects(id) ON DELETE RESTRICT,
    parent_session_id TEXT REFERENCES sessions(id) ON DELETE CASCADE,
    agent_id TEXT,
    kind TEXT NOT NULL DEFAULT 'primary' CHECK(kind IN ('primary', 'subagent')),
    task_mode TEXT NOT NULL DEFAULT 'auto' CHECK(task_mode IN ('auto', 'todo', 'dag')),
    subagent_brief TEXT,
    config TEXT NOT NULL DEFAULT '{}',
    archived INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessions_project ON sessions(project_id);
CREATE INDEX IF NOT EXISTS idx_sessions_updated ON sessions(updated_at);
CREATE INDEX IF NOT EXISTS idx_sessions_parent ON sessions(parent_session_id);

CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    tool_calls TEXT,
    tool_call_id TEXT,
    tool_name TEXT,
    tokens INTEGER,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);

CREATE TABLE IF NOT EXISTS session_summaries (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    message_start_id TEXT NOT NULL,
    message_end_id TEXT NOT NULL,
    summary TEXT NOT NULL,
    key_points TEXT,
    original_token_count INTEGER NOT NULL DEFAULT 0,
    summary_token_count INTEGER NOT NULL DEFAULT 0,
    model_used TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_summaries_session ON session_summaries(session_id);
CREATE INDEX IF NOT EXISTS idx_summaries_range ON session_summaries(session_id, message_end_id);

CREATE TABLE IF NOT EXISTS clarification_sessions (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    turn_id TEXT NOT NULL,
    original_content TEXT NOT NULL,
    phase TEXT NOT NULL DEFAULT 'clarifying',
    round INTEGER NOT NULL DEFAULT 0,
    max_rounds INTEGER NOT NULL DEFAULT 3,
    candidates_json TEXT NOT NULL DEFAULT '[]',
    answers_json TEXT NOT NULL DEFAULT '[]',
    resolved_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_clarification_session ON clarification_sessions(session_id, phase);

CREATE TABLE IF NOT EXISTS session_turn_logs (
    turn_id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    path TEXT NOT NULL,
    question TEXT NOT NULL,
    model_id TEXT,
    persona_name TEXT,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    total_ms INTEGER,
    entry_count INTEGER NOT NULL DEFAULT 0,
    entries_json TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_turn_logs_session ON session_turn_logs(session_id, started_at DESC);

CREATE TABLE IF NOT EXISTS session_task_state (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    mode TEXT NOT NULL,
    payload TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session_llm_traces (
    id TEXT PRIMARY KEY,
    turn_id TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    stage TEXT NOT NULL,
    round INTEGER,
    model_id TEXT,
    started_at TEXT NOT NULL,
    elapsed_ms INTEGER,
    request_tokens INTEGER,
    response_tokens INTEGER,
    request_json TEXT NOT NULL,
    response_json TEXT NOT NULL,
    is_truncated INTEGER NOT NULL DEFAULT 0,
    is_error INTEGER NOT NULL DEFAULT 0,
    error TEXT
);

CREATE INDEX IF NOT EXISTS idx_llm_traces_turn ON session_llm_traces(turn_id, seq);
CREATE INDEX IF NOT EXISTS idx_llm_traces_session ON session_llm_traces(session_id, started_at DESC);

CREATE TABLE IF NOT EXISTS session_git_bindings (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    base_branch TEXT NOT NULL,
    base_commit TEXT NOT NULL,
    branch TEXT NOT NULL,
    worktree_path TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session_mcp_bindings (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    server_name TEXT NOT NULL,
    PRIMARY KEY (session_id, server_name)
);

CREATE INDEX IF NOT EXISTS idx_session_mcp_bindings_server ON session_mcp_bindings(server_name);

CREATE TABLE IF NOT EXISTS session_request_context (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    messages_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
";

const LEGACY_TABLES: &str = "
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    model_id TEXT NOT NULL,
    system_prompt TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    project_id TEXT REFERENCES projects(id),
    task_mode TEXT NOT NULL DEFAULT 'auto'
);

CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    tool_calls TEXT,
    tool_call_id TEXT,
    tool_name TEXT,
    tokens INTEGER,
    created_at TEXT NOT NULL,
    FOREIGN KEY (session_id) REFERENCES sessions(id)
);

CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);

CREATE TABLE IF NOT EXISTS session_summaries (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    message_start_id TEXT NOT NULL,
    message_end_id TEXT NOT NULL,
    summary TEXT NOT NULL,
    key_points TEXT,
    original_token_count INTEGER NOT NULL DEFAULT 0,
    summary_token_count INTEGER NOT NULL DEFAULT 0,
    model_used TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_summaries_session ON session_summaries(session_id);
CREATE INDEX IF NOT EXISTS idx_summaries_range ON session_summaries(session_id, message_end_id);

CREATE TABLE IF NOT EXISTS clarification_sessions (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    turn_id TEXT NOT NULL,
    original_content TEXT NOT NULL,
    phase TEXT NOT NULL DEFAULT 'clarifying',
    round INTEGER NOT NULL DEFAULT 0,
    max_rounds INTEGER NOT NULL DEFAULT 3,
    candidates_json TEXT NOT NULL DEFAULT '[]',
    answers_json TEXT NOT NULL DEFAULT '[]',
    resolved_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session_turn_logs (
    turn_id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    status TEXT NOT NULL,
    path TEXT NOT NULL,
    question TEXT NOT NULL,
    model_id TEXT,
    persona_name TEXT,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    total_ms INTEGER,
    entry_count INTEGER NOT NULL DEFAULT 0,
    entries_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session_task_state (
    session_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    payload TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session_llm_traces (
    id TEXT PRIMARY KEY,
    turn_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    stage TEXT NOT NULL,
    round INTEGER,
    model_id TEXT,
    started_at TEXT NOT NULL,
    elapsed_ms INTEGER,
    request_tokens INTEGER,
    response_tokens INTEGER,
    request_json TEXT NOT NULL,
    response_json TEXT NOT NULL,
    is_truncated INTEGER NOT NULL DEFAULT 0,
    is_error INTEGER NOT NULL DEFAULT 0,
    error TEXT
);
";

fn table_exists(conn: &Connection, name: &str) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
        params![name],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let count: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name=?1"),
        params![column],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn user_version(conn: &Connection) -> Result<i32> {
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn set_user_version(conn: &Connection, version: i32) -> Result<()> {
    conn.pragma_update(None, "user_version", version)?;
    Ok(())
}

fn add_legacy_column(conn: &Connection, column: &str, ddl: &str) -> Result<()> {
    if !has_column(conn, "sessions", column)? {
        conn.execute_batch(&format!("ALTER TABLE sessions ADD COLUMN {column} {ddl};"))?;
    }
    Ok(())
}

fn recover_sessions_old(conn: &Connection) -> Result<()> {
    if !table_exists(conn, "sessions_old")? {
        return Ok(());
    }
    if !has_column(conn, "sessions_old", "provider")? {
        return Ok(());
    }
    let new_rows: i64 = conn.query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))?;
    if new_rows == 0 {
        conn.execute_batch(
            "DROP TABLE sessions;
             ALTER TABLE sessions_old RENAME TO sessions;",
        )?;
        return Ok(());
    }
    if !has_column(conn, "sessions", "provider")? {
        conn.execute_batch(
            "INSERT OR IGNORE INTO sessions
                 (id, title, model_id, system_prompt, created_at, updated_at)
             SELECT id, title, model_id, system_prompt, created_at, updated_at
             FROM sessions_old;",
        )?;
    }
    conn.execute_batch("DROP TABLE sessions_old;")?;
    Ok(())
}

fn prepare_legacy(conn: &Connection) -> Result<()> {
    recover_sessions_old(conn)?;

    let has_legacy_model = has_column(conn, "sessions", "model")?;
    if has_legacy_model {
        conn.execute_batch(
            "ALTER TABLE sessions RENAME TO sessions_model_old;
             CREATE TABLE sessions (
                 id TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 model_id TEXT NOT NULL,
                 system_prompt TEXT,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             INSERT INTO sessions (id, title, model_id, system_prompt, created_at, updated_at)
             SELECT id, title, COALESCE(model, 'default-openai'), system_prompt, created_at, updated_at
             FROM sessions_model_old;
             DROP TABLE sessions_model_old;",
        )?;
    }

    if !has_column(conn, "workflow_runs", "trigger_type")? {
        conn.execute_batch(
            "ALTER TABLE workflow_runs ADD COLUMN trigger_type TEXT NOT NULL DEFAULT 'manual';
             ALTER TABLE workflow_runs ADD COLUMN step_progress TEXT;",
        )?;
    }
    if !has_column(conn, "messages", "tool_name")? {
        conn.execute_batch("ALTER TABLE messages ADD COLUMN tool_name TEXT;")?;
    }

    add_legacy_column(conn, "title_source", "TEXT NOT NULL DEFAULT 'manual'")?;
    add_legacy_column(conn, "archived", "INTEGER NOT NULL DEFAULT 0")?;
    add_legacy_column(conn, "persona_id", "TEXT REFERENCES personas(id)")?;
    add_legacy_column(conn, "config", "TEXT")?;
    add_legacy_column(conn, "mode", "TEXT NOT NULL DEFAULT 'chat'")?;
    add_legacy_column(conn, "project_id", "TEXT REFERENCES projects(id)")?;
    add_legacy_column(conn, "provider", "TEXT NOT NULL DEFAULT ''")?;
    add_legacy_column(conn, "parent_session_id", "TEXT")?;
    add_legacy_column(conn, "agent_id", "TEXT")?;
    add_legacy_column(conn, "kind", "TEXT NOT NULL DEFAULT 'primary'")?;
    add_legacy_column(conn, "task_mode", "TEXT NOT NULL DEFAULT 'auto'")?;
    add_legacy_column(conn, "subagent_brief", "TEXT")?;
    add_legacy_column(conn, "base_branch", "TEXT")?;
    add_legacy_column(conn, "base_commit", "TEXT")?;
    add_legacy_column(conn, "branch", "TEXT")?;
    add_legacy_column(conn, "worktree_path", "TEXT")?;
    add_legacy_column(conn, "linked_mcp_servers", "TEXT")?;

    conn.execute_batch(
        "DROP INDEX IF EXISTS idx_exec_plans_session;
         DROP INDEX IF EXISTS idx_exec_steps_plan;
         DROP TABLE IF EXISTS execution_plan_steps;
         DROP TABLE IF EXISTS execution_plans;
         DROP INDEX IF EXISTS idx_intents_domain;
         DROP TABLE IF EXISTS intents;
         DROP TABLE IF EXISTS intent_domains;
         DROP TABLE IF EXISTS resource_scopes;",
    )?;
    Ok(())
}

fn create_v2_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(BASE_SCHEMA)?;
    conn.execute_batch(SESSION_SCHEMA)?;
    set_user_version(conn, SCHEMA_VERSION)?;
    Ok(())
}

pub fn init_schema(conn: &Connection) -> Result<()> {
    let version = user_version(conn)?;
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    if !table_exists(conn, "sessions")? {
        return create_v2_schema(conn);
    }
    migrate_v1_to_v2(conn)
}

fn migrate_v1_to_v2(conn: &Connection) -> Result<()> {
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let outcome = (|| -> Result<()> {
        conn.execute_batch(BASE_SCHEMA)?;
        conn.execute_batch(LEGACY_TABLES)?;
        prepare_legacy(conn)?;
        let tx = conn.unchecked_transaction()?;
        migrate_data(&tx)?;
        tx.commit()?;
        Ok(())
    })();
    let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
    outcome
}

const LEGACY_SESSION_TABLES: [&str; 7] = [
    "sessions",
    "messages",
    "session_summaries",
    "clarification_sessions",
    "session_turn_logs",
    "session_task_state",
    "session_llm_traces",
];

const LEGACY_INDEXES: [&str; 11] = [
    "idx_sessions_project",
    "idx_sessions_updated",
    "idx_sessions_parent",
    "idx_messages_session",
    "idx_summaries_session",
    "idx_summaries_range",
    "idx_clarification_session",
    "idx_turn_logs_session",
    "idx_llm_traces_turn",
    "idx_llm_traces_session",
    "idx_sessions_parent",
];

fn normalize_legacy_config(raw: Option<String>) -> String {
    let config = raw
        .as_deref()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value.as_object().cloned())
        .and_then(|object| object.get("enabled_tools").cloned())
        .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
        .map(|tools| SessionConfig {
            enabled_tools: Some(tools),
        })
        .unwrap_or_default();
    serde_json::to_string(&config).unwrap_or_else(|_| "{}".to_string())
}

fn legacy_session_ids(conn: &Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT id FROM sessions_v1")?;
    let ids = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<std::result::Result<HashSet<_>, _>>()?;
    Ok(ids)
}

fn reference_exists(conn: &Connection, table: &str, id: &Option<String>) -> Result<bool> {
    let Some(id) = id else {
        return Ok(false);
    };
    let exists: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM {table} WHERE id = ?1"),
        params![id],
        |row| row.get(0),
    )?;
    Ok(exists > 0)
}

fn migrate_data(conn: &Connection) -> Result<()> {
    for name in LEGACY_SESSION_TABLES {
        if table_exists(conn, name)? && !table_exists(conn, &format!("{name}_v1"))? {
            conn.execute_batch(&format!("ALTER TABLE {name} RENAME TO {name}_v1;"))?;
        }
    }
    for index in LEGACY_INDEXES {
        conn.execute_batch(&format!("DROP INDEX IF EXISTS {index};"))?;
    }
    conn.execute_batch(SESSION_SCHEMA)?;

    let session_ids = legacy_session_ids(conn)?;
    let mut migrated = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, title, model_id, provider, system_prompt, persona_id, config,
                    title_source, archived, created_at, updated_at, project_id,
                    parent_session_id, agent_id, kind, task_mode, subagent_brief,
                    base_branch, base_commit, branch, worktree_path, linked_mcp_servers
             FROM sessions_v1",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(LegacySessionRow {
                id: row.get(0)?,
                title: row.get(1)?,
                model_id: row.get(2)?,
                provider: row.get(3)?,
                system_prompt: row.get(4)?,
                persona_id: row.get(5)?,
                config: row.get(6)?,
                title_source: row.get(7)?,
                archived: row.get::<_, i32>(8)? != 0,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
                project_id: row.get(11)?,
                parent_session_id: row.get(12)?,
                agent_id: row.get(13)?,
                kind: row.get(14)?,
                task_mode: row.get(15)?,
                subagent_brief: row.get(16)?,
                base_branch: row.get(17)?,
                base_commit: row.get(18)?,
                branch: row.get(19)?,
                worktree_path: row.get(20)?,
                linked_mcp_servers: row.get(21)?,
            })
        })?;
        for row in rows {
            migrated.push(row?);
        }
    }

    for row in &migrated {
        let parent = row
            .parent_session_id
            .as_ref()
            .filter(|parent| *parent != &row.id && session_ids.contains(*parent))
            .cloned();
        let kind = match row.kind.as_str() {
            "subagent" => "subagent",
            "primary" => "primary",
            _ if parent.is_some() => "subagent",
            _ => "primary",
        };
        let task_mode = match row.task_mode.as_str() {
            "auto" | "todo" | "dag" => row.task_mode.as_str(),
            _ => "auto",
        };
        let project_id = row
            .project_id
            .clone()
            .filter(|id| reference_exists(conn, "projects", &Some(id.clone())).unwrap_or(false));
        let persona_id = row
            .persona_id
            .clone()
            .filter(|id| reference_exists(conn, "personas", &Some(id.clone())).unwrap_or(false));
        conn.execute(
            "INSERT INTO sessions
                (id, title, title_source, model_id, provider, system_prompt, persona_id,
                 project_id, parent_session_id, agent_id, kind, task_mode, subagent_brief,
                 config, archived, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                row.id,
                row.title,
                row.title_source,
                row.model_id,
                row.provider,
                row.system_prompt,
                persona_id,
                project_id,
                parent,
                row.agent_id,
                kind,
                task_mode,
                row.subagent_brief,
                normalize_legacy_config(row.config.clone()),
                row.archived as i32,
                row.created_at,
                row.updated_at,
            ],
        )?;
    }

    for row in &migrated {
        let is_subagent = matches!(row.kind.as_str(), "subagent")
            || row
                .parent_session_id
                .as_ref()
                .is_some_and(|parent| parent != &row.id && session_ids.contains(parent));
        if is_subagent {
            continue;
        }
        if let (Some(base_branch), Some(base_commit), Some(branch), Some(worktree_path)) = (
            row.base_branch.as_ref().filter(|v| !v.is_empty()),
            row.base_commit.as_ref().filter(|v| !v.is_empty()),
            row.branch.as_ref().filter(|v| !v.is_empty()),
            row.worktree_path.as_ref().filter(|v| !v.is_empty()),
        ) {
            conn.execute(
                "INSERT OR REPLACE INTO session_git_bindings
                    (session_id, base_branch, base_commit, branch, worktree_path)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![row.id, base_branch, base_commit, branch, worktree_path],
            )?;
        }
        if let Some(raw) = row.linked_mcp_servers.as_deref() {
            let parsed: Vec<String> = serde_json::from_str(raw).unwrap_or_default();
            for server in normalize_mcp_servers(&parsed) {
                conn.execute(
                    "INSERT OR IGNORE INTO session_mcp_bindings (session_id, server_name)
                     VALUES (?1, ?2)",
                    params![row.id, server],
                )?;
            }
        }
    }

    let mut request_keys: Vec<(String, String)> = Vec::new();
    {
        let mut stmt =
            conn.prepare("SELECT key, value FROM settings WHERE key LIKE 'request_ctx:%'")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            request_keys.push(row?);
        }
    }
    for (key, value) in &request_keys {
        if let Some(session_id) = key.strip_prefix("request_ctx:") {
            if session_ids.contains(session_id) {
                let updated_at: String = conn
                    .query_row(
                        "SELECT updated_at FROM sessions WHERE id = ?1",
                        params![session_id],
                        |row| row.get(0),
                    )
                    .optional()?
                    .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
                conn.execute(
                    "INSERT OR REPLACE INTO session_request_context
                        (session_id, messages_json, updated_at)
                     VALUES (?1, ?2, ?3)",
                    params![session_id, value, updated_at],
                )?;
            }
        }
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
    }

    copy_child_table(
        conn,
        "messages",
        "id, session_id, role, content, tool_calls, tool_call_id, tool_name, tokens, created_at",
        "messages_v1",
        "id, session_id, role, content, tool_calls, tool_call_id, tool_name, tokens, created_at",
    )?;
    copy_child_table(
        conn,
        "session_summaries",
        "id, session_id, message_start_id, message_end_id, summary, key_points, original_token_count, summary_token_count, model_used, created_at",
        "session_summaries_v1",
        "id, session_id, message_start_id, message_end_id, summary, key_points, original_token_count, summary_token_count, model_used, created_at",
    )?;
    copy_child_table(
        conn,
        "clarification_sessions",
        "id, session_id, turn_id, original_content, phase, round, max_rounds, candidates_json, answers_json, resolved_json, created_at, updated_at",
        "clarification_sessions_v1",
        "id, session_id, turn_id, original_content, phase, round, max_rounds, candidates_json, answers_json, resolved_json, created_at, updated_at",
    )?;
    copy_child_table(
        conn,
        "session_turn_logs",
        "turn_id, session_id, status, path, question, model_id, persona_name, started_at, finished_at, total_ms, entry_count, entries_json",
        "session_turn_logs_v1",
        "turn_id, session_id, status, path, question, model_id, persona_name, started_at, finished_at, total_ms, entry_count, entries_json",
    )?;
    copy_child_table(
        conn,
        "session_task_state",
        "session_id, mode, payload, updated_at",
        "session_task_state_v1",
        "session_id, mode, payload, updated_at",
    )?;
    copy_child_table(
        conn,
        "session_llm_traces",
        "id, turn_id, session_id, seq, stage, round, model_id, started_at, elapsed_ms, request_tokens, response_tokens, request_json, response_json, is_truncated, is_error, error",
        "session_llm_traces_v1",
        "id, turn_id, session_id, seq, stage, round, model_id, started_at, elapsed_ms, request_tokens, response_tokens, request_json, response_json, is_truncated, is_error, error",
    )?;

    for name in [
        "messages_v1",
        "session_summaries_v1",
        "clarification_sessions_v1",
        "session_turn_logs_v1",
        "session_task_state_v1",
        "session_llm_traces_v1",
        "sessions_v1",
    ] {
        conn.execute_batch(&format!("DROP TABLE IF EXISTS {name};"))?;
    }

    verify_foreign_keys(conn)?;
    set_user_version(conn, SCHEMA_VERSION)?;
    Ok(())
}

struct LegacySessionRow {
    id: String,
    title: String,
    model_id: String,
    provider: String,
    system_prompt: Option<String>,
    persona_id: Option<String>,
    config: Option<String>,
    title_source: String,
    archived: bool,
    created_at: String,
    updated_at: String,
    project_id: Option<String>,
    parent_session_id: Option<String>,
    agent_id: Option<String>,
    kind: String,
    task_mode: String,
    subagent_brief: Option<String>,
    base_branch: Option<String>,
    base_commit: Option<String>,
    branch: Option<String>,
    worktree_path: Option<String>,
    linked_mcp_servers: Option<String>,
}

fn copy_child_table(
    conn: &Connection,
    target: &str,
    target_columns: &str,
    source: &str,
    source_columns: &str,
) -> Result<()> {
    if !table_exists(conn, source)? {
        return Ok(());
    }
    conn.execute_batch(&format!(
        "INSERT OR IGNORE INTO {target} ({target_columns})
         SELECT {source_columns} FROM {source}
         WHERE session_id IN (SELECT id FROM sessions);"
    ))?;
    Ok(())
}

fn verify_foreign_keys(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let table: String = row.get(0)?;
        let rowid: Option<i64> = row.get(1).ok();
        let parent: String = row.get(2)?;
        return Err(AppError::InvalidInput(format!(
            "foreign key check failed for table '{table}' row {rowid:?} referencing '{parent}'"
        )));
    }
    Ok(())
}
