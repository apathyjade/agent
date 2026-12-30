use std::collections::HashMap;
use std::path::PathBuf;

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::models::{
    parse_linked_mcp_servers, BoundProjectModel, Project, RuntimeVersionCache, Session,
    WorkflowRunRecord,
};
use crate::error::Result;

pub struct Database {
    pub(crate) conn: Connection,
}

impl Database {
    pub fn new() -> Result<Self> {
        Self::open_at(Self::default_db_path())
    }

    pub fn open_at(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(&db_path)?;
        Self::configure_connection(&conn)?;
        Self::init_tables(&conn)?;
        Self::migrate_tables(&conn)?;

        Ok(Self { conn })
    }

    fn configure_connection(conn: &Connection) -> Result<()> {
        conn.busy_timeout(std::time::Duration::from_millis(5000))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Ok(())
    }

    pub fn default_db_path() -> PathBuf {
        crate::paths::default_data_dir().join("agent.db")
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_test() -> Result<Self> {
        let conn = rusqlite::Connection::open_in_memory()?;
        Self::configure_connection(&conn)?;
        Self::init_tables(&conn)?;
        Self::migrate_tables(&conn)?;
        Ok(Self { conn })
    }

    fn init_tables(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "
            PRAGMA foreign_keys = OFF;

            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                path TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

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
                error TEXT,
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

            CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);
            ",
        )?;

        conn.execute_batch(
            "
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

            CREATE INDEX IF NOT EXISTS idx_clarification_session
                ON clarification_sessions(session_id, phase);

            CREATE TABLE IF NOT EXISTS session_turn_logs (
                turn_id      TEXT PRIMARY KEY,
                session_id   TEXT NOT NULL,
                status       TEXT NOT NULL,
                path         TEXT NOT NULL,
                question     TEXT NOT NULL,
                model_id     TEXT,
                persona_name TEXT,
                started_at   TEXT NOT NULL,
                finished_at  TEXT,
                total_ms     INTEGER,
                entry_count  INTEGER NOT NULL DEFAULT 0,
                entries_json TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_turn_logs_session
                ON session_turn_logs(session_id, started_at DESC);

            -- 会话当前任务表示（清单或 DAG）及最后生效模式，供刷新恢复。
            CREATE TABLE IF NOT EXISTS session_task_state (
                session_id TEXT PRIMARY KEY,
                mode       TEXT NOT NULL,
                payload    TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            -- 每次 LLM 子调用的完整原文留痕；与 8KB/512KB 上限解耦。
            CREATE TABLE IF NOT EXISTS session_llm_traces (
                id              TEXT PRIMARY KEY,
                turn_id         TEXT NOT NULL,
                session_id      TEXT NOT NULL,
                seq             INTEGER NOT NULL,
                stage           TEXT NOT NULL,
                round           INTEGER,
                model_id        TEXT,
                started_at      TEXT NOT NULL,
                elapsed_ms      INTEGER,
                request_tokens  INTEGER,
                response_tokens INTEGER,
                request_json    TEXT NOT NULL,
                response_json   TEXT NOT NULL,
                is_truncated    INTEGER NOT NULL DEFAULT 0,
                is_error        INTEGER NOT NULL DEFAULT 0,
                error           TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_llm_traces_turn
                ON session_llm_traces(turn_id, seq);
            CREATE INDEX IF NOT EXISTS idx_llm_traces_session
                ON session_llm_traces(session_id, started_at DESC);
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

            CREATE INDEX IF NOT EXISTS idx_audit_server
                ON mcp_audit_log(server_id, created_at);
            CREATE INDEX IF NOT EXISTS idx_audit_tool
                ON mcp_audit_log(tool_name, created_at);
            CREATE INDEX IF NOT EXISTS idx_audit_conv
                ON mcp_audit_log(conversation_id);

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
            ",
        )?;

        Ok(())
    }

    fn recover_sessions_old(conn: &Connection) -> Result<()> {
        let has_old = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='sessions_old'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_old == 0 {
            return Ok(());
        }

        let has_provider = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions_old') WHERE name='provider'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_provider == 0 {
            return Ok(());
        }

        let new_rows: i64 =
            conn.query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))?;
        if new_rows == 0 {
            conn.execute_batch(
                "DROP TABLE sessions;
                 ALTER TABLE sessions_old RENAME TO sessions;",
            )?;
            log::warn!("db: restored sessions from leftover sessions_old");
            return Ok(());
        }

        let has_new_provider = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='provider'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_new_provider > 0 {
            conn.execute_batch(
                "INSERT OR IGNORE INTO sessions
                     (id, title, model_id, system_prompt, created_at, updated_at, project_id,
                      title_source, archived, persona_id, config, mode, provider)
                 SELECT
                     id, title, model_id, system_prompt, created_at, updated_at, project_id,
                     title_source, archived, persona_id, config, mode, provider
                 FROM sessions_old;",
            )?;
        } else {
            conn.execute_batch(
                "INSERT OR IGNORE INTO sessions
                     (id, title, model_id, system_prompt, created_at, updated_at)
                 SELECT id, title, model_id, system_prompt, created_at, updated_at
                 FROM sessions_old;",
            )?;
        }
        conn.execute_batch("DROP TABLE sessions_old;")?;
        log::warn!("db: merged leftover sessions_old into sessions");
        Ok(())
    }

    pub fn legacy_memory_contents(&self) -> Result<Vec<String>> {
        let has_table: i32 = self.conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='memories'",
            [],
            |row| row.get(0),
        )?;
        if has_table == 0 {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .conn
            .prepare("SELECT content FROM memories ORDER BY created_at ASC, id ASC")?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn insert_legacy_memory_for_test(&self, content: &str) -> Result<()> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(1);
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY,
                content TEXT NOT NULL,
                memory_type TEXT NOT NULL DEFAULT 'fact',
                scope TEXT NOT NULL DEFAULT 'global',
                source TEXT NOT NULL DEFAULT 'manual',
                relevance REAL NOT NULL DEFAULT 1.0,
                tags TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_accessed_at TEXT NOT NULL,
                access_count INTEGER NOT NULL DEFAULT 0
            );",
        )?;
        let seq = SEQ.fetch_add(1, Ordering::SeqCst);
        let ts = format!("{seq:020}");
        self.conn.execute(
            "INSERT INTO memories (id, content, created_at, updated_at, last_accessed_at)
             VALUES (?1, ?2, ?3, ?3, ?3)",
            params![uuid::Uuid::new_v4().to_string(), content, ts],
        )?;
        Ok(())
    }

    fn migrate_tables(conn: &Connection) -> Result<()> {
        Self::recover_sessions_old(conn)?;

        let has_legacy_model = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='model'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_legacy_model > 0 {
            conn.execute_batch(
                "
                ALTER TABLE sessions RENAME TO sessions_old;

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
                FROM sessions_old;

                DROP TABLE sessions_old;
                ",
            )?;
        }

        let has_trigger_type = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('workflow_runs') WHERE name='trigger_type'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_trigger_type == 0 {
            conn.execute_batch(
                "ALTER TABLE workflow_runs ADD COLUMN trigger_type TEXT NOT NULL DEFAULT 'manual';
                 ALTER TABLE workflow_runs ADD COLUMN step_progress TEXT;",
            )?;
        }

        let has_old_table = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='sessersations'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_old_table > 0 {
            conn.execute_batch(
                "
                PRAGMA foreign_keys = OFF;

                -- Recreate messages table with session_id
                ALTER TABLE messages RENAME TO messages_old;
                CREATE TABLE messages (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    role TEXT NOT NULL,
                    content TEXT NOT NULL,
                    tool_calls TEXT,
                    tool_call_id TEXT,
                    tokens INTEGER,
                    created_at TEXT NOT NULL,
                    FOREIGN KEY (session_id) REFERENCES sessions(id)
                );
                INSERT INTO messages (id, session_id, role, content, tool_calls, tool_call_id, tokens, created_at)
                SELECT id, sessersation_id, role, content, tool_calls, tool_call_id, tokens, created_at
                FROM messages_old;
                DROP TABLE messages_old;

                -- Rename sessersations table
                ALTER TABLE sessersations RENAME TO sessions;

                PRAGMA foreign_keys = ON;
                ",
            )?;
        }

        let has_title_source = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='title_source'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_title_source == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN title_source TEXT NOT NULL DEFAULT 'manual';
                 ALTER TABLE sessions ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;",
            )?;
        }

        let has_persona_id = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='persona_id'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_persona_id == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN persona_id TEXT REFERENCES personas(id);",
            )?;
        }

        let has_config = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='config'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_config == 0 {
            conn.execute_batch("ALTER TABLE sessions ADD COLUMN config TEXT;")?;
        }

        let has_mode = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='mode'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_mode == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN mode TEXT NOT NULL DEFAULT 'chat';
                 ALTER TABLE sessions ADD COLUMN execution_status TEXT NOT NULL DEFAULT 'idle';
                 ALTER TABLE sessions ADD COLUMN active_plan_id TEXT;",
            )?;
        }

        let has_project_id = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='project_id'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_project_id == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN project_id TEXT REFERENCES projects(id);",
            )?;
        }

        let has_provider_col = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='provider'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_provider_col == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN provider TEXT NOT NULL DEFAULT '';",
            )?;
        }

        let has_parent_col = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='parent_session_id'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_parent_col == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN parent_session_id TEXT;
                 ALTER TABLE sessions ADD COLUMN agent_id TEXT;
                 ALTER TABLE sessions ADD COLUMN kind TEXT NOT NULL DEFAULT 'primary';
                 CREATE INDEX IF NOT EXISTS idx_sessions_parent ON sessions(parent_session_id);",
            )?;
        }

        let has_tool_name = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('messages') WHERE name='tool_name'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_tool_name == 0 {
            conn.execute_batch("ALTER TABLE messages ADD COLUMN tool_name TEXT;")?;
        }

        let has_task_mode = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='task_mode'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_task_mode == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN task_mode TEXT NOT NULL DEFAULT 'auto';",
            )?;
        }

        let has_subagent_brief = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='subagent_brief'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_subagent_brief == 0 {
            conn.execute_batch("ALTER TABLE sessions ADD COLUMN subagent_brief TEXT;")?;
        }

        let has_git_binding = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='base_branch'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_git_binding == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN base_branch TEXT;
                 ALTER TABLE sessions ADD COLUMN base_commit TEXT;
                 ALTER TABLE sessions ADD COLUMN branch TEXT;
                 ALTER TABLE sessions ADD COLUMN worktree_path TEXT;",
            )?;
        }

        let has_linked_mcp = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='linked_mcp_servers'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_linked_mcp == 0 {
            conn.execute_batch("ALTER TABLE sessions ADD COLUMN linked_mcp_servers TEXT;")?;
        }

        conn.execute_batch(
            "DROP INDEX IF EXISTS idx_exec_plans_session;
             DROP INDEX IF EXISTS idx_exec_steps_plan;
             DROP TABLE IF EXISTS execution_plan_steps;
             DROP TABLE IF EXISTS execution_plans;",
        )?;

        let has_execution_status = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='execution_status'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_execution_status > 0 {
            conn.execute("ALTER TABLE sessions DROP COLUMN execution_status", [])?;
        }

        let has_active_plan_id = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='active_plan_id'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_active_plan_id > 0 {
            conn.execute("ALTER TABLE sessions DROP COLUMN active_plan_id", [])?;
        }

        conn.execute_batch(
            "DROP INDEX IF EXISTS idx_intents_domain;
             DROP TABLE IF EXISTS intents;
             DROP TABLE IF EXISTS intent_domains;
             DROP TABLE IF EXISTS resource_scopes;",
        )?;

        for column in ["intent_domain_id", "intent_domain_mode"] {
            let has_column = conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name=?1",
                    params![column],
                    |row| row.get::<_, i32>(0),
                )
                .unwrap_or(0);
            if has_column > 0 {
                conn.execute(&format!("ALTER TABLE sessions DROP COLUMN {column}"), [])?;
            }
        }

        let has_intent_json = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('session_turn_logs') WHERE name='intent_json'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_intent_json > 0 {
            conn.execute("ALTER TABLE session_turn_logs DROP COLUMN intent_json", [])?;
        }

        Ok(())
    }

    pub fn insert_workflow_run(&self, run: &WorkflowRunRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO workflow_runs (id, workflow_name, status, step_results, step_progress, error, trigger_type, started_at, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![run.id, run.workflow_name, run.status, run.step_results, run.step_progress, run.error, run.trigger_type, run.started_at, run.finished_at],
        )?;
        Ok(())
    }

    pub fn update_workflow_run_status(
        &self,
        id: &str,
        status: &str,
        error: Option<&str>,
        step_results: &HashMap<String, serde_json::Value>,
        step_progress: Option<&str>,
    ) -> Result<()> {
        let step_results_str = serde_json::to_string(step_results).unwrap_or_default();
        let finished_at = if status == "running" {
            None
        } else {
            Some(chrono::Utc::now().to_rfc3339())
        };
        self.conn.execute(
            "UPDATE workflow_runs SET status = ?2, step_results = ?3, step_progress = ?4, error = ?5, finished_at = ?6 WHERE id = ?1",
            params![id, status, step_results_str, step_progress, error, finished_at],
        )?;
        Ok(())
    }

    pub fn list_workflow_runs(&self, limit: i64) -> Result<Vec<WorkflowRunRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, workflow_name, status, step_results, step_progress, error, trigger_type, started_at, finished_at
             FROM workflow_runs ORDER BY started_at DESC LIMIT ?1",
        )?;
        let runs = stmt
            .query_map(params![limit], |row| {
                Ok(WorkflowRunRecord {
                    id: row.get(0)?,
                    workflow_name: row.get(1)?,
                    status: row.get(2)?,
                    step_results: row.get(3)?,
                    step_progress: row.get(4)?,
                    error: row.get(5)?,
                    trigger_type: row.get(6)?,
                    started_at: row.get(7)?,
                    finished_at: row.get(8)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(runs)
    }

    pub fn latest_workflow_run(&self, workflow_name: &str) -> Result<Option<WorkflowRunRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, workflow_name, status, step_results, step_progress, error, trigger_type, started_at, finished_at
             FROM workflow_runs WHERE workflow_name = ?1 ORDER BY started_at DESC LIMIT 1",
        )?;
        let run = stmt
            .query_row(params![workflow_name], |row| {
                Ok(WorkflowRunRecord {
                    id: row.get(0)?,
                    workflow_name: row.get(1)?,
                    status: row.get(2)?,
                    step_results: row.get(3)?,
                    step_progress: row.get(4)?,
                    error: row.get(5)?,
                    trigger_type: row.get(6)?,
                    started_at: row.get(7)?,
                    finished_at: row.get(8)?,
                })
            })
            .optional()?;
        Ok(run)
    }

    pub fn get_workflow_run(&self, id: &str) -> Result<Option<WorkflowRunRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, workflow_name, status, step_results, step_progress, error, trigger_type, started_at, finished_at
             FROM workflow_runs WHERE id = ?1",
        )?;
        let run = stmt
            .query_row(params![id], |row| {
                Ok(WorkflowRunRecord {
                    id: row.get(0)?,
                    workflow_name: row.get(1)?,
                    status: row.get(2)?,
                    step_results: row.get(3)?,
                    step_progress: row.get(4)?,
                    error: row.get(5)?,
                    trigger_type: row.get(6)?,
                    started_at: row.get(7)?,
                    finished_at: row.get(8)?,
                })
            })
            .optional()?;
        Ok(run)
    }

    pub fn get_cached_versions(&self, rt: &str) -> Result<Vec<RuntimeVersionCache>> {
        let mut stmt = self.conn.prepare(
            "SELECT runtime_type, version, display_name, url, lts, is_stable, release_date, file_size, fetched_at
             FROM runtime_version_cache
             WHERE runtime_type = ?1
             ORDER BY version DESC",
        )?;
        let entries = stmt
            .query_map(params![rt], |row| {
                Ok(RuntimeVersionCache {
                    runtime_type: row.get(0)?,
                    version: row.get(1)?,
                    display_name: row.get(2)?,
                    url: row.get(3)?,
                    lts: row.get(4)?,
                    is_stable: row.get::<_, i32>(5)? != 0,
                    release_date: row.get(6)?,
                    file_size: row.get(7)?,
                    fetched_at: row.get(8)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(entries)
    }

    pub fn upsert_version_cache(&self, entry: &RuntimeVersionCache) -> Result<()> {
        self.conn.execute(
            "INSERT INTO runtime_version_cache (runtime_type, version, display_name, url, lts, is_stable, release_date, file_size, fetched_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(runtime_type, version) DO UPDATE SET
                display_name = excluded.display_name,
                url = excluded.url,
                lts = excluded.lts,
                is_stable = excluded.is_stable,
                release_date = excluded.release_date,
                file_size = excluded.file_size,
                fetched_at = excluded.fetched_at",
            params![
                entry.runtime_type,
                entry.version,
                entry.display_name,
                entry.url,
                entry.lts,
                entry.is_stable as i32,
                entry.release_date,
                entry.file_size,
                entry.fetched_at,
            ],
        )?;
        Ok(())
    }

    pub fn clear_version_cache(&self, rt: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM runtime_version_cache WHERE runtime_type = ?1",
            params![rt],
        )?;
        Ok(())
    }

    pub fn add_bound_project(&self, path: &str, name: &str) -> Result<BoundProjectModel> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO bound_projects (id, path, name, auto_sync, last_scan, requirements, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, NULL, NULL, ?4, ?5)",
            params![id, path, name, now, now],
        )?;
        Ok(BoundProjectModel {
            id,
            path: path.to_string(),
            name: name.to_string(),
            auto_sync: true,
            last_scan: None,
            requirements: None,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn list_bound_projects(&self) -> Result<Vec<BoundProjectModel>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path, name, auto_sync, last_scan, requirements, created_at, updated_at
             FROM bound_projects ORDER BY updated_at DESC",
        )?;
        let projects = stmt
            .query_map([], |row| {
                Ok(BoundProjectModel {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    name: row.get(2)?,
                    auto_sync: row.get::<_, i32>(3)? != 0,
                    last_scan: row.get(4)?,
                    requirements: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(projects)
    }

    pub fn remove_bound_project(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM bound_projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn get_bound_project(&self, id: &str) -> Result<Option<BoundProjectModel>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path, name, auto_sync, last_scan, requirements, created_at, updated_at
             FROM bound_projects WHERE id = ?1",
        )?;
        let project = stmt
            .query_row(params![id], |row| {
                Ok(BoundProjectModel {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    name: row.get(2)?,
                    auto_sync: row.get::<_, i32>(3)? != 0,
                    last_scan: row.get(4)?,
                    requirements: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })
            .optional()?;
        Ok(project)
    }

    pub fn update_bound_project(&self, project: &BoundProjectModel) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE bound_projects SET path = ?2, name = ?3, auto_sync = ?4, last_scan = ?5, requirements = ?6, updated_at = ?7 WHERE id = ?1",
            params![
                project.id,
                project.path,
                project.name,
                project.auto_sync as i32,
                project.last_scan,
                project.requirements,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn create_project(&self, project: &Project) -> Result<()> {
        self.conn.execute(
            "INSERT INTO projects (id, name, path, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                project.id,
                project.name,
                project.path,
                project.created_at,
                project.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, created_at, updated_at
             FROM projects ORDER BY updated_at DESC",
        )?;
        let projects = stmt
            .query_map([], |row| {
                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    path: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(projects)
    }

    pub fn get_project(&self, id: &str) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, created_at, updated_at
             FROM projects WHERE id = ?1",
        )?;
        let project = stmt
            .query_row(params![id], |row| {
                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    path: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })
            .optional()?;
        Ok(project)
    }

    pub fn delete_project(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_sessions_project_null(&self, project_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET project_id = NULL WHERE project_id = ?1",
            params![project_id],
        )?;
        Ok(())
    }

    pub fn get_sessions_by_project(&self, project_id: &str) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, project_id, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path, linked_mcp_servers
             FROM sessions WHERE project_id = ?1 ORDER BY updated_at DESC",
        )?;
        let sessions = stmt
            .query_map(params![project_id], |row| {
                Ok(Session {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    model_id: row.get(2)?,
                    provider: row.get(12)?,
                    system_prompt: row.get(3)?,
                    persona_id: row.get(4)?,
                    config: row.get(5)?,
                    title_source: row.get(6)?,
                    archived: row.get::<_, i32>(7)? != 0,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                    mode: row.get(10)?,
                    project_id: row.get(11)?,
                    parent_session_id: row.get(13)?,
                    agent_id: row.get(14)?,
                    kind: row.get(15)?,
                    task_mode: row.get(16)?,
                    subagent_brief: row.get(17)?,
                    base_branch: row.get(18)?,
                    base_commit: row.get(19)?,
                    branch: row.get(20)?,
                    worktree_path: row.get(21)?,
                    linked_mcp_servers: parse_linked_mcp_servers(row.get(22)?),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(sessions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::{Session, SessionTaskState};
    use rusqlite::Connection;

    const TEST_TS: &str = "2026-11-05T00:00:00Z";

    fn mk_session(id: &str) -> Session {
        Session {
            id: id.to_string(),
            title: format!("会话-{id}"),
            model_id: "model-a".to_string(),
            provider: "test".to_string(),
            system_prompt: None,
            persona_id: None,
            config: None,
            title_source: "manual".to_string(),
            archived: false,
            created_at: TEST_TS.to_string(),
            updated_at: TEST_TS.to_string(),
            mode: "chat".to_string(),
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

    #[test]
    fn session_task_mode_and_state_round_trip() {
        let db = Database::new_test().expect("in-memory db");
        let mut session = mk_session("s-task");
        session.task_mode = "dag".to_string();
        db.create_session(&session).expect("create session");

        let loaded = db
            .get_session("s-task")
            .expect("get session")
            .expect("session exists");
        assert_eq!(loaded.task_mode, "dag");

        db.update_session_task_mode("s-task", "todo")
            .expect("update task mode");
        let updated = db
            .get_session("s-task")
            .expect("get session")
            .expect("session exists");
        assert_eq!(updated.task_mode, "todo");

        let state = SessionTaskState {
            session_id: "s-task".to_string(),
            mode: "todo".to_string(),
            payload: r#"{"kind":"todo","todos":[]}"#.to_string(),
            updated_at: TEST_TS.to_string(),
        };
        db.upsert_session_task_state(&state).expect("upsert state");
        let loaded_state = db
            .load_session_task_state("s-task")
            .expect("load state")
            .expect("state exists");
        assert_eq!(loaded_state.mode, "todo");
        assert_eq!(loaded_state.payload, state.payload);

        db.upsert_session_task_state(&SessionTaskState {
            mode: "dag".to_string(),
            payload: r#"{"kind":"dag","nodes":[]}"#.to_string(),
            ..state
        })
        .expect("overwrite state");
        let overwritten = db
            .load_session_task_state("s-task")
            .expect("load state")
            .expect("state exists");
        assert_eq!(overwritten.mode, "dag");
    }

    #[test]
    fn session_provider_column_round_trips() {
        let db = Database::new_test().expect("in-memory db");
        let mut session = mk_session("s-provider");
        session.provider = "anthropic".to_string();
        db.create_session(&session).expect("create session");

        db.update_session_model("s-provider", "openai", "gpt-x")
            .expect("update model");

        let loaded = db
            .get_session("s-provider")
            .expect("read session")
            .expect("session exists");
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
            .expect("drop legacy table");
        assert!(db
            .legacy_memory_contents()
            .expect("read legacy memories")
            .is_empty());
    }

    #[test]
    fn legacy_memory_contents_reads_rows_in_ascending_order() {
        let db = Database::new_test().expect("in-memory db");
        db.insert_legacy_memory_for_test("第一条").expect("insert");
        db.insert_legacy_memory_for_test("第二条").expect("insert");
        let contents = db.legacy_memory_contents().expect("read legacy memories");
        assert_eq!(contents, vec!["第一条".to_string(), "第二条".to_string()]);
    }

    #[test]
    fn open_at_enables_wal_and_busy_timeout() {
        let db_path = std::env::temp_dir().join(format!("agent-wal-{}.db", uuid::Uuid::new_v4()));
        let db = Database::open_at(db_path.clone()).expect("open db");
        let journal: String = db
            .conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("read journal_mode");
        assert_eq!(journal.to_lowercase(), "wal");
        let busy_timeout: i64 = db
            .conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .expect("read busy_timeout");
        assert_eq!(busy_timeout, 5000);

        db.conn
            .execute_batch("BEGIN IMMEDIATE")
            .expect("begin write transaction");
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
        db.conn.execute_batch("COMMIT").expect("commit");
        let other = writer.join().expect("writer thread");
        let value: String = other
            .conn
            .query_row("SELECT value FROM settings WHERE key = 'k'", [], |row| {
                row.get(0)
            })
            .expect("written value");
        assert_eq!(value, "v");

        drop(other);
        drop(db);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db_path.display()));
        }
    }

    #[test]
    fn migration_drops_legacy_intent_tables_and_columns_idempotently() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        conn.execute_batch(
            "ALTER TABLE sessions ADD COLUMN intent_domain_id TEXT;
             ALTER TABLE sessions ADD COLUMN intent_domain_mode TEXT NOT NULL DEFAULT 'none';
             ALTER TABLE session_turn_logs ADD COLUMN intent_json TEXT;
             CREATE TABLE intent_domains (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL UNIQUE,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE TABLE intents (
                 id TEXT PRIMARY KEY,
                 domain_id TEXT NOT NULL,
                 name TEXT NOT NULL,
                 sort_order INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX idx_intents_domain ON intents(domain_id, sort_order);
             CREATE TABLE resource_scopes (
                 owner_kind TEXT NOT NULL,
                 owner_id TEXT NOT NULL,
                 scope_json TEXT NOT NULL,
                 updated_at TEXT NOT NULL,
                 PRIMARY KEY (owner_kind, owner_id)
             );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at, intent_domain_id, intent_domain_mode)
             VALUES ('legacy-session', '旧会话', 'model-a', ?1, ?1, 'domain-a', 'pinned')",
            params![TEST_TS],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO session_turn_logs (turn_id, session_id, status, path, question, started_at, entry_count, entries_json, intent_json)
             VALUES ('t1', 'legacy-session', 'completed', 'fast', '你好', ?1, 0, '[]', '{\"source\":\"llm\"}')",
            params![TEST_TS],
        )
        .unwrap();

        Database::migrate_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();

        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'
                 AND name IN ('intents', 'intent_domains', 'resource_scopes')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0, "意图相关的三张表必须被删除");

        let session_columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions')
                 WHERE name IN ('intent_domain_id', 'intent_domain_mode')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(session_columns, 0, "sessions 的意图两列必须被删除");

        let turn_columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('session_turn_logs')
                 WHERE name = 'intent_json'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(turn_columns, 0, "session_turn_logs.intent_json 必须被删除");

        let legacy_session: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 'legacy-session'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy_session, 1, "旧会话必须保留");
    }

    #[test]
    fn fresh_database_has_no_legacy_intent_schema() {
        let db = Database::new_test().unwrap();
        let tables: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'
                 AND name IN ('intents', 'intent_domains', 'resource_scopes')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
        let session_columns: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions')
                 WHERE name IN ('intent_domain_id', 'intent_domain_mode')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(session_columns, 0);
        let turn_columns: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('session_turn_logs')
                 WHERE name = 'intent_json'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(turn_columns, 0);
    }

    #[test]
    fn migrates_sessions_parent_child_columns_idempotently() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params!["legacy-session", "旧会话", "model-a", TEST_TS],
        )
        .unwrap();

        Database::migrate_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();

        let columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions')
                 WHERE name IN ('parent_session_id', 'agent_id', 'kind')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(columns, 3, "升级后 sessions 必须存在父子关系三列");

        let (parent, agent, kind): (Option<String>, Option<String>, String) = conn
            .query_row(
                "SELECT parent_session_id, agent_id, kind FROM sessions WHERE id = 'legacy-session'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert!(parent.is_none(), "旧会话必须没有父会话");
        assert!(agent.is_none(), "旧会话必须没有 agent 归属");
        assert_eq!(kind, "primary", "旧会话必须回落为主会话");

        let index: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type='index' AND name='idx_sessions_parent'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(index, 1, "必须建立父会话索引");
    }

    #[test]
    fn subagent_session_round_trips_parent_and_lists_children() {
        let db = Database::new_test().expect("in-memory db");
        db.create_session(&mk_session("parent"))
            .expect("create parent");

        let child = db
            .create_subagent_session("parent", "reviewer", "审查改动", "model-a", "test", None)
            .expect("create child");
        assert_eq!(child.parent_session_id.as_deref(), Some("parent"));
        assert_eq!(child.agent_id.as_deref(), Some("reviewer"));
        assert_eq!(child.kind, "subagent");

        let children = db.child_sessions("parent").expect("list children");
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].id, child.id);
        assert!(db
            .child_sessions(&child.id)
            .expect("no grandchildren")
            .is_empty());
    }

    #[test]
    fn subagent_brief_round_trips() {
        let db = Database::new_test().expect("in-memory db");
        db.create_session(&mk_session("parent"))
            .expect("create parent");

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
            .expect("create child");
        assert_eq!(child.subagent_brief.as_deref(), Some(brief));

        let updated =
            r#"{"goal":"新目标","constraints":[],"deliverable":null,"source_intent_id":null}"#;
        db.update_subagent_brief(&child.id, Some(updated))
            .expect("update brief");
        let loaded = db.get_session(&child.id).expect("get").expect("exists");
        assert_eq!(loaded.subagent_brief.as_deref(), Some(updated));
        let children = db.child_sessions("parent").expect("list children");
        assert_eq!(children[0].subagent_brief.as_deref(), Some(updated));
    }

    #[test]
    fn migrates_sessions_subagent_brief_column_idempotently() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();
        let columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='subagent_brief'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(columns, 1, "升级后 sessions 必须存在 subagent_brief 列");
    }

    #[test]
    fn session_git_binding_round_trips_and_child_inherits() {
        let db = Database::new_test().expect("in-memory db");
        let mut parent = mk_session("git-parent");
        parent.base_branch = Some("main".to_string());
        parent.base_commit = Some("abc123".to_string());
        parent.branch = Some("ai/git-parent".to_string());
        parent.worktree_path = Some("/tmp/worktrees/git-parent".to_string());
        db.create_session(&parent).expect("create parent");

        let loaded = db
            .get_session("git-parent")
            .expect("get session")
            .expect("session exists");
        assert_eq!(loaded.base_branch.as_deref(), Some("main"));
        assert_eq!(loaded.base_commit.as_deref(), Some("abc123"));
        assert_eq!(loaded.branch.as_deref(), Some("ai/git-parent"));
        assert_eq!(
            loaded.worktree_path.as_deref(),
            Some("/tmp/worktrees/git-parent")
        );

        let child = db
            .create_subagent_session("git-parent", "reviewer", "子会话", "model-a", "test", None)
            .expect("create child");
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
        .expect("set binding");
        let updated = db
            .get_session("git-parent")
            .expect("get session")
            .expect("session exists");
        assert_eq!(updated.branch.as_deref(), Some("ai/new"));
        assert_eq!(updated.base_branch.as_deref(), Some("develop"));
        assert_eq!(updated.base_commit.as_deref(), Some("def456"));
        assert_eq!(updated.worktree_path.as_deref(), Some("/tmp/worktrees/new"));
    }

    #[test]
    fn migrates_sessions_git_binding_columns_from_old_schema() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at, task_mode)
             VALUES ('legacy-git', '旧会话', 'gpt-x', ?1, ?1, 'auto')",
            params![TEST_TS],
        )
        .unwrap();
        Database::migrate_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();

        let columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name IN ('base_branch', 'base_commit', 'branch', 'worktree_path')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(columns, 4, "升级后 sessions 必须存在 4 个 Git 绑定列");

        let db = Database { conn };
        let loaded = db
            .get_session("legacy-git")
            .expect("get session")
            .expect("session exists");
        assert!(loaded.base_branch.is_none());
        assert!(loaded.base_commit.is_none());
        assert!(loaded.branch.is_none());
        assert!(loaded.worktree_path.is_none());
    }

    #[test]
    fn leftover_sessions_old_is_restored_when_sessions_empty() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at, provider)
             VALUES ('kept', '旧会话', 'gpt-x', ?1, ?1, 'openai')",
            params![TEST_TS],
        )
        .unwrap();

        conn.execute_batch(
            "ALTER TABLE sessions RENAME TO sessions_old;
             CREATE TABLE sessions (
                 id TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 model_id TEXT NOT NULL,
                 system_prompt TEXT,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );",
        )
        .unwrap();

        Database::migrate_tables(&conn).expect("迁移必须能从 sessions_old 恢复");
        Database::migrate_tables(&conn).expect("恢复后再次迁移必须幂等");

        let (title, provider): (String, String) = conn
            .query_row(
                "SELECT title, provider FROM sessions WHERE id='kept'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(title, "旧会话");
        assert_eq!(provider, "openai");
        let leftover: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='sessions_old'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(leftover, 0, "恢复后不能残留 sessions_old");
    }

    #[test]
    fn leftover_sessions_old_merges_when_sessions_has_rows() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at, provider)
             VALUES ('old-row', '旧行', 'gpt-x', ?1, ?1, 'openai')",
            params![TEST_TS],
        )
        .unwrap();

        conn.execute("ALTER TABLE sessions RENAME TO sessions_old", [])
            .unwrap();
        Database::init_tables(&conn).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at)
             VALUES ('new-row', '新行', 'gpt-y', ?1, ?1)",
            params![TEST_TS],
        )
        .unwrap();

        Database::migrate_tables(&conn).expect("合并残留表不能失败");

        let ids: Vec<String> = conn
            .prepare("SELECT id FROM sessions ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(ids, vec!["new-row".to_string(), "old-row".to_string()]);
    }

    #[test]
    fn migration_drops_execution_plan_storage_and_legacy_session_columns() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        conn.execute_batch(
            "ALTER TABLE sessions ADD COLUMN mode TEXT NOT NULL DEFAULT 'chat';
             ALTER TABLE sessions ADD COLUMN execution_status TEXT NOT NULL DEFAULT 'idle';
             ALTER TABLE sessions ADD COLUMN active_plan_id TEXT;
             CREATE TABLE execution_plans (
                 id TEXT PRIMARY KEY,
                 session_id TEXT NOT NULL,
                 source TEXT NOT NULL,
                 goal TEXT,
                 plan_json TEXT NOT NULL,
                 status TEXT NOT NULL DEFAULT 'pending',
                 created_at TEXT NOT NULL,
                 finished_at TEXT
             );
             CREATE TABLE execution_plan_steps (
                 id TEXT PRIMARY KEY,
                 plan_id TEXT NOT NULL,
                 step_index INTEGER NOT NULL,
                 label TEXT NOT NULL,
                 step_type TEXT NOT NULL,
                 status TEXT NOT NULL DEFAULT 'pending',
                 result_json TEXT,
                 error TEXT,
                 started_at TEXT,
                 duration_ms INTEGER
             );
             CREATE INDEX idx_exec_plans_session ON execution_plans(session_id);
             CREATE INDEX idx_exec_steps_plan ON execution_plan_steps(plan_id);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at, execution_status, active_plan_id)
             VALUES ('s-legacy', '旧会话', 'model-a', ?1, ?1, '{\"type\":\"running\"}', 'plan-1')",
            params![TEST_TS],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages (id, session_id, role, content, created_at)
             VALUES ('m-1', 's-legacy', 'user', '你好', ?1)",
            params![TEST_TS],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO execution_plans (id, session_id, source, goal, plan_json, status, created_at)
             VALUES ('plan-1', 's-legacy', 'model', '目标', '[]', 'running', ?1)",
            params![TEST_TS],
        )
        .unwrap();

        Database::migrate_tables(&conn).unwrap();
        Database::migrate_tables(&conn).unwrap();

        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'
                 AND name IN ('execution_plans', 'execution_plan_steps')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0, "计划两张表必须被迁移删除");
        let columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions')
                 WHERE name IN ('execution_status', 'active_plan_id')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(columns, 0, "sessions 的计划两列必须被迁移删除");
        let legacy_session: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 's-legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy_session, 1, "旧会话必须保留");
        let legacy_message: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE id = 'm-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy_message, 1, "旧消息必须保留");
        let mode: String = conn
            .query_row(
                "SELECT mode FROM sessions WHERE id = 's-legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(mode, "chat", "迁移必须保留 sessions.mode");
    }
}
