use super::*;
use crate::db::models::{
    LlmTraceRecord, Message, PersonaRecord, Session, SessionConfig, SessionSummary,
    SessionTaskState, TurnLogRecord,
};
use rusqlite::{params, Connection};

const TEST_TS: &str = "2026-11-05T00:00:00Z";

fn mk_session(id: &str) -> Session {
    Session {
        id: id.to_string(),
        title: format!("会话-{id}"),
        model_id: "model-a".to_string(),
        provider: "test".to_string(),
        system_prompt: None,
        persona_id: None,
        config: SessionConfig::default(),
        title_source: "manual".to_string(),
        archived: false,
        created_at: TEST_TS.to_string(),
        updated_at: TEST_TS.to_string(),
        project_id: None,
        parent_session_id: None,
        agent_id: None,
        kind: "primary".to_string(),
        task_mode: "auto".to_string(),
        subagent_brief: None,
        base_branch: None,
        base_commit: None,
        branch: None,
        worktree_path: None,
        linked_mcp_servers: Vec::new(),
    }
}

fn add_project(db: &Database, id: &str) {
    db.create_project(&Project {
        id: id.to_string(),
        name: id.to_string(),
        path: format!("/tmp/{id}"),
        created_at: TEST_TS.to_string(),
        updated_at: TEST_TS.to_string(),
    })
    .unwrap();
}

fn add_persona(db: &Database, id: &str) {
    db.insert_persona(&PersonaRecord {
        id: id.to_string(),
        name: id.to_string(),
        title: String::new(),
        emoji: String::new(),
        description: String::new(),
        system_prompt: "prompt".to_string(),
        temperature: 0.3,
        response_style: "concise".to_string(),
        model_provider: String::new(),
        model_name: String::new(),
        is_default: false,
        created_at: TEST_TS.to_string(),
        updated_at: TEST_TS.to_string(),
    })
    .unwrap();
}

fn msg(session_id: &str) -> Message {
    Message {
        id: format!("m-{session_id}"),
        session_id: session_id.to_string(),
        role: "user".to_string(),
        content: "hi".to_string(),
        tool_calls: None,
        tool_call_id: None,
        tool_name: None,
        tokens: None,
        created_at: TEST_TS.to_string(),
    }
}

fn summary(session_id: &str) -> SessionSummary {
    SessionSummary {
        id: format!("sum-{session_id}"),
        session_id: session_id.to_string(),
        message_start_id: "a".to_string(),
        message_end_id: "b".to_string(),
        summary: "s".to_string(),
        key_points: None,
        original_token_count: 1,
        summary_token_count: 1,
        model_used: None,
        created_at: TEST_TS.to_string(),
    }
}

fn turn_log(session_id: &str) -> TurnLogRecord {
    TurnLogRecord {
        turn_id: format!("turn-{session_id}"),
        session_id: session_id.to_string(),
        status: "completed".to_string(),
        path: "fast".to_string(),
        question: "hi".to_string(),
        model_id: None,
        persona_name: None,
        started_at: TEST_TS.to_string(),
        finished_at: None,
        total_ms: None,
        entry_count: 0,
        entries: Vec::new(),
    }
}

fn llm_trace(session_id: &str) -> LlmTraceRecord {
    LlmTraceRecord {
        id: format!("trace-{session_id}"),
        turn_id: format!("turn-{session_id}"),
        session_id: session_id.to_string(),
        seq: 1,
        stage: "execute".to_string(),
        round: None,
        model_id: None,
        started_at: TEST_TS.to_string(),
        elapsed_ms: None,
        request_tokens: None,
        response_tokens: None,
        request_json: "{}".to_string(),
        response_json: "{}".to_string(),
        is_truncated: false,
        is_error: false,
        error: None,
    }
}

fn seed_children(db: &Database, session_id: &str) {
    db.insert_message(&msg(session_id)).unwrap();
    db.insert_summary(&summary(session_id)).unwrap();
    db.create_clarification(crate::db::clarification_repo::NewClarification {
        session_id,
        turn_id: "turn",
        original_content: "hi",
        max_rounds: 3,
        candidates_json: "[]",
    })
    .unwrap();
    db.upsert_session_task_state(&SessionTaskState {
        session_id: session_id.to_string(),
        mode: "todo".to_string(),
        payload: "{}".to_string(),
        updated_at: TEST_TS.to_string(),
    })
    .unwrap();
    db.insert_turn_log(&turn_log(session_id)).unwrap();
    db.insert_llm_trace(&llm_trace(session_id)).unwrap();
    db.save_request_context(session_id, "[{}]").unwrap();
}

fn count(db: &Database, sql: &str) -> i64 {
    db.conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn table_exists_for_test(conn: &Connection, name: &str) -> bool {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
            params![name],
            |row| row.get(0),
        )
        .unwrap();
    count > 0
}

fn create_v1_schema(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE projects (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            path TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE personas (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL DEFAULT '',
            emoji TEXT NOT NULL DEFAULT '',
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
        CREATE TABLE settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE sessions (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            model_id TEXT NOT NULL,
            provider TEXT NOT NULL DEFAULT '',
            system_prompt TEXT,
            persona_id TEXT,
            config TEXT,
            title_source TEXT NOT NULL DEFAULT 'manual',
            archived INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            mode TEXT NOT NULL DEFAULT 'chat',
            project_id TEXT,
            parent_session_id TEXT,
            agent_id TEXT,
            kind TEXT NOT NULL DEFAULT 'primary',
            task_mode TEXT NOT NULL DEFAULT 'auto',
            subagent_brief TEXT,
            base_branch TEXT,
            base_commit TEXT,
            branch TEXT,
            worktree_path TEXT,
            linked_mcp_servers TEXT
        );
        CREATE TABLE messages (
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            role TEXT NOT NULL,
            content TEXT NOT NULL,
            tool_calls TEXT,
            tool_call_id TEXT,
            tool_name TEXT,
            tokens INTEGER,
            created_at TEXT NOT NULL
        );
        CREATE TABLE session_summaries (
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            message_start_id TEXT NOT NULL,
            message_end_id TEXT NOT NULL,
            summary TEXT NOT NULL,
            key_points TEXT,
            original_token_count INTEGER NOT NULL DEFAULT 0,
            summary_token_count INTEGER NOT NULL DEFAULT 0,
            model_used TEXT,
            created_at TEXT NOT NULL
        );
        CREATE TABLE clarification_sessions (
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
        CREATE TABLE session_turn_logs (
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
        CREATE TABLE session_task_state (
            session_id TEXT PRIMARY KEY,
            mode TEXT NOT NULL,
            payload TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE session_llm_traces (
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
        );",
    )
    .unwrap();
}

fn seed_v1_data(conn: &Connection) {
    conn.execute(
        "INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p1', 'P', '/tmp/p', ?1, ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO personas (id, name, system_prompt, created_at, updated_at) VALUES ('persona-1', 'P', 'x', ?1, ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, title, model_id, provider, persona_id, config, title_source, archived, created_at, updated_at, mode, project_id, parent_session_id, agent_id, kind, task_mode, base_branch, base_commit, branch, worktree_path, linked_mcp_servers)
         VALUES ('s-primary', '主会话', 'm', 'openai', 'persona-1', '{\"enabled_tools\":[\"read\"],\"workspace_path\":\"/x\"}', 'manual', 0, ?1, ?1, 'chat', 'p1', NULL, NULL, 'primary', 'auto', 'main', 'abc', 'ai/s-primary', '/tmp/wt', '[\" github \",\"\",\"filesystem\",\"github\"]')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, title, model_id, provider, config, title_source, archived, created_at, updated_at, mode, project_id, parent_session_id, agent_id, kind, task_mode, base_branch, base_commit, branch, worktree_path, linked_mcp_servers)
         VALUES ('s-child', '子会话', 'm', 'openai', '{\"enabled_tools\":[\"read\",\"shell\"]}', 'auto', 0, ?1, ?1, 'chat', 'p1', 's-primary', 'reviewer', 'subagent', 'auto', 'main', 'abc', 'ai/s-primary', '/tmp/wt', '[\"github\"]')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, title, model_id, provider, config, title_source, archived, created_at, updated_at, mode, project_id, kind, task_mode, base_branch, base_commit, branch, worktree_path, linked_mcp_servers)
         VALUES ('s-partial-git', '部分Git', 'm', 'openai', 'not-json', 'manual', 0, ?1, ?1, 'chat', 'p1', 'primary', 'auto', 'main', 'abc', NULL, '/tmp/wt', '[]')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, title, model_id, provider, config, title_source, archived, created_at, updated_at, mode, project_id, persona_id, kind, task_mode)
         VALUES ('s-dangling', '悬空', 'm', 'openai', '{\"ok\":true,\"enabled_tools\":[\"read\"]}', 'manual', 0, ?1, ?1, 'chat', 'ghost-project', 'ghost-persona', 'chat', 'weird')",
        params![TEST_TS],
    )
    .unwrap();

    conn.execute(
        "INSERT INTO messages (id, session_id, role, content, created_at) VALUES ('m-1', 's-primary', 'user', 'hi', ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO messages (id, session_id, role, content, created_at) VALUES ('m-orphan', 'ghost-session', 'user', 'orphan', ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_summaries (id, session_id, message_start_id, message_end_id, summary, created_at) VALUES ('sum-1', 's-primary', 'a', 'b', 'sum', ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_summaries (id, session_id, message_start_id, message_end_id, summary, created_at) VALUES ('sum-orphan', 'ghost-session', 'a', 'b', 'sum', ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO clarification_sessions (id, session_id, turn_id, original_content, created_at, updated_at) VALUES ('clar-1', 's-primary', 't', 'hi', ?1, ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO clarification_sessions (id, session_id, turn_id, original_content, created_at, updated_at) VALUES ('clar-orphan', 'ghost-session', 't', 'hi', ?1, ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_turn_logs (turn_id, session_id, status, path, question, started_at, entry_count, entries_json) VALUES ('turn-1', 's-primary', 'completed', 'fast', 'hi', ?1, 0, '[]')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_turn_logs (turn_id, session_id, status, path, question, started_at, entry_count, entries_json) VALUES ('turn-orphan', 'ghost-session', 'completed', 'fast', 'hi', ?1, 0, '[]')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_task_state (session_id, mode, payload, updated_at) VALUES ('s-primary', 'todo', '{}', ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_task_state (session_id, mode, payload, updated_at) VALUES ('ghost-session', 'todo', '{}', ?1)",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_llm_traces (id, turn_id, session_id, seq, stage, started_at, request_json, response_json) VALUES ('trace-1', 'turn-1', 's-primary', 1, 'execute', ?1, '{}', '{}')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session_llm_traces (id, turn_id, session_id, seq, stage, started_at, request_json, response_json) VALUES ('trace-orphan', 'turn-1', 'ghost-session', 1, 'execute', ?1, '{}', '{}')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('request_ctx:s-primary', '[{\"role\":\"user\"}]')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('request_ctx:ghost-session', '[]')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('other', 'keep')",
        [],
    )
    .unwrap();
}

#[test]
fn fresh_database_uses_v2_schema() {
    let db = Database::new_test().expect("in-memory db");
    let version: i32 = db
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 2);
    let foreign_keys: i32 = db
        .conn
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(foreign_keys, 1);
    for table in [
        "session_git_bindings",
        "session_mcp_bindings",
        "session_request_context",
    ] {
        assert!(
            table_exists_for_test(&db.conn, table),
            "missing table {table}"
        );
    }
    let legacy_columns: i64 = db
        .conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('sessions')
             WHERE name IN ('mode', 'linked_mcp_servers', 'base_branch', 'base_commit', 'branch', 'worktree_path')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(legacy_columns, 0);
    let legacy_tables: i64 = db
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table'
             AND name IN ('intents', 'intent_domains', 'resource_scopes')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(legacy_tables, 0);
}

#[test]
fn migration_v1_to_v2_moves_data_cleans_orphans_and_is_idempotent() {
    let conn = Connection::open_in_memory().unwrap();
    Database::configure_connection(&conn).unwrap();
    create_v1_schema(&conn);
    seed_v1_data(&conn);

    crate::db::migrations::init_schema(&conn).unwrap();
    crate::db::migrations::init_schema(&conn).unwrap();

    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 2);
    let foreign_keys: i32 = conn
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(foreign_keys, 1);
    let legacy_columns: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('sessions')
             WHERE name IN ('mode', 'linked_mcp_servers', 'base_branch', 'base_commit', 'branch', 'worktree_path')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(legacy_columns, 0);
    let fk_violations: i64 = conn
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(fk_violations, 0);

    let db = Database { conn };
    let primary = db.get_session("s-primary").unwrap().unwrap();
    assert_eq!(primary.config.enabled_tools, Some(vec!["read".to_string()]));
    assert_eq!(
        primary.linked_mcp_servers,
        vec!["github".to_string(), "filesystem".to_string()]
    );
    assert_eq!(primary.base_branch.as_deref(), Some("main"));
    assert_eq!(primary.branch.as_deref(), Some("ai/s-primary"));
    assert_eq!(primary.worktree_path.as_deref(), Some("/tmp/wt"));
    assert_eq!(primary.project_id.as_deref(), Some("p1"));
    assert_eq!(primary.persona_id.as_deref(), Some("persona-1"));

    let child = db.get_session("s-child").unwrap().unwrap();
    assert_eq!(
        child.config.enabled_tools,
        Some(vec!["read".to_string(), "shell".to_string()])
    );
    assert_eq!(child.linked_mcp_servers, primary.linked_mcp_servers);
    assert_eq!(child.worktree_path, primary.worktree_path);
    let child_own_git: i64 = db
        .conn
        .query_row(
            "SELECT COUNT(*) FROM session_git_bindings WHERE session_id='s-child'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(child_own_git, 0);
    let child_own_mcp: i64 = db
        .conn
        .query_row(
            "SELECT COUNT(*) FROM session_mcp_bindings WHERE session_id='s-child'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(child_own_mcp, 0);

    let partial = db.get_session("s-partial-git").unwrap().unwrap();
    assert!(partial.worktree_path.is_none());
    assert_eq!(partial.config.enabled_tools, None);
    let dangling = db.get_session("s-dangling").unwrap().unwrap();
    assert!(dangling.project_id.is_none());
    assert!(dangling.persona_id.is_none());
    assert_eq!(dangling.kind, "primary");
    assert_eq!(dangling.task_mode, "auto");

    assert_eq!(db.get_messages("s-primary").unwrap().len(), 1);
    assert_eq!(db.get_session_summaries("s-primary").unwrap().len(), 1);
    assert!(db
        .latest_pending_clarification("s-primary")
        .unwrap()
        .is_some());
    assert_eq!(db.list_turn_logs("s-primary").unwrap().len(), 1);
    assert!(db.load_session_task_state("s-primary").unwrap().is_some());
    assert_eq!(db.list_llm_traces("turn-1").unwrap().len(), 1);
    assert_eq!(
        db.get_request_context("s-primary").unwrap().as_deref(),
        Some("[{\"role\":\"user\"}]")
    );
    assert_eq!(
        db.conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE session_id='ghost-session'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    let ctx_keys: i64 = db
        .conn
        .query_row(
            "SELECT COUNT(*) FROM settings WHERE key LIKE 'request_ctx:%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(ctx_keys, 0);
    assert_eq!(db.get_setting("other").unwrap().as_deref(), Some("keep"));
    let workspace_leak: i64 = db
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE config LIKE '%workspace_path%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(workspace_leak, 0);
}

#[test]
fn delete_session_cascades_all_session_data_and_subagents() {
    let db = Database::new_test().expect("in-memory db");
    add_project(&db, "p1");
    add_persona(&db, "persona-1");
    let mut parent = mk_session("parent");
    parent.project_id = Some("p1".to_string());
    parent.persona_id = Some("persona-1".to_string());
    parent.base_branch = Some("main".to_string());
    parent.base_commit = Some("abc".to_string());
    parent.branch = Some("ai/parent".to_string());
    parent.worktree_path = Some("/tmp/wt".to_string());
    parent.linked_mcp_servers = vec!["github".to_string()];
    db.create_session(&parent).unwrap();
    seed_children(&db, "parent");
    let child = db
        .create_subagent_session("parent", "reviewer", "子会话", "m", "p", None)
        .unwrap();
    seed_children(&db, &child.id);

    db.delete_session("parent").unwrap();

    for table in [
        "sessions",
        "messages",
        "session_summaries",
        "clarification_sessions",
        "session_turn_logs",
        "session_task_state",
        "session_llm_traces",
        "session_git_bindings",
        "session_mcp_bindings",
        "session_request_context",
    ] {
        assert_eq!(
            count(&db, &format!("SELECT COUNT(*) FROM {table}")),
            0,
            "table {table} should be empty"
        );
    }
}

#[test]
fn clear_session_removes_dialog_state_but_keeps_run_history() {
    let db = Database::new_test().expect("in-memory db");
    let session = mk_session("s-clear");
    db.create_session(&session).unwrap();
    seed_children(&db, "s-clear");
    let config = SessionConfig {
        enabled_tools: Some(vec!["read".to_string()]),
    };
    db.update_session_config("s-clear", &config).unwrap();

    db.clear_messages("s-clear").unwrap();

    assert!(db.get_messages("s-clear").unwrap().is_empty());
    assert!(db.get_session_summaries("s-clear").unwrap().is_empty());
    assert!(db
        .latest_pending_clarification("s-clear")
        .unwrap()
        .is_none());
    assert!(db.load_session_task_state("s-clear").unwrap().is_none());
    assert!(db.get_request_context("s-clear").unwrap().is_none());
    assert_eq!(db.list_turn_logs("s-clear").unwrap().len(), 1);
    assert_eq!(db.list_llm_traces("turn-s-clear").unwrap().len(), 1);
    let loaded = db.get_session("s-clear").unwrap().unwrap();
    assert_eq!(loaded.config.enabled_tools, Some(vec!["read".to_string()]));
}

#[test]
fn delete_project_rejects_when_sessions_exist_and_succeeds_after_cleanup() {
    let db = Database::new_test().expect("in-memory db");
    add_project(&db, "p1");
    let mut session = mk_session("s-project");
    session.project_id = Some("p1".to_string());
    db.create_session(&session).unwrap();

    let error = db.delete_project("p1").unwrap_err();
    assert!(matches!(error, crate::error::AppError::InvalidInput(_)));
    assert!(db.get_project("p1").unwrap().is_some());
    assert!(db.get_session("s-project").unwrap().is_some());

    db.delete_session("s-project").unwrap();
    db.delete_project("p1").unwrap();
    assert!(db.get_project("p1").unwrap().is_none());
}

#[test]
fn delete_persona_nulls_session_reference() {
    let db = Database::new_test().expect("in-memory db");
    add_persona(&db, "persona-1");
    let mut session = mk_session("s-persona");
    session.persona_id = Some("persona-1".to_string());
    db.create_session(&session).unwrap();

    db.delete_persona("persona-1").unwrap();
    let loaded = db.get_session("s-persona").unwrap().unwrap();
    assert!(loaded.persona_id.is_none());
}

#[test]
fn session_checks_reject_unknown_kind_and_task_mode() {
    let db = Database::new_test().expect("in-memory db");
    let mut bad_kind = mk_session("bad-kind");
    bad_kind.kind = "chat".to_string();
    assert!(db.create_session(&bad_kind).is_err());
    let mut bad_mode = mk_session("bad-mode");
    bad_mode.task_mode = "weird".to_string();
    assert!(db.create_session(&bad_mode).is_err());
    let mut ok = mk_session("ok-mode");
    ok.task_mode = "todo".to_string();
    db.create_session(&ok).unwrap();
    assert_eq!(
        db.get_session("ok-mode").unwrap().unwrap().task_mode,
        "todo"
    );
}

#[test]
fn foreign_keys_cascade_child_tables_and_reject_orphans() {
    let db = Database::new_test().expect("in-memory db");
    assert!(db.insert_message(&msg("missing-session")).is_err());
    let session = mk_session("s-fk");
    db.create_session(&session).unwrap();
    db.insert_message(&msg("s-fk")).unwrap();
    db.conn
        .execute("DELETE FROM sessions WHERE id = 's-fk'", [])
        .unwrap();
    assert!(db.get_messages("s-fk").unwrap().is_empty());
}

#[test]
fn session_task_mode_and_state_round_trip() {
    let db = Database::new_test().expect("in-memory db");
    let mut session = mk_session("s-task");
    session.task_mode = "dag".to_string();
    db.create_session(&session).unwrap();
    assert_eq!(db.get_session("s-task").unwrap().unwrap().task_mode, "dag");
    db.update_session_task_mode("s-task", "todo").unwrap();
    assert_eq!(db.get_session("s-task").unwrap().unwrap().task_mode, "todo");
    let state = SessionTaskState {
        session_id: "s-task".to_string(),
        mode: "todo".to_string(),
        payload: r#"{"kind":"todo","todos":[]}"#.to_string(),
        updated_at: TEST_TS.to_string(),
    };
    db.upsert_session_task_state(&state).unwrap();
    assert_eq!(
        db.load_session_task_state("s-task").unwrap().unwrap().mode,
        "todo"
    );
}

#[test]
fn session_provider_column_round_trips() {
    let db = Database::new_test().expect("in-memory db");
    let mut session = mk_session("s-provider");
    session.provider = "anthropic".to_string();
    db.create_session(&session).unwrap();
    db.update_session_model("s-provider", "openai", "gpt-x")
        .unwrap();
    let loaded = db.get_session("s-provider").unwrap().unwrap();
    assert_eq!(loaded.provider, "openai");
    assert_eq!(loaded.model_id, "gpt-x");
}

#[test]
fn legacy_memory_contents_returns_empty_without_table() {
    let db = Database::new_test().expect("in-memory db");
    db.conn
        .execute_batch(
            "DROP TRIGGER IF EXISTS memories_ai;
             DROP TRIGGER IF EXISTS memories_ad;
             DROP TRIGGER IF EXISTS memories_au;
             DROP TABLE IF EXISTS memories_fts;
             DROP TABLE IF EXISTS memories;",
        )
        .unwrap();
    assert!(db.legacy_memory_contents().unwrap().is_empty());
}

#[test]
fn legacy_memory_contents_reads_rows_in_ascending_order() {
    let db = Database::new_test().expect("in-memory db");
    db.insert_legacy_memory_for_test("第一条").unwrap();
    db.insert_legacy_memory_for_test("第二条").unwrap();
    let contents = db.legacy_memory_contents().unwrap();
    assert_eq!(contents, vec!["第一条".to_string(), "第二条".to_string()]);
}

#[test]
fn open_at_enables_wal_busy_timeout_and_foreign_keys() {
    let db_path = std::env::temp_dir().join(format!("agent-wal-{}.db", uuid::Uuid::new_v4()));
    let db = Database::open_at(db_path.clone()).expect("open db");
    let journal: String = db
        .conn
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(journal.to_lowercase(), "wal");
    let busy_timeout: i64 = db
        .conn
        .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
        .unwrap();
    assert_eq!(busy_timeout, 5000);
    let foreign_keys: i32 = db
        .conn
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(foreign_keys, 1);

    db.conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    let writer_path = db_path.clone();
    let writer = std::thread::spawn(move || {
        let other = Database::open_at(writer_path).expect("reopen db");
        other
            .conn
            .execute("INSERT INTO settings(key, value) VALUES ('k', 'v')", [])
            .expect("second writer waits instead of SQLITE_BUSY");
        other
    });
    std::thread::sleep(std::time::Duration::from_millis(150));
    db.conn.execute_batch("COMMIT").unwrap();
    let other = writer.join().expect("writer thread");
    let value: String = other
        .conn
        .query_row("SELECT value FROM settings WHERE key = 'k'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(value, "v");

    drop(other);
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db_path.display()));
    }
}

#[test]
fn subagent_session_round_trips_parent_and_inherits_bindings() {
    let db = Database::new_test().expect("in-memory db");
    let mut parent = mk_session("parent");
    parent.base_branch = Some("main".to_string());
    parent.base_commit = Some("abc".to_string());
    parent.branch = Some("ai/parent".to_string());
    parent.worktree_path = Some("/tmp/wt".to_string());
    parent.linked_mcp_servers = vec!["github".to_string()];
    db.create_session(&parent).unwrap();

    let child = db
        .create_subagent_session("parent", "reviewer", "审查改动", "model-a", "test", None)
        .unwrap();
    assert_eq!(child.parent_session_id.as_deref(), Some("parent"));
    assert_eq!(child.agent_id.as_deref(), Some("reviewer"));
    assert_eq!(child.kind, "subagent");
    assert_eq!(child.branch.as_deref(), Some("ai/parent"));
    assert_eq!(child.worktree_path.as_deref(), Some("/tmp/wt"));
    assert_eq!(child.linked_mcp_servers, vec!["github".to_string()]);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM session_git_bindings WHERE session_id='reviewer'"
        ),
        0
    );
    let child_own_git: i64 = db
        .conn
        .query_row(
            "SELECT COUNT(*) FROM session_git_bindings WHERE session_id = ?1",
            params![child.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(child_own_git, 0);

    let children = db.child_sessions("parent").unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].id, child.id);
    assert!(db.child_sessions(&child.id).unwrap().is_empty());
}

#[test]
fn subagent_brief_round_trips() {
    let db = Database::new_test().expect("in-memory db");
    db.create_session(&mk_session("parent")).unwrap();
    let brief =
        r#"{"goal":"审查","constraints":["只读"],"deliverable":null,"source_intent_id":null}"#;
    let child = db
        .create_subagent_session(
            "parent",
            "reviewer",
            "审查改动",
            "model-a",
            "test",
            Some(brief),
        )
        .unwrap();
    assert_eq!(child.subagent_brief.as_deref(), Some(brief));
    let updated =
        r#"{"goal":"新目标","constraints":[],"deliverable":null,"source_intent_id":null}"#;
    db.update_subagent_brief(&child.id, Some(updated)).unwrap();
    let loaded = db.get_session(&child.id).unwrap().unwrap();
    assert_eq!(loaded.subagent_brief.as_deref(), Some(updated));
    let children = db.child_sessions("parent").unwrap();
    assert_eq!(children[0].subagent_brief.as_deref(), Some(updated));
}

#[test]
fn session_git_binding_round_trips_and_child_inherits() {
    let db = Database::new_test().expect("in-memory db");
    let mut parent = mk_session("git-parent");
    parent.base_branch = Some("main".to_string());
    parent.base_commit = Some("abc123".to_string());
    parent.branch = Some("ai/git-parent".to_string());
    parent.worktree_path = Some("/tmp/worktrees/git-parent".to_string());
    db.create_session(&parent).unwrap();

    let loaded = db.get_session("git-parent").unwrap().unwrap();
    assert_eq!(loaded.base_branch.as_deref(), Some("main"));
    assert_eq!(loaded.base_commit.as_deref(), Some("abc123"));
    assert_eq!(loaded.branch.as_deref(), Some("ai/git-parent"));
    assert_eq!(
        loaded.worktree_path.as_deref(),
        Some("/tmp/worktrees/git-parent")
    );

    let child = db
        .create_subagent_session("git-parent", "reviewer", "子会话", "model-a", "test", None)
        .unwrap();
    assert_eq!(child.base_branch.as_deref(), Some("main"));
    assert_eq!(child.base_commit.as_deref(), Some("abc123"));
    assert_eq!(child.branch.as_deref(), Some("ai/git-parent"));
    assert_eq!(
        child.worktree_path.as_deref(),
        Some("/tmp/worktrees/git-parent")
    );

    db.set_session_git_binding(
        "git-parent",
        Some("ai/new"),
        Some("develop"),
        Some("def456"),
        Some("/tmp/worktrees/new"),
    )
    .unwrap();
    let updated = db.get_session("git-parent").unwrap().unwrap();
    assert_eq!(updated.branch.as_deref(), Some("ai/new"));
    assert_eq!(updated.base_branch.as_deref(), Some("develop"));
    assert_eq!(updated.base_commit.as_deref(), Some("def456"));
    assert_eq!(updated.worktree_path.as_deref(), Some("/tmp/worktrees/new"));

    db.set_session_git_binding("git-parent", None, None, None, None)
        .unwrap();
    let cleared = db.get_session("git-parent").unwrap().unwrap();
    assert!(cleared.branch.is_none());
    assert!(cleared.worktree_path.is_none());
}

#[test]
fn request_context_round_trips_on_its_own_table() {
    let db = Database::new_test().expect("in-memory db");
    db.create_session(&mk_session("s-ctx")).unwrap();
    assert!(db.get_request_context("s-ctx").unwrap().is_none());
    db.save_request_context("s-ctx", "[1]").unwrap();
    assert_eq!(
        db.get_request_context("s-ctx").unwrap().as_deref(),
        Some("[1]")
    );
    db.save_request_context("s-ctx", "[2]").unwrap();
    assert_eq!(
        db.get_request_context("s-ctx").unwrap().as_deref(),
        Some("[2]")
    );
    let settings = db.get_all_settings().unwrap();
    assert!(settings.iter().all(|s| !s.key.starts_with("request_ctx:")));
}

#[test]
fn migration_normalizes_parent_linked_primary_rows_to_subagent() {
    let conn = Connection::open_in_memory().unwrap();
    Database::configure_connection(&conn).unwrap();
    create_v1_schema(&conn);
    seed_v1_data(&conn);
    conn.execute(
        "INSERT INTO sessions (id, title, model_id, provider, config, title_source, archived, created_at, updated_at, mode, project_id, parent_session_id, agent_id, kind, task_mode, base_branch, base_commit, branch, worktree_path, linked_mcp_servers)
         VALUES ('s-mislabeled-child', 'mislabeled child', 'm', 'openai', '{}', 'auto', 0, ?1, ?1, 'chat', 'p1', 's-primary', 'reviewer', 'primary', 'auto', 'main', 'abc', 'ai/mislabeled', '/tmp/mislabeled-wt', '[\"filesystem\"]')",
        params![TEST_TS],
    )
    .unwrap();

    crate::db::migrations::init_schema(&conn).unwrap();
    let db = Database { conn };
    let primary = db.get_session("s-primary").unwrap().unwrap();
    let mislabeled = db.get_session("s-mislabeled-child").unwrap().unwrap();
    assert_eq!(mislabeled.kind, "subagent");
    assert_eq!(mislabeled.branch, primary.branch);
    assert_eq!(mislabeled.worktree_path, primary.worktree_path);
    assert_eq!(mislabeled.linked_mcp_servers, primary.linked_mcp_servers);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM session_git_bindings WHERE session_id='s-mislabeled-child'"
        ),
        0
    );
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM session_mcp_bindings WHERE session_id='s-mislabeled-child'"
        ),
        0
    );
}

#[test]
fn migration_without_kind_column_normalizes_parent_linked_rows_to_subagent() {
    let conn = Connection::open_in_memory().unwrap();
    Database::configure_connection(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE sessions (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            model_id TEXT NOT NULL,
            provider TEXT NOT NULL DEFAULT '',
            system_prompt TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            parent_session_id TEXT,
            base_branch TEXT,
            base_commit TEXT,
            branch TEXT,
            worktree_path TEXT,
            linked_mcp_servers TEXT
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, title, model_id, provider, created_at, updated_at, base_branch, base_commit, branch, worktree_path, linked_mcp_servers)
         VALUES ('legacy-parent', 'parent', 'm', 'openai', ?1, ?1, 'main', 'abc', 'ai/legacy', '/tmp/legacy', '[\"github\"]')",
        params![TEST_TS],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions (id, title, model_id, provider, created_at, updated_at, parent_session_id, base_branch, base_commit, branch, worktree_path, linked_mcp_servers)
         VALUES ('legacy-child', 'child', 'm', 'openai', ?1, ?1, 'legacy-parent', 'main', 'abc', 'ai/legacy-child', '/tmp/legacy-child', '[\"filesystem\"]')",
        params![TEST_TS],
    )
    .unwrap();

    crate::db::migrations::init_schema(&conn).unwrap();
    let db = Database { conn };
    let root = db.get_session("legacy-parent").unwrap().unwrap();
    assert_eq!(root.kind, "primary");
    assert_eq!(root.branch.as_deref(), Some("ai/legacy"));
    let child = db.get_session("legacy-child").unwrap().unwrap();
    assert_eq!(child.kind, "subagent");
    assert_eq!(child.branch.as_deref(), Some("ai/legacy"));
    assert_eq!(child.worktree_path.as_deref(), Some("/tmp/legacy"));
    assert_eq!(child.linked_mcp_servers, vec!["github".to_string()]);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM session_git_bindings WHERE session_id='legacy-child'"
        ),
        0
    );
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM session_mcp_bindings WHERE session_id='legacy-child'"
        ),
        0
    );
}
