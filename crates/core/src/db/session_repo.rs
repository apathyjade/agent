use std::collections::HashSet;

use rusqlite::{params, OptionalExtension, Row};

use crate::db::models::{
    normalize_mcp_servers, Message, Session, SessionConfig, SessionGitBinding, SessionSummary,
    SessionTaskState, Setting, SystemPrompt,
};
use crate::db::repository::Database;
use crate::error::{AppError, Result};

pub(crate) const SESSION_COLUMNS: &str = "id, title, title_source, model_id, provider, system_prompt, persona_id, project_id, parent_session_id, agent_id, kind, task_mode, subagent_brief, config, archived, created_at, updated_at";

fn map_session_row(row: &Row<'_>) -> rusqlite::Result<Session> {
    let config_text: String = row.get(13)?;
    let config = serde_json::from_str::<SessionConfig>(&config_text).unwrap_or_default();
    Ok(Session {
        id: row.get(0)?,
        title: row.get(1)?,
        title_source: row.get(2)?,
        model_id: row.get(3)?,
        provider: row.get(4)?,
        system_prompt: row.get(5)?,
        persona_id: row.get(6)?,
        project_id: row.get(7)?,
        parent_session_id: row.get(8)?,
        agent_id: row.get(9)?,
        kind: row.get(10)?,
        task_mode: row.get(11)?,
        subagent_brief: row.get(12)?,
        config,
        archived: row.get::<_, i32>(14)? != 0,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
        base_branch: None,
        base_commit: None,
        branch: None,
        worktree_path: None,
        linked_mcp_servers: Vec::new(),
    })
}

impl Database {
    pub(crate) fn query_sessions<P: rusqlite::Params>(
        &self,
        suffix: &str,
        params: P,
    ) -> Result<Vec<Session>> {
        let sql = format!("SELECT {SESSION_COLUMNS} FROM sessions {suffix}");
        let mut sessions = {
            let mut stmt = self.conn.prepare(&sql)?;
            let mapped = stmt.query_map(params, map_session_row)?;
            mapped.collect::<std::result::Result<Vec<_>, _>>()?
        };
        for session in &mut sessions {
            self.hydrate_session(session)?;
        }
        Ok(sessions)
    }

    fn load_git_binding(&self, session_id: &str) -> Result<Option<SessionGitBinding>> {
        let binding = self
            .conn
            .query_row(
                "SELECT base_branch, base_commit, branch, worktree_path
                 FROM session_git_bindings WHERE session_id = ?1",
                params![session_id],
                |row| {
                    Ok(SessionGitBinding {
                        base_branch: row.get(0)?,
                        base_commit: row.get(1)?,
                        branch: row.get(2)?,
                        worktree_path: row.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(binding)
    }

    pub fn load_owned_git_binding(&self, session_id: &str) -> Result<Option<SessionGitBinding>> {
        let Some(kind) = self.session_kind(session_id)? else {
            return Ok(None);
        };
        if kind == "subagent" {
            return Ok(None);
        }
        self.load_git_binding(session_id)
    }

    fn load_mcp_bindings(&self, session_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT server_name FROM session_mcp_bindings
             WHERE session_id = ?1 ORDER BY rowid ASC",
        )?;
        let names = stmt
            .query_map(params![session_id], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(names)
    }

    fn binding_owner_id(&self, session: &Session) -> Result<String> {
        let mut owner_id = session.id.clone();
        if session.kind != "subagent" {
            return Ok(owner_id);
        }
        let mut visited = HashSet::new();
        visited.insert(owner_id.clone());
        let mut parent = session.parent_session_id.clone();
        while let Some(parent_id) = parent {
            if !visited.insert(parent_id.clone()) {
                break;
            }
            owner_id = parent_id.clone();
            let next = self
                .conn
                .query_row(
                    "SELECT kind, parent_session_id FROM sessions WHERE id = ?1",
                    params![parent_id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
                )
                .optional()?;
            match next {
                Some((kind, next_parent)) if kind == "subagent" => parent = next_parent,
                Some(_) => break,
                None => break,
            }
        }
        Ok(owner_id)
    }

    fn hydrate_session(&self, session: &mut Session) -> Result<()> {
        let owner_id = self.binding_owner_id(session)?;
        if let Some(binding) = self.load_git_binding(&owner_id)? {
            session.base_branch = Some(binding.base_branch);
            session.base_commit = Some(binding.base_commit);
            session.branch = Some(binding.branch);
            session.worktree_path = Some(binding.worktree_path);
        }
        session.linked_mcp_servers = self.load_mcp_bindings(&owner_id)?;
        Ok(())
    }

    fn session_kind(&self, id: &str) -> Result<Option<String>> {
        let kind = self
            .conn
            .query_row(
                "SELECT kind FROM sessions WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(kind)
    }

    pub fn create_session(&self, sess: &Session) -> Result<()> {
        let config_json = serde_json::to_string(&sess.config)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO sessions
                (id, title, title_source, model_id, provider, system_prompt, persona_id,
                 project_id, parent_session_id, agent_id, kind, task_mode, subagent_brief,
                 config, archived, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                sess.id,
                sess.title,
                sess.title_source,
                sess.model_id,
                sess.provider,
                sess.system_prompt,
                sess.persona_id,
                sess.project_id,
                sess.parent_session_id,
                sess.agent_id,
                sess.kind,
                sess.task_mode,
                sess.subagent_brief,
                config_json,
                sess.archived as i32,
                sess.created_at,
                sess.updated_at,
            ],
        )?;
        if sess.kind != "subagent" {
            if let (Some(base_branch), Some(base_commit), Some(branch), Some(worktree_path)) = (
                sess.base_branch.as_deref().filter(|v| !v.is_empty()),
                sess.base_commit.as_deref().filter(|v| !v.is_empty()),
                sess.branch.as_deref().filter(|v| !v.is_empty()),
                sess.worktree_path.as_deref().filter(|v| !v.is_empty()),
            ) {
                tx.execute(
                    "INSERT INTO session_git_bindings
                        (session_id, base_branch, base_commit, branch, worktree_path)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![sess.id, base_branch, base_commit, branch, worktree_path],
                )?;
            }
            for server in normalize_mcp_servers(&sess.linked_mcp_servers) {
                tx.execute(
                    "INSERT OR IGNORE INTO session_mcp_bindings (session_id, server_name)
                     VALUES (?1, ?2)",
                    params![sess.id, server],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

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
        let now = chrono::Utc::now().to_rfc3339();
        let session = Session {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.to_string(),
            model_id: model_id.to_string(),
            provider: provider.to_string(),
            system_prompt: None,
            persona_id: None,
            config: SessionConfig::default(),
            title_source: "auto_generated".to_string(),
            archived: false,
            created_at: now.clone(),
            updated_at: now,
            project_id,
            parent_session_id: Some(parent_session_id.to_string()),
            agent_id: Some(agent_id.to_string()),
            kind: "subagent".to_string(),
            task_mode: "auto".to_string(),
            subagent_brief: brief.map(str::to_string),
            base_branch: None,
            base_commit: None,
            branch: None,
            worktree_path: None,
            linked_mcp_servers: Vec::new(),
        };
        self.create_session(&session)?;
        self.get_session(&session.id)?
            .ok_or_else(|| AppError::Database(rusqlite::Error::QueryReturnedNoRows))
    }

    pub fn child_sessions(&self, parent_session_id: &str) -> Result<Vec<Session>> {
        self.query_sessions(
            "WHERE parent_session_id = ?1 ORDER BY created_at ASC",
            params![parent_session_id],
        )
    }

    pub fn list_sessions(&self) -> Result<Vec<Session>> {
        self.query_sessions("ORDER BY updated_at DESC", [])
    }

    pub fn get_session(&self, id: &str) -> Result<Option<Session>> {
        let mut session = {
            let mut stmt = self.conn.prepare(&format!(
                "SELECT {SESSION_COLUMNS} FROM sessions WHERE id = ?1"
            ))?;
            stmt.query_row(params![id], map_session_row).optional()?
        };
        if let Some(session) = &mut session {
            self.hydrate_session(session)?;
        }
        Ok(session)
    }

    pub fn delete_session(&self, id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let descendant_ids = {
            let mut stmt = tx.prepare(
                "WITH RECURSIVE descendants(id) AS (
                     SELECT ?1
                     UNION
                     SELECT s.id FROM sessions s
                     JOIN descendants d ON s.parent_session_id = d.id
                 )
                 SELECT id FROM descendants",
            )?;
            let ids = stmt
                .query_map(params![id], |row| row.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            ids
        };
        for descendant in descendant_ids {
            tx.execute(
                "DELETE FROM settings WHERE key = ?1",
                params![format!("request_ctx:{descendant}")],
            )?;
        }
        tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn update_session_title(&self, id: &str, title: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET title = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![title, id],
        )?;
        Ok(())
    }

    pub fn update_session_linked_mcp_servers(&self, id: &str, servers: &[String]) -> Result<()> {
        let Some(kind) = self.session_kind(id)? else {
            return Ok(());
        };
        if kind == "subagent" {
            return Err(AppError::InvalidInput(
                "cannot bind MCP servers to a subagent session".to_string(),
            ));
        }
        let normalized = normalize_mcp_servers(servers);
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM session_mcp_bindings WHERE session_id = ?1",
            params![id],
        )?;
        for server in &normalized {
            tx.execute(
                "INSERT OR IGNORE INTO session_mcp_bindings (session_id, server_name)
                 VALUES (?1, ?2)",
                params![id, server],
            )?;
        }
        tx.execute(
            "UPDATE sessions SET updated_at = datetime('now') WHERE id = ?1",
            params![id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn update_session_model(&self, id: &str, provider: &str, model_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET provider = ?1, model_id = ?2, updated_at = datetime('now') WHERE id = ?3",
            params![provider, model_id, id],
        )?;
        Ok(())
    }

    pub fn update_session_system_prompt(&self, id: &str, system_prompt: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET system_prompt = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![system_prompt, id],
        )?;
        Ok(())
    }

    pub fn update_session_config(&self, id: &str, config: &SessionConfig) -> Result<()> {
        let config_json = serde_json::to_string(config)?;
        self.conn.execute(
            "UPDATE sessions SET config = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![config_json, id],
        )?;
        Ok(())
    }

    pub fn update_subagent_brief(&self, id: &str, brief: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET subagent_brief = ?2 WHERE id = ?1",
            params![id, brief],
        )?;
        Ok(())
    }

    pub fn set_session_git_binding(
        &self,
        id: &str,
        branch: Option<&str>,
        base_branch: Option<&str>,
        base_commit: Option<&str>,
        worktree_path: Option<&str>,
    ) -> Result<()> {
        let Some(kind) = self.session_kind(id)? else {
            return Ok(());
        };
        if kind == "subagent" {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction()?;
        match (branch, base_branch, base_commit, worktree_path) {
            (Some(branch), Some(base_branch), Some(base_commit), Some(worktree_path))
                if !branch.is_empty()
                    && !base_branch.is_empty()
                    && !base_commit.is_empty()
                    && !worktree_path.is_empty() =>
            {
                tx.execute(
                    "INSERT INTO session_git_bindings
                        (session_id, base_branch, base_commit, branch, worktree_path)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(session_id) DO UPDATE SET
                        base_branch = excluded.base_branch,
                        base_commit = excluded.base_commit,
                        branch = excluded.branch,
                        worktree_path = excluded.worktree_path",
                    params![id, base_branch, base_commit, branch, worktree_path],
                )?;
            }
            _ => {
                tx.execute(
                    "DELETE FROM session_git_bindings WHERE session_id = ?1",
                    params![id],
                )?;
            }
        }
        tx.execute(
            "UPDATE sessions SET updated_at = datetime('now') WHERE id = ?1",
            params![id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_request_context(&self, session_id: &str, messages_json: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO session_request_context (session_id, messages_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(session_id) DO UPDATE SET
                messages_json = excluded.messages_json,
                updated_at = excluded.updated_at",
            params![session_id, messages_json, now],
        )?;
        Ok(())
    }

    pub fn get_request_context(&self, session_id: &str) -> Result<Option<String>> {
        let messages = self
            .conn
            .query_row(
                "SELECT messages_json FROM session_request_context WHERE session_id = ?1",
                params![session_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(messages)
    }

    pub fn update_session_task_mode(&self, id: &str, mode: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET task_mode = ?1 WHERE id = ?2",
            params![mode, id],
        )?;
        Ok(())
    }

    pub fn upsert_session_task_state(&self, state: &SessionTaskState) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session_task_state (session_id, mode, payload, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(session_id) DO UPDATE SET
                 mode = excluded.mode,
                 payload = excluded.payload,
                 updated_at = excluded.updated_at",
            params![
                state.session_id,
                state.mode,
                state.payload,
                state.updated_at
            ],
        )?;
        Ok(())
    }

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

    pub fn clear_messages(&self, session_id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        tx.execute(
            "DELETE FROM session_summaries WHERE session_id = ?1",
            params![session_id],
        )?;
        tx.execute(
            "DELETE FROM clarification_sessions WHERE session_id = ?1",
            params![session_id],
        )?;
        tx.execute(
            "DELETE FROM session_task_state WHERE session_id = ?1",
            params![session_id],
        )?;
        tx.execute(
            "DELETE FROM session_request_context WHERE session_id = ?1",
            params![session_id],
        )?;
        tx.execute(
            "DELETE FROM settings WHERE key = ?1",
            params![format!("request_ctx:{session_id}")],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = datetime('now') WHERE id = ?1",
            params![session_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn insert_summary(&self, summary: &SessionSummary) -> Result<()> {
        self.conn.execute(
            "INSERT INTO session_summaries (id, session_id, message_start_id, message_end_id, summary, key_points, original_token_count, summary_token_count, model_used, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![summary.id, summary.session_id, summary.message_start_id, summary.message_end_id, summary.summary, summary.key_points, summary.original_token_count, summary.summary_token_count, summary.model_used, summary.created_at],
        )?;
        Ok(())
    }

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

    pub fn get_latest_summary_end_id(&self, session_id: &str) -> Result<Option<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT message_end_id FROM session_summaries WHERE session_id = ?1 ORDER BY created_at DESC LIMIT 1",
        )?;
        let id = stmt
            .query_row(params![session_id], |row| row.get(0))
            .optional()?;
        Ok(id)
    }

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

    pub fn set_session_archived(&self, id: &str, archived: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET archived = ?1 WHERE id = ?2",
            params![archived as i32, id],
        )?;
        Ok(())
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn set_session_updated_at_for_test(&self, id: &str, updated_at: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
            params![updated_at, id],
        )?;
        Ok(())
    }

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

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", params![key, value])?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let value = stmt.query_row(params![key], |row| row.get(0)).optional()?;
        Ok(value)
    }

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

    pub fn delete_system_prompt(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM system_prompts WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_default_system_prompt(&self, id: &str) -> Result<()> {
        self.conn
            .execute("UPDATE system_prompts SET is_default = 0", [])?;
        self.conn.execute(
            "UPDATE system_prompts SET is_default = 1 WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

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
}

#[cfg(test)]
pub(crate) fn test_session_fixture(id: &str) -> Session {
    Session {
        id: id.to_string(),
        title: format!("session-{id}"),
        model_id: "model-a".to_string(),
        provider: "test".to_string(),
        system_prompt: None,
        persona_id: None,
        config: SessionConfig::default(),
        title_source: "manual".to_string(),
        archived: false,
        created_at: "2026-11-05T00:00:00Z".to_string(),
        updated_at: "2026-11-05T00:00:00Z".to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn linked_session() -> Session {
        serde_json::from_value(serde_json::json!({
            "id": "s-linked",
            "title": "linked",
            "model_id": "m1",
            "provider": "openai",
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
        .expect("session fixture")
    }

    #[test]
    fn session_linked_mcp_servers_round_trip_and_update() {
        let db = Database::new_test().expect("db");
        let mut session = linked_session();
        session.linked_mcp_servers = vec!["github".to_string(), "filesystem".to_string()];
        db.create_session(&session).expect("create session");
        let loaded = db
            .get_session("s-linked")
            .expect("get session")
            .expect("session present");
        assert_eq!(
            loaded.linked_mcp_servers,
            vec!["github".to_string(), "filesystem".to_string()]
        );

        db.update_session_linked_mcp_servers("s-linked", &[" filesystem ".to_string()])
            .expect("update linked");
        let updated = db
            .get_session("s-linked")
            .expect("get updated")
            .expect("session present");
        assert_eq!(updated.linked_mcp_servers, vec!["filesystem".to_string()]);

        db.update_session_linked_mcp_servers("s-linked", &[])
            .expect("clear linked");
        let cleared = db
            .get_session("s-linked")
            .expect("get cleared")
            .expect("session present");
        assert!(cleared.linked_mcp_servers.is_empty());
        let listed = db.list_sessions().expect("list sessions");
        assert!(listed[0].linked_mcp_servers.is_empty());
    }

    #[test]
    fn config_round_trips_and_preserves_none_vs_empty_tools() {
        let db = Database::new_test().expect("db");
        let session = linked_session();
        db.create_session(&session).expect("create session");
        let loaded = db.get_session("s-linked").unwrap().unwrap();
        assert_eq!(loaded.config.enabled_tools, None);

        db.update_session_config(
            "s-linked",
            &SessionConfig {
                enabled_tools: Some(Vec::new()),
            },
        )
        .unwrap();
        let loaded = db.get_session("s-linked").unwrap().unwrap();
        assert_eq!(loaded.config.enabled_tools, Some(Vec::new()));

        db.update_session_config(
            "s-linked",
            &SessionConfig {
                enabled_tools: Some(vec!["read".to_string()]),
            },
        )
        .unwrap();
        let loaded = db.get_session("s-linked").unwrap().unwrap();
        assert_eq!(loaded.config.enabled_tools, Some(vec!["read".to_string()]));
    }

    #[test]
    fn config_rejects_unknown_fields_and_bad_types() {
        assert!(serde_json::from_str::<SessionConfig>(r#"{"workspace_path":"/tmp"}"#).is_err());
        assert!(serde_json::from_str::<SessionConfig>(r#"{"enabled_tools":"read"}"#).is_err());
        assert!(serde_json::from_str::<SessionConfig>(r#"{"enabled_tools":[1]}"#).is_err());
        assert!(serde_json::from_str::<SessionConfig>(r#"{"enabled_tools":["read"]}"#).is_ok());
    }
}
