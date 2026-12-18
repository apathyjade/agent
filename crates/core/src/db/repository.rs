//! 数据库连接、表结构与迁移，以及项目、绑定项目、运行时版本缓存和工作流运行记录的读写。
//!
//! 会话、记忆、人格与意图相关的 `impl Database` 分别位于
//! `session_repo`、`memory_repo`、`persona_repo` 与 `intent_repo`；
//! 调用方统一通过 [`Database`] 使用，无需感知文件划分。

use std::collections::HashMap;
use std::path::PathBuf;

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::models::{
    normalize_intent_domain_mode, BoundProjectModel, Project, RuntimeVersionCache, Session,
    WorkflowRunRecord,
};
use crate::error::Result;

/// SQLite 连接持有者，所有持久化操作的入口。
///
/// 连接由上层以 `Arc<Mutex<Database>>` 共享，因此这里的方法都只借用 `&self`：
/// 单条语句依赖 SQLite 自身的串行化，需要多语句原子性的方法在内部显式开事务。
pub struct Database {
    pub(crate) conn: Connection,
}

impl Database {
    /// 打开（必要时创建）磁盘上的数据库文件，并保证表结构与迁移就绪。
    ///
    /// 副作用：创建父目录、建表、执行迁移。`migrate_tables` 的每一步都可重复执行，
    /// 因此重复调用是安全的。
    pub fn new() -> Result<Self> {
        Self::open_at(Self::default_db_path())
    }

    /// 打开指定路径的数据库文件，并保证表结构与迁移就绪。
    ///
    /// 与 [`Database::new`] 的唯一区别是路径由调用方注入，供 daemon 的
    /// `--data-dir` 与隔离测试使用。
    pub fn open_at(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(&db_path)?;
        Self::init_tables(&conn)?;
        Self::migrate_tables(&conn)?;

        Ok(Self { conn })
    }

    /// 数据库文件的固定位置：`<系统数据目录>/agent/agent.db`。
    /// 取不到系统数据目录时退化为当前目录，便于受限环境下启动。
    pub fn default_db_path() -> PathBuf {
        let mut path = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        path.push("agent");
        path.push("agent.db");
        path
    }

    /// 创建一个仅存在于内存中的测试数据库，表结构与迁移与真实库一致。
    /// 只在测试构建中可用（本 crate 单测或下游 crate 开启 `test-util` 特性时），
    /// 测试之间互不共享数据。
    #[cfg(any(test, feature = "test-util"))]
    pub fn new_test() -> Result<Self> {
        let conn = rusqlite::Connection::open_in_memory()?;
        Self::init_tables(&conn)?;
        Self::migrate_tables(&conn)?;
        Ok(Self { conn })
    }

    /// 建立全部表、索引、FTS5 虚表与触发器（均带 `IF NOT EXISTS`，可重复执行）。
    ///
    /// 注意：这里刻意保持 `PRAGMA foreign_keys = OFF`，级联删除由各仓储方法显式处理。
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

            CREATE TABLE IF NOT EXISTS memories (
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
            );

            CREATE INDEX IF NOT EXISTS idx_memories_type ON memories(memory_type);
            CREATE INDEX IF NOT EXISTS idx_memories_scope ON memories(scope);
            CREATE INDEX IF NOT EXISTS idx_memories_relevance ON memories(relevance DESC);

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

            CREATE TABLE IF NOT EXISTS persona_memories (
                persona_id TEXT NOT NULL REFERENCES personas(id) ON DELETE CASCADE,
                memory_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
                PRIMARY KEY (persona_id, memory_id)
            );

            CREATE TABLE IF NOT EXISTS persona_projects (
                persona_id TEXT NOT NULL REFERENCES personas(id) ON DELETE CASCADE,
                project_path TEXT NOT NULL,
                auto_select INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (persona_id, project_path)
            );

            CREATE TABLE IF NOT EXISTS intent_domains (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                description TEXT NOT NULL DEFAULT '',
                is_active INTEGER NOT NULL DEFAULT 0,
                source TEXT NOT NULL DEFAULT 'user',
                version INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS intents (
                id TEXT PRIMARY KEY,
                domain_id TEXT NOT NULL REFERENCES intent_domains(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                examples TEXT NOT NULL DEFAULT '[]',
                workflow TEXT NOT NULL DEFAULT '',
                allowed_tools TEXT NOT NULL DEFAULT '[]',
                default_agent TEXT NOT NULL DEFAULT '',
                scope TEXT NOT NULL DEFAULT 'global',
                enabled INTEGER NOT NULL DEFAULT 1,
                version INTEGER NOT NULL DEFAULT 1,
                confidence_threshold REAL NOT NULL DEFAULT 0.7,
                fallback_intent TEXT NOT NULL DEFAULT '',
                path TEXT NOT NULL DEFAULT 'fast',
                auto_escalate INTEGER NOT NULL DEFAULT 0,
                system_prompt_appendix TEXT NOT NULL DEFAULT '',
                model_id TEXT NOT NULL DEFAULT '',
                max_iterations INTEGER,
                role_config TEXT NOT NULL DEFAULT '',
                tool_permissions TEXT NOT NULL DEFAULT '{}',
                default_subagent TEXT NOT NULL DEFAULT '',
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(domain_id, name)
            );

            CREATE INDEX IF NOT EXISTS idx_intents_domain ON intents(domain_id, sort_order);

            CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);
            ",
        )?;

        // 记忆全文检索用的 FTS5 虚表（索引 content 与 tags 两列）。
        // 采用 external content 模式：这里只存索引，正文仍在 memories 表中。
        // unicode61 分词器同时支持英文与中日韩文字。
        conn.execute_batch(
            "
            CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
                content, tags,
                content='memories',
                content_rowid='rowid',
                tokenize='unicode61'
            );

            CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
                INSERT INTO memories_fts(rowid, content, tags)
                VALUES (new.rowid, new.content, new.tags);
            END;

            CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
                INSERT INTO memories_fts(memories_fts, rowid, content, tags)
                VALUES ('delete', old.rowid, old.content, old.tags);
            END;

            CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN
                INSERT INTO memories_fts(memories_fts, rowid, content, tags)
                VALUES ('delete', old.rowid, old.content, old.tags);
                INSERT INTO memories_fts(rowid, content, tags)
                VALUES (new.rowid, new.content, new.tags);
            END;
            ",
        )?;

        // 会话摘要表，用于对话生命周期管理（压缩历史消息）。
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

            CREATE TABLE IF NOT EXISTS resource_scopes (
                owner_kind TEXT NOT NULL,
                owner_id   TEXT NOT NULL,
                scope_json TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (owner_kind, owner_id)
            );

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
                entries_json TEXT NOT NULL,
                intent_json  TEXT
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
            ",
        )?;

        Ok(())
    }

    /// 清理 v1 重建失败留下的 `sessions_old` 残留表。
    ///
    /// - `sessions` 为空：直接丢弃空壳并把旧表改名回来（原结构、原数据）。
    /// - `sessions` 已有新数据：按列名把旧表里缺失的行补进来，再删旧表。
    ///
    /// 旧表若不含 `provider` 列（v14 之前的结构），说明不是本次中断留下的，
    /// 保留给后续迁移处理。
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

        let new_rows: i64 = conn.query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))?;
        if new_rows == 0 {
            conn.execute_batch(
                "DROP TABLE sessions;
                 ALTER TABLE sessions_old RENAME TO sessions;",
            )?;
            log::warn!("db: restored sessions from leftover sessions_old");
            return Ok(());
        }

        // `provider` 是最后新增的列：主表若有它，其余列必然齐全。
        // 主表缺 provider 说明还停留在重建后的空壳阶段，只能按核心列合并。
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
                      title_source, archived, persona_id, config, mode,
                      intent_domain_id, intent_domain_mode, provider)
                 SELECT
                     id, title, model_id, system_prompt, created_at, updated_at, project_id,
                     title_source, archived, persona_id, config, mode,
                     intent_domain_id, intent_domain_mode, provider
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

    /// 按版本逐项补齐历史库缺失的列与表，并在需要时重建 FTS 索引。
    ///
    /// 每一步都先探测目标列/表是否存在，因此对已是最新结构的库是空操作。
    /// 迁移失败时错误向上传播，不会继续执行后续步骤。
    fn migrate_tables(conn: &Connection) -> Result<()> {
        // 修复历史中断：v1 重建若在 INSERT 阶段失败，真实数据会留在
        // `sessions_old`，而 `sessions` 只剩空壳；之后每次启动都会卡在
        // 重命名上。先把残留表并回主表。
        Self::recover_sessions_old(conn)?;

        // 迁移 v1：把远古库的 `model` 列改名为 `model_id`。
        // 不能用「有 provider 列」判断旧结构——v14 之后 sessions 本来就带
        // provider，否则每次启动都会误触发重建。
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

        // 迁移 v3：为 workflow_runs 增加 trigger_type 与 step_progress 列。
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

        // 迁移 v4：把 sessersations 改名为 sessions、sessersation_id 改名为 session_id。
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

        // 迁移 v6：为 sessions 增加 title_source 与 archived 列。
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

        // 迁移 v7：为 sessions 增加 persona_id 列。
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

        // 迁移 v8：为 sessions 增加 config 列。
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

        // 迁移 v9：为 sessions 增加 mode、execution_status 与 active_plan_id 列。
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

        // 迁移 v10：为 sessions 增加 project_id 列。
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

        // 迁移 v11：为 sessions 增加会话级意图领域状态。
        // `intent_domain_id` 是会话绑定的领域（硬过滤来源，不是排序先验）；
        // `intent_domain_mode` 的合法值为 "pinned" 或 "none"。迁移默认值用
        // "none"：没有领域的历史会话退化为普通聊天；显式存过 "auto" 的历史行
        // 在读取时归一化为 "pinned"。
        let has_intent_domain_id = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name='intent_domain_id'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_intent_domain_id == 0 {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN intent_domain_id TEXT;
                 ALTER TABLE sessions ADD COLUMN intent_domain_mode TEXT NOT NULL DEFAULT 'none';",
            )?;
        }

        // 迁移 v14：为 sessions 增加 provider 列（凭证与模型解耦后按 provider 选择）。
        // 旧行留空串，运行时按模型缓存推断。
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

        // 迁移 v15：为 sessions 增加父子关系与 agent 归属。
        // 旧行保持主会话语义（kind='primary'、parent_session_id 为 NULL），
        // 因此升级不改变既有会话的可读性与归属。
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

        // 迁移 v12：为 messages 增加工具名，避免历史里的工具结果只能叫 "tool"。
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

        // 迁移 v13：为 session_turn_logs 增加本回合意图路由结果。
        // 旧库的历史回合补 NULL，表示没有记录过意图绑定。
        let has_intent_json = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('session_turn_logs') WHERE name='intent_json'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_intent_json == 0 {
            conn.execute_batch("ALTER TABLE session_turn_logs ADD COLUMN intent_json TEXT;")?;
        }

        // 迁移 v14：为 intents 增加角色配置 JSON。
        // 旧库补空串，读取时解析为空配置并按旧列回落，不丢既有语义。
        let has_role_config = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('intents') WHERE name='role_config'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);

        if has_role_config == 0 {
            conn.execute_batch("ALTER TABLE intents ADD COLUMN role_config TEXT NOT NULL DEFAULT '';")?;
        }

        // 迁移 v15：为 sessions 增加任务模式；旧会话一律按 auto 处理。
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

        // 迁移 v16：为 sessions 增加子代理意图简报列；旧会话一律为 NULL。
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

        // 迁移 v17：为 sessions 增加会话 Git 绑定列；旧会话一律为 NULL。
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

        // 迁移 v18：删除执行计划存储，并移除 sessions 上已废弃的两列。
        // 旧库可能仍有这些表与列，按存在性判断，重复执行是空操作。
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

        // 迁移 v19：intents 增加工具三态权限与默认执行子代理列。
        // 旧 allowed_tools 非空时转换为全部 Allow 的三态表；损坏 JSON 跳过。
        let has_tool_permissions = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('intents') WHERE name='tool_permissions'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap_or(0);
        if has_tool_permissions == 0 {
            conn.execute_batch(
                "ALTER TABLE intents ADD COLUMN tool_permissions TEXT NOT NULL DEFAULT '{}';
                 ALTER TABLE intents ADD COLUMN default_subagent TEXT NOT NULL DEFAULT '';",
            )?;
            let legacy_rows = {
                let mut stmt = conn.prepare("SELECT id, allowed_tools FROM intents")?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                rows
            };
            for (id, raw) in legacy_rows {
                let trimmed = raw.trim();
                if trimmed.is_empty() || trimmed == "[]" {
                    continue;
                }
                let Ok(tools) = serde_json::from_str::<Vec<String>>(trimmed) else {
                    continue;
                };
                if tools.is_empty() {
                    continue;
                }
                let permissions: std::collections::BTreeMap<
                    String,
                    crate::db::models::ToolPermission,
                > = tools
                    .into_iter()
                    .map(|tool| (tool, crate::db::models::ToolPermission::Allow))
                    .collect();
                conn.execute(
                    "UPDATE intents SET tool_permissions = ?1 WHERE id = ?2",
                    params![serde_json::to_string(&permissions)?, id],
                )?;
            }
        }

        // 迁移 v5：为尚未建立索引的历史记忆重建 FTS5 索引。
        // FTS 表刚在 init_tables 中创建（或上次运行就已存在），
        // 因此这里只需判断“memories 有数据而 FTS 索引为空”的情况。
        let mem_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM memories", [], |row| row.get(0))
            .unwrap_or(0);
        if mem_count > 0 {
            let fts_count: i32 = conn
                .query_row("SELECT COUNT(*) FROM memories_fts", [], |row| row.get(0))
                .unwrap_or(0);
            if fts_count == 0 {
                conn.execute_batch("INSERT INTO memories_fts(memories_fts) VALUES('rebuild');")?;
            }
        }

        Ok(())
    }

    // ── 工作流运行记录 ──

    /// 插入一条工作流运行记录；不做去重，`id` 冲突会返回数据库错误。
    pub fn insert_workflow_run(&self, run: &WorkflowRunRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO workflow_runs (id, workflow_name, status, step_results, step_progress, error, trigger_type, started_at, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![run.id, run.workflow_name, run.status, run.step_results, run.step_progress, run.error, run.trigger_type, run.started_at, run.finished_at],
        )?;
        Ok(())
    }

    /// 更新运行状态、步骤结果与错误信息。
    ///
    /// `step_results` 会被序列化为 JSON，序列化失败时写入空字符串而不是报错。
    /// `status == "running"` 时 `finished_at` 置 NULL，否则写入当前时间，
    /// 因此同一方法既能表示“开始”也能表示“结束”。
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

    /// 按 `started_at` 倒序列出最近的运行记录，`limit` 为硬上限。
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

    /// 按 id 取运行记录；不存在时返回 `None`（不报错）。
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

    // ── 运行时版本缓存 ──

    /// 取某运行时类型的全部缓存版本，按 `version` 字符串倒序（字典序，不做语义化版本比较）。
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

    /// 以 (`runtime_type`, `version`) 为键写入或覆盖缓存条目；自增的 `id` 列不参与。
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

    /// 清空某运行时类型的版本缓存；返回后该类型没有任何缓存条目。
    pub fn clear_version_cache(&self, rt: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM runtime_version_cache WHERE runtime_type = ?1",
            params![rt],
        )?;
        Ok(())
    }

    // ── 绑定项目 ──

    /// 绑定一个本地项目目录并返回新记录。
    ///
    /// `path` 在库中唯一，重复绑定会返回数据库错误；新记录默认 `auto_sync = true`，
    /// `last_scan` 与 `requirements` 为 NULL。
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

    /// 列出全部绑定项目，按 `updated_at` 倒序。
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

    /// 解除绑定；记录不存在时静默成功。
    pub fn remove_bound_project(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM bound_projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// 按 id 取绑定项目；不存在返回 `None`。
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

    /// 覆盖除 `id`/`created_at` 外的字段，并把 `updated_at` 刷新为当前时间。
    /// 记录不存在时静默成功（不报错）。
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

    // ── 项目增删改查 ──

    /// 插入项目记录；`id` 冲突会返回数据库错误。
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

    /// 列出全部项目，按 `updated_at` 倒序。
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

    /// 按 id 取项目；不存在返回 `None`。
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

    /// 删除项目记录。不会级联处理会话，调用方应先执行 [`Self::set_sessions_project_null`]。
    pub fn delete_project(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// 把归属该项目的会话的 `project_id` 置 NULL（外键关闭，必须显式解绑）。
    pub fn set_sessions_project_null(&self, project_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET project_id = NULL WHERE project_id = ?1",
            params![project_id],
        )?;
        Ok(())
    }

    /// 取归属某项目的会话，按 `updated_at` 倒序。
    pub fn get_sessions_by_project(&self, project_id: &str) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, project_id, intent_domain_id, intent_domain_mode, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path
             FROM sessions WHERE project_id = ?1 ORDER BY updated_at DESC",
        )?;
        let sessions = stmt
            .query_map(params![project_id], |row| {
                let intent_domain_id: Option<String> = row.get(12)?;
                let stored_mode: String = row.get(13)?;
                Ok(Session {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    model_id: row.get(2)?,
                    provider: row.get(14)?,
                    system_prompt: row.get(3)?,
                    persona_id: row.get(4)?,
                    config: row.get(5)?,
                    title_source: row.get(6)?,
                    archived: row.get::<_, i32>(7)? != 0,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                    mode: row.get(10)?,
                    project_id: row.get(11)?,
                    intent_domain_mode: normalize_intent_domain_mode(
                        intent_domain_id.as_deref(),
                        &stored_mode,
                    ),
                    intent_domain_id,
                    parent_session_id: row.get(15)?,
                    agent_id: row.get(16)?,
                    kind: row.get(17)?,
                    task_mode: row.get(18)?,
                    subagent_brief: row.get(19)?,
                    base_branch: row.get(20)?,
                    base_commit: row.get(21)?,
                    branch: row.get(22)?,
                    worktree_path: row.get(23)?,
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
            intent_domain_id: None,
            intent_domain_mode: "none".to_string(),
            parent_session_id: None,
            agent_id: None,
            kind: "primary".to_string(),
            task_mode: "auto".to_string(),
            subagent_brief: None,
            base_branch: None,
            base_commit: None,
            branch: None,
            worktree_path: None,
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

    /// 插入一个领域和一个启用意图，并把该领域设为活跃领域
    /// （即新会话的默认领域）。
    fn seed_active_domain(db: &Database, domain_id: &str) {
        db.conn
            .execute(
                "INSERT INTO intent_domains (id, name, is_active, source, version, created_at, updated_at)
                 VALUES (?1, ?2, 0, 'user', 1, ?3, ?3)",
                params![domain_id, format!("领域-{domain_id}"), TEST_TS],
            )
            .unwrap();
        db.conn
            .execute(
                "INSERT INTO intents (id, domain_id, name, enabled, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 1, ?4, ?4)",
                params![format!("intent-{domain_id}"), domain_id, "意图", TEST_TS],
            )
            .unwrap();
        db.set_active_intent_domain(domain_id).unwrap();
    }

    #[test]
    fn migrating_old_sessions_table_adds_intent_domain_columns_with_defaults() {
        let conn = Connection::open_in_memory().unwrap();
        // init_tables 对应 v11 之前的表结构；迁移一个已有数据的库
        // 不能丢数据，也不能在既有行上报错。
        Database::init_tables(&conn).unwrap();
        conn.execute(
            "INSERT INTO sessions (id, title, model_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params!["legacy-session", "旧会话", "model-a", TEST_TS],
        )
        .unwrap();

        Database::migrate_tables(&conn).unwrap();
        // v11 迁移有存在性判断，因此第二次执行必须是空操作。
        Database::migrate_tables(&conn).unwrap();

        let columns: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions')
                 WHERE name IN ('intent_domain_id', 'intent_domain_mode')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(columns, 2, "升级后 sessions 必须存在领域两列");

        let (domain, mode): (Option<String>, String) = conn
            .query_row(
                "SELECT intent_domain_id, intent_domain_mode FROM sessions WHERE id = 'legacy-session'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert!(
            domain.is_none(),
            "既有会话的 intent_domain_id 必须默认为 NULL"
        );
        assert_eq!(
            mode, "none",
            "既有会话的 intent_domain_mode 必须默认为 none"
        );
    }

    #[test]
    fn migrates_legacy_allowed_tools_into_tool_permissions() {
        let db = Database::new_test().unwrap();
        db.conn
            .execute_batch(
                "ALTER TABLE intents DROP COLUMN tool_permissions;
                 ALTER TABLE intents DROP COLUMN default_subagent;",
            )
            .unwrap();
        db.conn
            .execute_batch(
                "INSERT INTO intent_domains (id, name, created_at, updated_at)
                 VALUES ('legacy-domain', '旧领域', 't0', 't0');
                 INSERT INTO intents (id, domain_id, name, allowed_tools, created_at, updated_at)
                 VALUES ('legacy-a', 'legacy-domain', '甲', '[\"read\",\"grep\"]', 't0', 't0');
                 INSERT INTO intents (id, domain_id, name, allowed_tools, created_at, updated_at)
                 VALUES ('legacy-b', 'legacy-domain', '乙', '[]', 't0', 't0');
                 INSERT INTO intents (id, domain_id, name, allowed_tools, created_at, updated_at)
                 VALUES ('legacy-c', 'legacy-domain', '丙', 'not-json', 't0', 't0');",
            )
            .unwrap();

        Database::migrate_tables(&db.conn).unwrap();
        Database::migrate_tables(&db.conn).unwrap();

        let a = db.get_intent("legacy-a").unwrap().unwrap();
        assert_eq!(a.tool_permissions.len(), 2);
        assert_eq!(
            a.tool_permissions.get("read"),
            Some(&crate::db::models::ToolPermission::Allow)
        );
        assert_eq!(
            a.tool_permissions.get("grep"),
            Some(&crate::db::models::ToolPermission::Allow)
        );
        assert!(a.default_subagent.is_none());

        let b = db.get_intent("legacy-b").unwrap().unwrap();
        assert!(b.tool_permissions.is_empty());
        assert!(b.default_subagent.is_none());

        let c = db.get_intent("legacy-c").unwrap().unwrap();
        assert!(c.tool_permissions.is_empty());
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
        // 与既有迁移一致：第二次执行必须是空操作。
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
        db.create_session(&mk_session("parent")).expect("create parent");

        let child = db
            .create_subagent_session("parent", "reviewer", "审查改动", "model-a", "test", None)
            .expect("create child");
        assert_eq!(child.parent_session_id.as_deref(), Some("parent"));
        assert_eq!(child.agent_id.as_deref(), Some("reviewer"));
        assert_eq!(child.kind, "subagent");

        let children = db.child_sessions("parent").expect("list children");
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].id, child.id);
        assert!(db.child_sessions(&child.id).expect("no grandchildren").is_empty());
    }

    #[test]
    fn subagent_brief_round_trips_and_child_inherits_parent_domain() {
        let db = Database::new_test().expect("in-memory db");
        let mut parent = mk_session("parent");
        parent.intent_domain_id = Some("domain-a".to_string());
        parent.intent_domain_mode = "pinned".to_string();
        db.create_session(&parent).expect("create parent");

        let brief = r#"{"goal":"审查","constraints":["只读"],"deliverable":null,"source_intent_id":null}"#;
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
        assert_eq!(child.intent_domain_id.as_deref(), Some("domain-a"));
        assert_eq!(child.intent_domain_mode, "pinned");

        let updated = r#"{"goal":"新目标","constraints":[],"deliverable":null,"source_intent_id":null}"#;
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

        // 子会话继承父会话的 Git 绑定字段与 project_id。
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

        // set_session_git_binding 覆盖 4 列并可读回。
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

        // 复现 v1 重建在 INSERT 阶段失败后的现场：真实表被改名，主表只剩空壳。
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

        // 真实表被改名；主表保留并已写入一条新行。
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
    fn create_session_inherits_active_domain() {
        let db = Database::new_test().unwrap();
        seed_active_domain(&db, "domain-a");

        db.create_session(&mk_session("session-a")).unwrap();

        let stored = db.get_session("session-a").unwrap().unwrap();
        assert_eq!(
            stored.intent_domain_id.as_deref(),
            Some("domain-a"),
            "未指定领域的新会话必须继承当前默认（is_active）领域"
        );
        assert_eq!(stored.intent_domain_mode, "pinned");
    }

    #[test]
    fn create_session_without_active_domain_leaves_domain_null() {
        let db = Database::new_test().unwrap();

        db.create_session(&mk_session("session-b")).unwrap();

        let stored = db.get_session("session-b").unwrap().unwrap();
        assert!(
            stored.intent_domain_id.is_none(),
            "无默认领域时必须保持 NULL"
        );
        assert_eq!(stored.intent_domain_mode, "none");
    }

    #[test]
    fn set_session_intent_domain_updates_only_intent_columns() {
        let db = Database::new_test().unwrap();
        db.create_session(&mk_session("session-c")).unwrap();
        let before = db.get_session("session-c").unwrap().unwrap();

        db.set_session_intent_domain("session-c", Some("domain-a"), "pinned")
            .unwrap();

        let after = db.get_session("session-c").unwrap().unwrap();
        assert_eq!(after.intent_domain_id.as_deref(), Some("domain-a"));
        assert_eq!(after.intent_domain_mode, "pinned");
        assert_eq!(after.title, before.title, "不得改动标题");
        assert_eq!(
            after.updated_at, before.updated_at,
            "只更新领域两列，不得刷新 updated_at"
        );

        db.set_session_intent_domain("session-c", None, "none")
            .unwrap();
        let cleared = db.get_session("session-c").unwrap().unwrap();
        assert!(cleared.intent_domain_id.is_none(), "传 None 必须清空领域");
        assert_eq!(cleared.intent_domain_mode, "none");
    }

    #[test]
    fn clear_intent_domain_references_only_touches_matching_sessions() {
        let db = Database::new_test().unwrap();
        let mut referencing = mk_session("session-d");
        referencing.intent_domain_id = Some("domain-a".to_string());
        referencing.intent_domain_mode = "pinned".to_string();
        db.create_session(&referencing).unwrap();

        let mut unrelated = mk_session("session-e");
        unrelated.intent_domain_id = Some("domain-b".to_string());
        unrelated.intent_domain_mode = "pinned".to_string();
        db.create_session(&unrelated).unwrap();

        db.clear_intent_domain_references("domain-a").unwrap();

        let cleared = db.get_session("session-d").unwrap().unwrap();
        assert!(cleared.intent_domain_id.is_none(), "引用会话必须置 NULL");
        assert_eq!(cleared.intent_domain_mode, "none", "模式必须回落 none");

        let kept = db.get_session("session-e").unwrap().unwrap();
        assert_eq!(kept.intent_domain_id.as_deref(), Some("domain-b"));
        assert_eq!(kept.intent_domain_mode, "pinned");
    }

    #[test]
    fn migration_drops_execution_plan_storage_and_legacy_session_columns() {
        let conn = Connection::open_in_memory().unwrap();
        Database::init_tables(&conn).unwrap();
        // 模拟 v18 之前的库：补上已废弃的两列、两张计划表与索引。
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
        // 与既有迁移一致：第二次执行必须是空操作。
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
