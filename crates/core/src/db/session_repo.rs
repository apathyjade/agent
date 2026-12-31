use rusqlite::{params, OptionalExtension};

use crate::db::models::{
    encode_linked_mcp_servers, parse_linked_mcp_servers, Message, Session, SessionSummary,
    SessionTaskState, Setting, SystemPrompt,
};
use crate::db::repository::Database;
use crate::error::Result;

impl Database {
    pub fn create_session(&self, sess: &Session) -> Result<()> {
        self.conn.execute(
            "INSERT INTO sessions (id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, project_id, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path, linked_mcp_servers)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23)",
            params![sess.id, sess.title, sess.model_id, sess.system_prompt, sess.persona_id, sess.config, sess.title_source, sess.archived as i32, sess.created_at, sess.updated_at, sess.mode, sess.project_id, sess.provider, sess.parent_session_id, sess.agent_id, sess.kind, sess.task_mode, sess.subagent_brief, sess.base_branch, sess.base_commit, sess.branch, sess.worktree_path, encode_linked_mcp_servers(&sess.linked_mcp_servers)],
        )?;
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
            project_id,
            parent_session_id: Some(parent_session_id.to_string()),
            agent_id: Some(agent_id.to_string()),
            kind: "subagent".to_string(),
            task_mode: "auto".to_string(),
            subagent_brief: brief.map(str::to_string),
            base_branch,
            base_commit,
            branch,
            worktree_path,
            linked_mcp_servers: parent
                .as_ref()
                .map(|item| item.linked_mcp_servers.clone())
                .unwrap_or_default(),
        };
        self.create_session(&session)?;
        self.get_session(&session.id)?
            .ok_or_else(|| crate::error::AppError::Database(rusqlite::Error::QueryReturnedNoRows))
    }

    pub fn child_sessions(&self, parent_session_id: &str) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, project_id, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path, linked_mcp_servers FROM sessions WHERE parent_session_id = ?1 ORDER BY created_at ASC",
        )?;
        let sessions = stmt
            .query_map(params![parent_session_id], |row| {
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

    pub fn list_sessions(&self) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, project_id, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path, linked_mcp_servers FROM sessions ORDER BY updated_at DESC",
        )?;
        let sessions = stmt
            .query_map([], |row| {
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

    pub fn get_session(&self, id: &str) -> Result<Option<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, model_id, system_prompt, persona_id, config, title_source, archived, created_at, updated_at, mode, project_id, provider, parent_session_id, agent_id, kind, task_mode, subagent_brief, base_branch, base_commit, branch, worktree_path, linked_mcp_servers FROM sessions WHERE id = ?1",
        )?;
        let sess = stmt
            .query_row(params![id], |row| {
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
            })
            .optional()?;
        Ok(sess)
    }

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

    pub fn update_session_title(&self, id: &str, title: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET title = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![title, id],
        )?;
        Ok(())
    }

    pub fn update_session_linked_mcp_servers(&self, id: &str, servers: &[String]) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET linked_mcp_servers = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![encode_linked_mcp_servers(servers), id],
        )?;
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

    pub fn update_session_config(&self, id: &str, config: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET config = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![config, id],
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
        self.conn.execute(
            "UPDATE sessions SET branch = ?1, base_branch = ?2, base_commit = ?3, worktree_path = ?4, updated_at = datetime('now') WHERE id = ?5",
            params![branch, base_branch, base_commit, worktree_path, id],
        )?;
        Ok(())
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
            "config": null,
            "title_source": "manual",
            "archived": false,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z",
            "mode": "chat",
            "kind": "chat",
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

        db.update_session_linked_mcp_servers("s-linked", &["filesystem".to_string()])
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
}
