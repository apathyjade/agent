//! 会话相关的数据库操作：会话、消息、会话摘要、系统提示词与设置。
//!
//! 与其他仓储文件一样，这里的方法都是 `impl Database` 的固有方法，
//! 调用方统一通过 [`Database`] 使用，无需感知文件拆分。

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::models::{
    normalize_intent_domain_mode, Message, Session, SessionSummary, SessionTaskState, Setting,
    SystemPrompt,
};
use crate::db::repository::Database;
use crate::error::Result;

impl Database {
    /// 插入一个会话。
    ///
    /// 当调用方未提供 `intent_domain_id` 时，用当前 `is_active` 的领域补齐
    /// （即新会话的默认领域）；其余字段按传入值原样写入。只影响这一列，不做其他联动。
    pub fn create_session(&self, sess: &Session) -> Result<()> {
        self.conn.execute(
            "INSERT INTO sessions (id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, execution_status, active_plan_id, project_id, intent_domain_id, intent_domain_mode, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, COALESCE(?15, (SELECT id FROM intent_domains WHERE is_active = 1 LIMIT 1)), ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
            params![sess.id, sess.title, sess.model_id, sess.system_prompt, sess.persona_id, sess.config, sess.title_source, sess.archived as i32, sess.created_at, sess.updated_at, sess.mode, sess.execution_status, sess.active_plan_id, sess.project_id, sess.intent_domain_id, sess.intent_domain_mode, sess.provider, sess.parent_session_id, sess.agent_id, sess.kind, sess.task_mode, sess.subagent_brief, sess.base_branch, sess.base_commit, sess.branch, sess.worktree_path],
        )?;
        Ok(())
    }

    /// 为子代理创建一个子会话并落库；返回从数据库读回的行。
    ///
    /// 子会话 `kind = "subagent"`，继承父会话的 `project_id` 与意图领域，
    /// `provider` 与 `model_id` 由调用方按解析后的 agent 配置传入；
    /// `brief` 是意图简报表的 JSON 文本。
    pub fn create_subagent_session(
        &self,
        parent_session_id: &str,
        agent_id: &str,
        title: &str,
        model_id: &str,
        provider: &str,
        brief: Option<&str>,
    ) -> Result<Session> {
        let parent = self.get_session(parent_session_id)?;
        let project_id = parent.as_ref().and_then(|item| item.project_id.clone());
        let intent_domain_id = parent
            .as_ref()
            .and_then(|item| item.intent_domain_id.clone());
        let intent_domain_mode =
            normalize_intent_domain_mode(intent_domain_id.as_deref(), "none");
        // 子会话共享父会话的分支与 worktree，不另建分支。
        let base_branch = parent.as_ref().and_then(|item| item.base_branch.clone());
        let base_commit = parent.as_ref().and_then(|item| item.base_commit.clone());
        let branch = parent.as_ref().and_then(|item| item.branch.clone());
        let worktree_path = parent.as_ref().and_then(|item| item.worktree_path.clone());
        let now = chrono::Utc::now().to_rfc3339();
        let session = Session {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.to_string(),
            model_id: model_id.to_string(),
            provider: provider.to_string(),
            system_prompt: None,
            persona_id: None,
            config: None,
            title_source: "auto_generated".to_string(),
            archived: false,
            created_at: now.clone(),
            updated_at: now,
            mode: "chat".to_string(),
            execution_status: r#"{"type":"idle"}"#.to_string(),
            active_plan_id: None,
            project_id,
            intent_domain_id,
            intent_domain_mode,
            parent_session_id: Some(parent_session_id.to_string()),
            agent_id: Some(agent_id.to_string()),
            kind: "subagent".to_string(),
            task_mode: "auto".to_string(),
            subagent_brief: brief.map(str::to_string),
            base_branch,
            base_commit,
            branch,
            worktree_path,
        };
        self.create_session(&session)?;
        self.get_session(&session.id)?.ok_or_else(|| {
            crate::error::AppError::Database(rusqlite::Error::QueryReturnedNoRows)
        })
    }

    /// 按父会话 id 列出子会话，按创建时间升序。
    pub fn child_sessions(&self, parent_session_id: &str) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, execution_status, active_plan_id, project_id, intent_domain_id, intent_domain_mode, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path FROM sessions WHERE parent_session_id = ?1 ORDER BY created_at ASC",
        )?;
        let sessions = stmt
            .query_map(params![parent_session_id], |row| {
                let intent_domain_id: Option<String> = row.get(14)?;
                let stored_mode: String = row.get(15)?;
                Ok(Session {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    model_id: row.get(2)?,
                    provider: row.get(16)?,
                    system_prompt: row.get(3)?,
                    persona_id: row.get(4)?,
                    config: row.get(5)?,
                    title_source: row.get(6)?,
                    archived: row.get::<_, i32>(7)? != 0,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                    mode: row.get(10)?,
                    execution_status: row.get(11)?,
                    active_plan_id: row.get(12)?,
                    project_id: row.get(13)?,
                    intent_domain_mode: normalize_intent_domain_mode(
                        intent_domain_id.as_deref(),
                        &stored_mode,
                    ),
                    intent_domain_id,
                    parent_session_id: row.get(17)?,
                    agent_id: row.get(18)?,
                    kind: row.get(19)?,
                    task_mode: row.get(20)?,
                    subagent_brief: row.get(21)?,
                    base_branch: row.get(22)?,
                    base_commit: row.get(23)?,
                    branch: row.get(24)?,
                    worktree_path: row.get(25)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(sessions)
    }

    /// 列出全部会话（含已归档），按 `updated_at` 倒序。
    pub fn list_sessions(&self) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, execution_status, active_plan_id, project_id, intent_domain_id, intent_domain_mode, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path FROM sessions ORDER BY updated_at DESC",
        )?;
        let sessions = stmt
            .query_map([], |row| {
                let intent_domain_id: Option<String> = row.get(14)?;
                let stored_mode: String = row.get(15)?;
                Ok(Session {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    model_id: row.get(2)?,
                    provider: row.get(16)?,
                    system_prompt: row.get(3)?,
                    persona_id: row.get(4)?,
                    config: row.get(5)?,
                    title_source: row.get(6)?,
                    archived: row.get::<_, i32>(7)? != 0,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                    mode: row.get(10)?,
                    execution_status: row.get(11)?,
                    active_plan_id: row.get(12)?,
                    project_id: row.get(13)?,
                    intent_domain_mode: normalize_intent_domain_mode(
                        intent_domain_id.as_deref(),
                        &stored_mode,
                    ),
                    intent_domain_id,
                    parent_session_id: row.get(17)?,
                    agent_id: row.get(18)?,
                    kind: row.get(19)?,
                    task_mode: row.get(20)?,
                    subagent_brief: row.get(21)?,
                    base_branch: row.get(22)?,
                    base_commit: row.get(23)?,
                    branch: row.get(24)?,
                    worktree_path: row.get(25)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(sessions)
    }

    /// 按 id 取会话；不存在返回 `None`。
    pub fn get_session(&self, id: &str) -> Result<Option<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, execution_status, active_plan_id, project_id, intent_domain_id, intent_domain_mode, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path FROM sessions WHERE id = ?1",
        )?;
        let sess = stmt
            .query_row(params![id], |row| {
                let intent_domain_id: Option<String> = row.get(14)?;
                let stored_mode: String = row.get(15)?;
                Ok(Session {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    model_id: row.get(2)?,
                    provider: row.get(16)?,
                    system_prompt: row.get(3)?,
                    persona_id: row.get(4)?,
                    config: row.get(5)?,
                    title_source: row.get(6)?,
                    archived: row.get::<_, i32>(7)? != 0,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                    mode: row.get(10)?,
                    execution_status: row.get(11)?,
                    active_plan_id: row.get(12)?,
                    project_id: row.get(13)?,
                    intent_domain_mode: normalize_intent_domain_mode(
                        intent_domain_id.as_deref(),
                        &stored_mode,
                    ),
                    intent_domain_id,
                    parent_session_id: row.get(17)?,
                    agent_id: row.get(18)?,
                    kind: row.get(19)?,
                    task_mode: row.get(20)?,
                    subagent_brief: row.get(21)?,
                    base_branch: row.get(22)?,
                    base_commit: row.get(23)?,
                    branch: row.get(24)?,
                    worktree_path: row.get(25)?,
                })
            })
            .optional()?;
        Ok(sess)
    }

    /// 删除会话及其消息、摘要和请求上下文设置（`request_ctx:<id>`）。
    ///
    /// 四条 DELETE 语句**没有包在事务中**：极端失败情况下可能只删掉一部分。
    pub fn delete_session(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM session_turn_logs WHERE session_id = ?1",
            params![id],
        )?;
        self.conn.execute(
            "DELETE FROM session_llm_traces WHERE session_id = ?1",
            params![id],
        )?;
        self.conn.execute(
            "DELETE FROM session_summaries WHERE session_id = ?1",
            params![id],
        )?;
        self.conn
            .execute("DELETE FROM messages WHERE session_id = ?1", params![id])?;
        self.conn
            .execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        self.conn.execute(
            "DELETE FROM settings WHERE key = ?1",
            params![format!("request_ctx:{}", id)],
        )?;
        Ok(())
    }

    /// 更新标题，并把 `updated_at` 刷新为当前时间。
    pub fn update_session_title(&self, id: &str, title: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET title = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![title, id],
        )?;
        Ok(())
    }

    /// 更新使用的 provider 与模型 id，并把 `updated_at` 刷新为当前时间。
    pub fn update_session_model(&self, id: &str, provider: &str, model_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET provider = ?1, model_id = ?2, updated_at = datetime('now') WHERE id = ?3",
            params![provider, model_id, id],
        )?;
        Ok(())
    }

    /// 更新会话级系统提示词，并把 `updated_at` 刷新为当前时间。
    pub fn update_session_system_prompt(&self, id: &str, system_prompt: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET system_prompt = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![system_prompt, id],
        )?;
        Ok(())
    }

    /// 更新会话配置 JSON 字符串，并把 `updated_at` 刷新为当前时间。
    pub fn update_session_config(&self, id: &str, config: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET config = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![config, id],
        )?;
        Ok(())
    }

    /// 覆盖子代理会话保存的意图简报 JSON；传 `None` 表示清空。
    pub fn update_subagent_brief(&self, id: &str, brief: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET subagent_brief = ?2 WHERE id = ?1",
            params![id, brief],
        )?;
        Ok(())
    }

    /// 写入会话的 Git 绑定字段，并把 `updated_at` 刷新为当前时间。
    pub fn set_session_git_binding(
        &self,
        id: &str,
        branch: Option<&str>,
        base_branch: Option<&str>,
        base_commit: Option<&str>,
        worktree_path: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET branch = ?1, base_branch = ?2, base_commit = ?3, worktree_path = ?4, updated_at = datetime('now') WHERE id = ?5",
            params![branch, base_branch, base_commit, worktree_path, id],
        )?;
        Ok(())
    }

    /// 更新会话任务模式（`auto` / `todo` / `dag`），不刷新 `updated_at`。
    pub fn update_session_task_mode(&self, id: &str, mode: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET task_mode = ?1 WHERE id = ?2",
            params![mode, id],
        )?;
        Ok(())
    }

    /// 写入（或覆盖）会话当前任务表示；同一会话只保留一行。
    pub fn upsert_session_task_state(&self, state: &SessionTaskState) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session_task_state (session_id, mode, payload, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(session_id) DO UPDATE SET
                 mode = excluded.mode,
                 payload = excluded.payload,
                 updated_at = excluded.updated_at",
            params![state.session_id, state.mode, state.payload, state.updated_at],
        )?;
        Ok(())
    }

    /// 读取会话当前任务表示；没有写过时返回 `None`。
    pub fn load_session_task_state(&self, session_id: &str) -> Result<Option<SessionTaskState>> {
        let state = self
            .conn
            .query_row(
                "SELECT session_id, mode, payload, updated_at FROM session_task_state WHERE session_id = ?1",
                params![session_id],
                |row| {
                    Ok(SessionTaskState {
                        session_id: row.get(0)?,
                        mode: row.get(1)?,
                        payload: row.get(2)?,
                        updated_at: row.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(state)
    }

    /// 更新会话的意图领域状态（`intent_domain_id` 与 `intent_domain_mode`）。
    ///
    /// 只改这两列，**不**刷新 `updated_at`，避免路由写入把会话顶到列表最前面。
    pub fn set_session_intent_domain(
        &self,
        session_id: &str,
        domain_id: Option<&str>,
        mode: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET intent_domain_id = ?1, intent_domain_mode = ?2 WHERE id = ?3",
            params![domain_id, mode, session_id],
        )?;
        Ok(())
    }

    /// 在给定连接或事务上解绑引用 `domain_id` 的会话：领域置 NULL，模式回落 `none`。
    ///
    /// 项目内 `PRAGMA foreign_keys` 为 OFF，领域删除时必须显式调用本方法；
    /// 传入事务连接可与删除操作保持原子。
    pub(crate) fn clear_intent_domain_references_on(
        conn: &Connection,
        domain_id: &str,
    ) -> Result<()> {
        conn.execute(
            "UPDATE sessions SET intent_domain_id = NULL, intent_domain_mode = 'none' WHERE intent_domain_id = ?1",
            params![domain_id],
        )?;
        Ok(())
    }

    /// 解绑所有引用 `domain_id` 的会话：领域置空，模式回落 `none`。
    pub fn clear_intent_domain_references(&self, domain_id: &str) -> Result<()> {
        Self::clear_intent_domain_references_on(&self.conn, domain_id)
    }

    /// 清空会话的全部消息，并把会话的 `updated_at` 刷新为当前时间。
    pub fn clear_messages(&self, session_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        self.conn.execute(
            "UPDATE sessions SET updated_at = datetime('now') WHERE id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    // ── 会话摘要 CRUD ──

    /// 插入一条会话摘要；不校验起止消息 id 是否真实存在。
    pub fn insert_summary(&self, summary: &SessionSummary) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session_summaries (id, session_id, message_start_id, message_end_id, summary, key_points, original_token_count, summary_token_count, model_used, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![summary.id, summary.session_id, summary.message_start_id, summary.message_end_id, summary.summary, summary.key_points, summary.original_token_count, summary.summary_token_count, summary.model_used, summary.created_at],
        )?;
        Ok(())
    }

    /// 取会话的全部摘要，按 `created_at` 升序（即时间线顺序）。
    pub fn get_session_summaries(&self, session_id: &str) -> Result<Vec<SessionSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, message_start_id, message_end_id, summary, key_points, original_token_count, summary_token_count, model_used, created_at
             FROM session_summaries WHERE session_id = ?1 ORDER BY created_at ASC",
        )?;
        let summaries = stmt
            .query_map(params![session_id], |row| {
                Ok(SessionSummary {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    message_start_id: row.get(2)?,
                    message_end_id: row.get(3)?,
                    summary: row.get(4)?,
                    key_points: row.get(5)?,
                    original_token_count: row.get(6)?,
                    summary_token_count: row.get(7)?,
                    model_used: row.get(8)?,
                    created_at: row.get(9)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(summaries)
    }

    /// 取最近一条摘要覆盖到的最后一条消息 id；没有任何摘要时返回 `None`。
    pub fn get_latest_summary_end_id(&self, session_id: &str) -> Result<Option<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT message_end_id FROM session_summaries WHERE session_id = ?1 ORDER BY created_at DESC LIMIT 1",
        )?;
        let id = stmt
            .query_row(params![session_id], |row| row.get(0))
            .optional()?;
        Ok(id)
    }

    /// 找出可归档的会话 id：未归档且 `updated_at` 早于 N 天前。仅查询，不执行归档。
    pub fn list_archivable_sessions(&self, archive_after_days: u32) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM sessions WHERE archived = 0 AND updated_at < datetime('now', ?1)",
        )?;
        let since = format!("-{} days", archive_after_days);
        let ids = stmt
            .query_map(params![since], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(ids)
    }

    /// 设置归档标记；不刷新 `updated_at`。
    pub fn set_session_archived(&self, id: &str, archived: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET archived = ?1 WHERE id = ?2",
            params![archived as i32, id],
        )?;
        Ok(())
    }

    /// 同时更新标题与标题来源（`title_source`），并刷新 `updated_at`。
    pub fn update_session_title_with_source(
        &self,
        id: &str,
        title: &str,
        source: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET title = ?1, title_source = ?2, updated_at = datetime('now') WHERE id = ?3",
            params![title, source, id],
        )?;
        Ok(())
    }

    /// 插入一条消息，并把所属会话的 `updated_at` 刷新为当前时间。
    ///
    /// 两条语句未包事务；且外键关闭，会话不存在时消息仍可能插入成功。
    pub fn insert_message(&self, msg: &Message) -> Result<()> {
        self.conn.execute(
            "INSERT INTO messages (id, session_id, role, content, tool_calls, tool_call_id, tool_name, tokens, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![msg.id, msg.session_id, msg.role, msg.content, msg.tool_calls, msg.tool_call_id, msg.tool_name, msg.tokens, msg.created_at],
        )?;
        self.conn.execute(
            "UPDATE sessions SET updated_at = datetime('now') WHERE id = ?1",
            params![msg.session_id],
        )?;
        Ok(())
    }

    /// 取会话的全部消息，按 `created_at` 升序；时间戳相同的消息相对顺序由 SQLite 决定。
    pub fn get_messages(&self, session_id: &str) -> Result<Vec<Message>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, role, content, tool_calls, tool_call_id, tool_name, tokens, created_at FROM messages WHERE session_id = ?1 ORDER BY created_at ASC",
        )?;
        let messages = stmt
            .query_map(params![session_id], |row| {
                Ok(Message {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    role: row.get(2)?,
                    content: row.get(3)?,
                    tool_calls: row.get(4)?,
                    tool_call_id: row.get(5)?,
                    tool_name: row.get(6)?,
                    tokens: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(messages)
    }

    /// 写入或覆盖一个键值设置（upsert）。
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", params![key, value])?;
        Ok(())
    }

    /// 读取设置；键不存在返回 `None`。
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let value = stmt.query_row(params![key], |row| row.get(0)).optional()?;
        Ok(value)
    }

    /// 读取全部设置，**无序**：调用方不应依赖返回顺序。
    pub fn get_all_settings(&self) -> Result<Vec<Setting>> {
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let settings = stmt
            .query_map([], |row| {
                Ok(Setting {
                    key: row.get(0)?,
                    value: row.get(1)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(settings)
    }

    /// 插入系统提示词。若 `is_default` 为真，先清空其他默认标记；两条语句未包事务。
    pub fn create_system_prompt(&self, prompt: &SystemPrompt) -> Result<()> {
        if prompt.is_default {
            self.conn
                .execute("UPDATE system_prompts SET is_default = 0", [])?;
        }
        self.conn.execute(
            "INSERT INTO system_prompts (id, name, content, is_default, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![prompt.id, prompt.name, prompt.content, prompt.is_default as i32, prompt.created_at],
        )?;
        Ok(())
    }

    /// 列出全部提示词，按 `created_at` 倒序。
    pub fn list_system_prompts(&self) -> Result<Vec<SystemPrompt>> {
        let mut stmt = self.conn.prepare("SELECT id, name, content, is_default, created_at FROM system_prompts ORDER BY created_at DESC")?;
        let prompts = stmt
            .query_map([], |row| {
                Ok(SystemPrompt {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    content: row.get(2)?,
                    is_default: row.get::<_, i32>(3)? != 0,
                    created_at: row.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(prompts)
    }

    /// 按 id 取提示词；不存在返回 `None`。
    pub fn get_system_prompt(&self, id: &str) -> Result<Option<SystemPrompt>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, content, is_default, created_at FROM system_prompts WHERE id = ?1",
        )?;
        let prompt = stmt
            .query_row(params![id], |row| {
                Ok(SystemPrompt {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    content: row.get(2)?,
                    is_default: row.get::<_, i32>(3)? != 0,
                    created_at: row.get(4)?,
                })
            })
            .optional()?;
        Ok(prompt)
    }

    /// 删除提示词；不存在时静默成功。
    pub fn delete_system_prompt(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM system_prompts WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// 把指定提示词设为唯一默认（先清空所有默认标记）。
    ///
    /// id 不存在时不会留下任何默认项，也不报错。
    pub fn set_default_system_prompt(&self, id: &str) -> Result<()> {
        self.conn
            .execute("UPDATE system_prompts SET is_default = 0", [])?;
        self.conn.execute(
            "UPDATE system_prompts SET is_default = 1 WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    /// 取默认提示词；没有默认项时返回 `None`。
    pub fn get_default_system_prompt(&self) -> Result<Option<SystemPrompt>> {
        let mut stmt = self.conn.prepare("SELECT id, name, content, is_default, created_at FROM system_prompts WHERE is_default = 1 LIMIT 1")?;
        let prompt = stmt
            .query_row([], |row| {
                Ok(SystemPrompt {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    content: row.get(2)?,
                    is_default: row.get::<_, i32>(3)? != 0,
                    created_at: row.get(4)?,
                })
            })
            .optional()?;
        Ok(prompt)
    }

    // ── 会话执行状态 ──

    /// 只更新会话的 `execution_status`（JSON 字符串），不刷新 `updated_at`。
    /// 只更新会话的 `execution_status`（JSON 字符串），不刷新 `updated_at`。
    pub fn update_session_execution_status(
        &self,
        session_id: &str,
        status_json: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET execution_status = ?1 WHERE id = ?2",
            params![status_json, session_id],
        )?;
        Ok(())
    }

    /// 一次性更新会话的运行模式、执行状态与活跃计划 id；`active_plan_id` 为 `None` 表示清空。
    pub fn update_session_execution(
        &self,
        session_id: &str,
        mode: &str,
        status_json: &str,
        active_plan_id: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET mode = ?1, execution_status = ?2, active_plan_id = ?3 WHERE id = ?4",
            params![mode, status_json, active_plan_id, session_id],
        )?;
        Ok(())
    }

    /// 只更新执行状态与活跃计划 id，**不改** `sessions.mode`。
    ///
    /// 会话级计划（`PlanRunMode::Planned`）用它：会话仍是 `chat`，但执行状态
    /// 与 `active_plan_id` 需要对外可见。
    pub fn update_session_active_plan(
        &self,
        session_id: &str,
        status_json: &str,
        active_plan_id: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET execution_status = ?1, active_plan_id = ?2 WHERE id = ?3",
            params![status_json, active_plan_id, session_id],
        )?;
        Ok(())
    }

    /// 只覆盖会话指向的活跃计划 id（拆解缓存写入），不动执行状态。
    pub fn set_session_active_plan(
        &self,
        session_id: &str,
        active_plan_id: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET active_plan_id = ?1 WHERE id = ?2",
            params![active_plan_id, session_id],
        )?;
        Ok(())
    }

    /// 清空单个会话的活跃计划（拆解缓存失效），计划历史记录保留。
    pub fn clear_session_active_plan(&self, session_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET active_plan_id = NULL WHERE id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    /// 清空**所有**会话的活跃计划（意图库任何增删改后的全量失效）。
    ///
    /// 只解除会话指向，`execution_plans` / `execution_plan_steps` 的历史记录
    /// 不受影响。
    pub fn clear_all_active_plans(&self) -> Result<()> {
        self.conn
            .execute("UPDATE sessions SET active_plan_id = NULL", [])?;
        Ok(())
    }
}
