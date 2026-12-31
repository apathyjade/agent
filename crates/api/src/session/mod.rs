use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::state::{AppState, TurnGuard};
use crate::turn_harness::{
    build_continuation_briefing, next_segment_messages, HarnessBudget, HarnessDecision,
    HarnessTracker, SegmentSummary,
};
use crate::ui::Ui;
use agent_core::db::models::{Message as DbMessage, Session as DbSession, SessionConfig};
use agent_core::error::{AppError, Result};
use agent_core::ipc::{StreamChunk, ToolCallEvent};
use agent_core::llm_trace::TraceCtx;
use agent_core::task_mode::TaskMode;
use agent_engine::agents_catalog::agent_def::{AgentCatalog, AgentDef};
use agent_engine::fast_loop::{SegmentEnd, StreamEvent, ToolLoop};
use agent_engine::orchestrator::plan_types::ExecutionLogEntry;
use agent_engine::tools::subagent::SubagentBrief;
use agent_features::persona::{PersonaInfo, PersonaResolution};
use agent_features::workspace::git::{GitIntegration, MergeOutcome};
use rig::completion::Message;

mod harness;
mod lifecycle;
mod prompt;
mod turn;

pub(crate) use harness::*;
pub(crate) use prompt::*;

pub use lifecycle::{
    archive_session, delete_session, get_session, list_archived_sessions, session_delete_risk,
    unarchive_session, ArchiveOutcome, SessionDeleteRisk,
};
pub use turn::{cancel_session, send_message, send_message_stream};

pub(crate) const TURN_PATH_FAST: &str = "fast";

fn parse_tool_calls(raw: Option<&str>) -> Vec<rig::message::ToolCall> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<rig::message::ToolCall>>(raw).unwrap_or_default()
}

fn history_messages_with_ids(messages: &[DbMessage]) -> Vec<(Option<String>, Message)> {
    use rig::message::{AssistantContent, AssistantMessage, CallId, ToolName};
    use std::collections::HashSet;

    let mut out: Vec<(Option<String>, Message)> = Vec::new();
    let mut pending_calls: HashSet<String> = HashSet::new();

    for message in messages {
        match message.role.as_str() {
            "assistant" => {
                let mut content: Vec<AssistantContent> = Vec::new();
                if !message.content.is_empty() {
                    content.push(AssistantContent::text(message.content.clone()));
                }
                for call in parse_tool_calls(message.tool_calls.as_deref()) {
                    pending_calls.insert(call.id.to_string());
                    content.push(AssistantContent::ToolCall(call));
                }
                if !content.is_empty() {
                    out.push((
                        Some(message.id.clone()),
                        Message::Assistant(AssistantMessage::new(content)),
                    ));
                }
            }
            "tool" => {
                let Some(call_id) = message.tool_call_id.clone() else {
                    continue;
                };
                if !pending_calls.remove(&call_id) {
                    continue;
                }
                let name = message
                    .tool_name
                    .clone()
                    .unwrap_or_else(|| "tool".to_string());
                if let Ok(name) = ToolName::new(name) {
                    out.push((
                        Some(message.id.clone()),
                        Message::tool_result(
                            CallId::from_wire(call_id),
                            name,
                            message.content.clone(),
                        ),
                    ));
                }
            }
            "system" => out.push((
                Some(message.id.clone()),
                Message::system(message.content.clone()),
            )),
            _ => out.push((
                Some(message.id.clone()),
                Message::user(message.content.clone()),
            )),
        }
    }

    out
}

#[cfg(test)]
fn history_messages(messages: &[DbMessage]) -> Vec<Message> {
    history_messages_with_ids(messages)
        .into_iter()
        .map(|(_, message)| message)
        .collect()
}

#[allow(dead_code)]
fn transcript_rows(session_id: &str, messages: &[Message]) -> Vec<DbMessage> {
    use rig::message::{AssistantContent, UserContent};

    let mut rows: Vec<DbMessage> = Vec::new();
    let base = Utc::now();

    for message in messages {
        match message {
            Message::Assistant(assistant) => {
                let mut text = String::new();
                let mut calls = Vec::new();
                for content in &assistant.content {
                    match content {
                        AssistantContent::Text(part) => text.push_str(&part.text),
                        AssistantContent::ToolCall(call) => calls.push(call.clone()),
                        _ => {}
                    }
                }
                if text.is_empty() && calls.is_empty() {
                    continue;
                }
                rows.push(DbMessage {
                    id: Uuid::new_v4().to_string(),
                    session_id: session_id.to_string(),
                    role: "assistant".to_string(),
                    content: text,
                    tool_calls: if calls.is_empty() {
                        None
                    } else {
                        serde_json::to_string(&calls).ok()
                    },
                    tool_call_id: None,
                    tool_name: None,
                    tokens: None,
                    created_at: (base + chrono::Duration::microseconds(rows.len() as i64))
                        .to_rfc3339(),
                });
            }
            Message::User { content } => {
                for item in content {
                    let UserContent::ToolResult(result) = item else {
                        continue;
                    };
                    let text = result
                        .content
                        .iter()
                        .filter_map(|part| part.as_text())
                        .collect::<Vec<_>>()
                        .join("\n");
                    rows.push(DbMessage {
                        id: Uuid::new_v4().to_string(),
                        session_id: session_id.to_string(),
                        role: "tool".to_string(),
                        content: text,
                        tool_calls: None,
                        tool_call_id: Some(result.call.to_string()),
                        tool_name: Some(result.name.to_string()),
                        tokens: None,
                        created_at: (base + chrono::Duration::microseconds(rows.len() as i64))
                            .to_rfc3339(),
                    });
                }
            }
            _ => {}
        }
    }

    rows
}

#[allow(dead_code)]
async fn persist_transcript_rows(state: &AppState, rows: &[DbMessage]) {
    let db = state.db.lock().await;
    for row in rows {
        if let Err(e) = db.insert_message(row) {
            log::error!(
                "failed to persist {} message for session '{}': {}",
                row.role,
                row.session_id,
                e
            );
        }
    }
}

pub(crate) async fn settle_stale_turn(state: &AppState, session_id: &str) -> Option<String> {
    const MAX_IDLE: std::time::Duration = std::time::Duration::from_secs(15 * 60);

    let turn_id = state
        .turn_logs
        .stale_turn_for_session(session_id, MAX_IDLE)?;
    log_turn(
        state,
        Some(&turn_id),
        "notice",
        "warn",
        "上一回合已超时",
        "长时间没有活动，自动结束这个回合",
        None,
    );
    state
        .turn_logs
        .finish(&state.db, &turn_id, "failed", "stale")
        .await;
    Some(turn_id)
}

pub(crate) fn user_row(session_id: &str, content: &str) -> DbMessage {
    DbMessage {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.to_string(),
        role: "user".to_string(),
        content: content.to_string(),
        tool_calls: None,
        tool_call_id: None,
        tool_name: None,
        tokens: None,
        created_at: Utc::now().to_rfc3339(),
    }
}

pub(crate) fn assistant_row(session_id: &str, content: String) -> DbMessage {
    DbMessage {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.to_string(),
        role: "assistant".to_string(),
        content,
        tool_calls: None,
        tool_call_id: None,
        tool_name: None,
        tokens: None,
        created_at: Utc::now().to_rfc3339(),
    }
}

const MEMORY_PROMPT_LIMIT: i64 = 5;

#[allow(clippy::too_many_arguments)]
pub async fn create_session(
    state: &AppState,
    title: String,
    model_id: String,
    provider: String,
    system_prompt: Option<String>,
    persona_id: Option<String>,
    project_id: Option<String>,
    anchor_branch: Option<String>,
) -> Result<DbSession> {
    let project_id = project_id
        .ok_or_else(|| AppError::InvalidInput("session must bind a project".to_string()))?;

    let project_path = {
        let db = state.db.lock().await;
        let project = db
            .get_project(&project_id)?
            .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
        std::path::PathBuf::from(&project.path)
    };
    let git = GitIntegration::open(&project_path)?;
    if !git.is_repo() {
        return Err(AppError::Workspace(
            "project git not initialized; run project.git_init first".to_string(),
        ));
    }
    let (base_branch, base_commit) = match anchor_branch {
        Some(anchor) => {
            let commit = git.validate_anchor_branch(&anchor)?;
            (anchor, commit)
        }
        None => {
            let branch = git
                .current_branch()?
                .ok_or_else(|| AppError::Workspace("cannot resolve current branch".to_string()))?;
            let commit = git
                .head()?
                .ok_or_else(|| AppError::Workspace("repository has no commits".to_string()))?;
            (branch, commit)
        }
    };

    let id = Uuid::new_v4().to_string();
    let branch = format!("ai/{id}");
    let worktree_path = state
        .paths
        .data_dir
        .join("worktrees")
        .join(&project_id)
        .join(&id);
    git.create_worktree(&worktree_path, &branch, &base_commit)?;

    let now = Utc::now().to_rfc3339();
    let sess = DbSession {
        id: id.clone(),
        title,
        model_id,
        provider,
        system_prompt,
        persona_id,
        config: SessionConfig::default(),
        title_source: String::from("manual"),
        archived: false,
        created_at: now.clone(),
        updated_at: now,
        project_id: Some(project_id),
        parent_session_id: None,
        agent_id: None,
        kind: "primary".to_string(),
        task_mode: "auto".to_string(),
        subagent_brief: None,
        base_branch: Some(base_branch),
        base_commit: Some(base_commit),
        branch: Some(branch.clone()),
        worktree_path: Some(worktree_path.to_string_lossy().into_owned()),
        linked_mcp_servers: Vec::new(),
    };

    {
        let db = state.db.lock().await;
        if let Err(error) = db.create_session(&sess) {
            drop(db);
            if let Err(cleanup) = git.remove_worktree(&worktree_path) {
                log::warn!("failed to remove worktree after create failure: {cleanup}");
            }
            if let Err(cleanup) = git.delete_branch(&branch) {
                log::warn!("failed to delete branch after create failure: {cleanup}");
            }
            return Err(error);
        }
    }
    let db = state.db.lock().await;
    let stored = db.get_session(&sess.id)?.unwrap_or(sess);
    Ok(stored)
}

fn is_subagent(session: &DbSession) -> bool {
    session.kind == "subagent"
}

pub type SessionDetail = DbSession;

#[derive(Debug, Clone, Serialize)]
pub struct SessionSummary {
    pub id: String,
    pub title: String,
    pub model_id: String,
    pub provider: String,
    pub project_id: Option<String>,
    pub kind: String,
    pub archived: bool,
    pub task_mode: String,
    pub parent_session_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<&DbSession> for SessionSummary {
    fn from(session: &DbSession) -> Self {
        Self {
            id: session.id.clone(),
            title: session.title.clone(),
            model_id: session.model_id.clone(),
            provider: session.provider.clone(),
            project_id: session.project_id.clone(),
            kind: session.kind.clone(),
            archived: session.archived,
            task_mode: session.task_mode.clone(),
            parent_session_id: session.parent_session_id.clone(),
            created_at: session.created_at.clone(),
            updated_at: session.updated_at.clone(),
        }
    }
}

pub async fn list_sessions(
    state: &AppState,
    include_archived: Option<bool>,
    project_id: Option<String>,
) -> Result<Vec<SessionSummary>> {
    let db = state.db.lock().await;
    let all = if let Some(pid) = project_id {
        db.get_sessions_by_project(&pid)?
    } else {
        db.list_sessions()?
    };
    let all: Vec<DbSession> = all.into_iter().filter(|s| !is_subagent(s)).collect();
    let filtered: Vec<DbSession> = if include_archived.unwrap_or(false) {
        all
    } else {
        all.into_iter().filter(|s| !s.archived).collect()
    };
    Ok(filtered.iter().map(SessionSummary::from).collect())
}

#[derive(Debug, Clone, Serialize)]
pub struct ChildSessionInfo {
    #[serde(flatten)]
    pub session: SessionSummary,
    pub running: bool,
}

pub async fn list_child_sessions(
    state: &AppState,
    parent_session_id: String,
) -> Result<Vec<ChildSessionInfo>> {
    let children = {
        let db = state.db.lock().await;
        db.child_sessions(&parent_session_id)?
    };
    Ok(children
        .iter()
        .map(|session| ChildSessionInfo {
            running: state.background.is_running(&session.id),
            session: SessionSummary::from(session),
        })
        .collect())
}

pub async fn update_session_title(state: &AppState, id: String, title: String) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_title(&id, &title)
}

pub async fn update_session_model(
    state: &AppState,
    id: String,
    provider: String,
    model_id: String,
) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_model(&id, &provider, &model_id)
}

pub async fn update_session_system_prompt(
    state: &AppState,
    id: String,
    system_prompt: String,
) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_system_prompt(&id, &system_prompt)
}

pub async fn update_session_config(
    state: &AppState,
    id: String,
    config: SessionConfig,
) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_config(&id, &config)
}

pub async fn update_session_task_mode(state: &AppState, id: String, mode: String) -> Result<()> {
    let normalized = mode.trim();
    if TaskMode::parse(normalized).is_none() {
        return Err(AppError::InvalidInput(format!(
            "invalid task mode '{mode}'; expected auto|todo|dag"
        )));
    }
    let db = state.db.lock().await;
    db.update_session_task_mode(&id, normalized)
}

pub async fn get_session_task_state(
    state: &AppState,
    session_id: String,
) -> Result<Option<agent_core::db::models::SessionTaskState>> {
    let db = state.db.lock().await;
    db.load_session_task_state(&session_id)
}

pub async fn clear_session(state: &AppState, session_id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.clear_messages(&session_id)
}

pub async fn get_messages(state: &AppState, session_id: String) -> Result<Vec<DbMessage>> {
    let db = state.db.lock().await;
    db.get_messages(&session_id)
}

pub async fn get_session_turn_logs(
    state: &AppState,
    session_id: String,
) -> Result<Vec<agent_core::db::models::TurnLogSummary>> {
    let db = state.db.lock().await;
    db.list_turn_logs(&session_id)
}

pub async fn get_session_turn_log(
    state: &AppState,
    turn_id: String,
) -> Result<Option<agent_core::db::models::TurnLogRecord>> {
    let db = state.db.lock().await;
    db.get_turn_log(&turn_id)
}

pub async fn get_session_llm_traces(
    state: &AppState,
    turn_id: String,
) -> Result<Vec<agent_core::db::models::LlmTraceSummary>> {
    let db = state.db.lock().await;
    db.list_llm_traces(&turn_id)
}

pub async fn get_session_llm_trace(
    state: &AppState,
    id: String,
) -> Result<Option<agent_core::db::models::LlmTraceRecord>> {
    let db = state.db.lock().await;
    db.get_llm_trace(&id)
}

pub async fn save_request_context(
    state: &AppState,
    session_id: String,
    messages_json: String,
) -> Result<()> {
    let db = state.db.lock().await;
    db.save_request_context(&session_id, &messages_json)
}

pub async fn get_request_context(state: &AppState, session_id: String) -> Result<Option<String>> {
    let db = state.db.lock().await;
    db.get_request_context(&session_id)
}

fn spawn_lifecycle_hooks(state: &AppState, session_id: &str, model_id: &str) {
    let lifecycle = state.lifecycle.clone();
    let sid = session_id.to_string();
    let mid = model_id.to_string();
    tokio::spawn(async move {
        let _ = agent_features::session::lifecycle::titler::maybe_generate_title(
            &lifecycle, &sid, &mid,
        )
        .await;
    });

    let lifecycle2 = state.lifecycle.clone();
    let sid2 = session_id.to_string();
    let mid2 = model_id.to_string();
    let state_config = state.config.clone();
    tokio::spawn(async move {
        let context_window = {
            let config = state_config.lock().await;
            config
                .providers
                .iter()
                .flat_map(|provider| provider.models.iter())
                .find(|model| model.id == mid2)
                .and_then(|model| model.context_window)
                .map(|value| value as usize)
        };
        let _ = agent_features::session::lifecycle::summarizer::maybe_generate_summary(
            &lifecycle2,
            &sid2,
            &mid2,
            context_window,
        )
        .await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_finish_content_keeps_segment_text_and_only_emits_notice() {
        let notice = "本次执行已达到步数上限，任务尚未完成。可回复「继续」接着处理。";
        let (final_text, tail) = compose_finish_content("最后一段正文", notice, false);
        assert_eq!(final_text, format!("最后一段正文\n\n{notice}"));
        assert_eq!(tail, notice);

        let (final_text, tail) = compose_finish_content("", notice, false);
        assert_eq!(final_text, notice);
        assert_eq!(tail, notice);

        let (final_text, tail) = compose_finish_content("最终回答", "最终回答", true);
        assert_eq!(final_text, "最终回答");
        assert!(tail.is_empty());
    }

    fn db_message(role: &str, content: &str) -> DbMessage {
        DbMessage {
            id: Uuid::new_v4().to_string(),
            session_id: "session-test".to_string(),
            role: role.to_string(),
            content: content.to_string(),
            tool_calls: None,
            tool_call_id: None,
            tool_name: None,
            tokens: None,
            created_at: "2026-11-05T00:00:00Z".to_string(),
        }
    }

    fn model_ref(provider: &str, model: &str) -> crate::config::ModelRef {
        crate::config::ModelRef {
            provider: provider.to_string(),
            model_id: model.to_string(),
        }
    }

    #[test]
    fn resolution_priority_then_default_then_none() {
        let override_ = model_ref("a", "1");
        let persona = model_ref("b", "2");
        let session = model_ref("c", "3");
        let default = model_ref("d", "4");

        assert_eq!(
            resolve_model_ref(
                Some(&override_),
                Some(&persona),
                Some(&session),
                Some(&default)
            ),
            Some(override_)
        );
        assert_eq!(
            resolve_model_ref(None, None, None, Some(&default)),
            Some(default)
        );
        assert_eq!(resolve_model_ref(None, None, None, None), None);
    }

    #[test]
    fn tool_status_is_failed_when_tool_reports_error() {
        assert_eq!(tool_status(true), "failed");
    }

    #[test]
    fn tool_status_is_completed_when_tool_succeeds() {
        assert_eq!(tool_status(false), "completed");
    }

    #[test]
    fn emit_helpers_carry_session_id() {
        use agent_core::events::{EventSink, RecordingSink};

        let sink = Arc::new(RecordingSink::default());
        let events: Arc<dyn EventSink> = sink.clone();
        let ui = Ui {
            events,
            resource_dir: std::path::PathBuf::from("."),
        };

        emit_phase(&ui, "sess-emit", "thinking");
        emit_content(&ui, "sess-emit", "hello".to_string());
        emit_tool_status(
            &ui,
            "sess-emit",
            ToolCallEvent {
                id: "call-1".to_string(),
                name: "read".to_string(),
                status: "calling".to_string(),
                result: None,
                is_error: false,
                arguments: None,
            },
            Some("executing_tool"),
        );
        emit_done(&ui, "sess-emit", "done".to_string(), "completed");

        let emitted = sink.events();
        assert_eq!(emitted.len(), 4);
        for (topic, _, _, payload) in &emitted {
            assert_eq!(topic, "stream_chunk");
            assert_eq!(payload["session_id"], "sess-emit");
        }
        assert_eq!(emitted[3].3["done"], true);
    }

    #[test]
    fn intersect_ceiling_keeps_only_role_tools() {
        let ceiling = Some(vec!["read".to_string(), "shell".to_string()]);
        let allowed = vec!["Read".to_string(), "write".to_string()];
        assert_eq!(
            intersect_ceiling(ceiling, &allowed),
            Some(vec!["read".to_string()])
        );
        assert_eq!(
            intersect_ceiling(None, &allowed),
            Some(vec!["Read".to_string(), "write".to_string()])
        );
    }

    #[test]
    fn subagent_session_tools_narrow_to_its_agent_definition() {
        use agent_engine::agents_catalog::agent_def::{AgentDef, AgentMode, AgentSource};

        let mut session = test_session();
        session.kind = "subagent".to_string();
        session.agent_id = Some("reviewer".to_string());
        let catalog = AgentCatalog::from_defs(vec![AgentDef {
            id: "reviewer".to_string(),
            description: "审阅代码".to_string(),
            mode: AgentMode::Subagent,
            model: None,
            system: String::new(),
            tools: Some(vec!["read".to_string()]),
            skills: None,
            mcp_servers: None,
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Project(std::path::PathBuf::from("agents/reviewer.md")),
            disabled: false,
        }]);

        assert_eq!(
            resolve_allowed_tools(&session, Some(&catalog)),
            Some(vec!["read".to_string()]),
            "子会话只能使用 agent 定义里声明的工具"
        );
    }

    fn reviewer_def(
        model: Option<agent_engine::agents_catalog::agent_def::ModelSpec>,
        steps: Option<usize>,
        system: &str,
        tools: Option<Vec<String>>,
        skills: Option<Vec<String>>,
    ) -> AgentDef {
        use agent_engine::agents_catalog::agent_def::{AgentMode, AgentSource};

        AgentDef {
            id: "reviewer".to_string(),
            description: "审阅代码".to_string(),
            mode: AgentMode::Subagent,
            model,
            system: system.to_string(),
            tools,
            skills,
            mcp_servers: None,
            permissions: Vec::new(),
            steps,
            hidden: false,
            color: None,
            source: AgentSource::Project(std::path::PathBuf::from("agents/reviewer.md")),
            disabled: false,
        }
    }

    fn subagent_session_with_brief(agent_id: &str, brief: Option<&str>) -> DbSession {
        let mut session = test_session();
        session.kind = "subagent".to_string();
        session.agent_id = Some(agent_id.to_string());
        session.subagent_brief = brief.map(str::to_string);
        session
    }

    #[test]
    fn subagent_setup_resolves_definition_model_and_cap() {
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(
            Some(agent_engine::agents_catalog::agent_def::ModelSpec {
                provider: "test".to_string(),
                model: "reviewer-model".to_string(),
                variant: None,
            }),
            Some(6),
            "你是审阅者",
            Some(vec![
                "read".to_string(),
                "grep".to_string(),
                "shell".to_string(),
            ]),
            Some(vec!["skill-a".to_string()]),
        )]);
        let brief = serde_json::to_string(&SubagentBrief {
            goal: "审阅 session.rs".to_string(),
            constraints: vec!["只看错误处理".to_string()],
            deliverable: Some("按文件列出问题".to_string()),
        })
        .expect("brief json");
        let session = subagent_session_with_brief("reviewer", Some(&brief));

        let setup = resolve_subagent_setup(Some(&catalog), &session).expect("setup");

        assert_eq!(setup.brief_source, "brief");
        assert_eq!(setup.model_id.as_deref(), Some("reviewer-model"));
        assert_eq!(setup.max_iterations, Some(6));
        assert_eq!(setup.skills, vec!["skill-a".to_string()]);
    }

    #[test]
    fn subagent_setup_without_brief_falls_back_to_prompt() {
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(None, None, "", None, None)]);
        let session = subagent_session_with_brief("reviewer", None);

        let setup = resolve_subagent_setup(Some(&catalog), &session).expect("setup");

        assert_eq!(setup.brief_source, "prompt_fallback");
        assert_eq!(setup.model_id, None);
        assert_eq!(setup.max_iterations, None);
        assert!(setup.skills.is_empty());
    }

    #[test]
    fn subagent_setup_fails_closed_without_known_agent() {
        let catalog = AgentCatalog::from_defs(Vec::new());
        let session = subagent_session_with_brief("ghost", None);

        assert!(resolve_subagent_setup(Some(&catalog), &session).is_err());
        let missing_agent = subagent_session_with_brief("", None);
        assert!(
            resolve_subagent_setup(Some(&catalog), &missing_agent).is_err(),
            "没有 agent_id 的子会话不能执行"
        );
        assert!(resolve_subagent_setup(None, &session).is_err());
    }

    #[test]
    fn subagent_tools_intersect_agent_definition() {
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(
            None,
            None,
            "",
            Some(vec!["Read".to_string()]),
            None,
        )]);
        let mut session = subagent_session_with_brief("reviewer", None);
        session.config = SessionConfig {
            enabled_tools: Some(vec!["read".to_string(), "shell".to_string()]),
        };

        assert_eq!(
            resolve_allowed_tools(&session, Some(&catalog)),
            Some(vec!["read".to_string()]),
            "agent.tools 只在会话勾选边界内收窄"
        );
    }

    #[test]
    fn subagent_turn_budget_takes_min_of_harness_and_agent_cap() {
        let session = subagent_session_with_brief("reviewer", None);
        let with_cap = |cap: Option<usize>| {
            AgentCatalog::from_defs(vec![reviewer_def(None, cap, "", None, None)])
        };

        assert_eq!(
            subagent_turn_budget(10, &session, Some(&with_cap(None))),
            10
        );
        assert_eq!(
            subagent_turn_budget(10, &session, Some(&with_cap(Some(3)))),
            3
        );
        assert_eq!(
            subagent_turn_budget(2, &session, Some(&with_cap(Some(9)))),
            2
        );
        assert_eq!(
            subagent_turn_budget(10, &session, Some(&with_cap(Some(0)))),
            1,
            "预算 0 按 1 处理，避免工具循环空转"
        );
    }

    #[test]
    fn subagent_system_prompt_prefers_agent_definition() {
        let prompts = agent_core::prompts::builtin_catalog();
        let catalog =
            AgentCatalog::from_defs(vec![reviewer_def(None, None, "你是审阅者", None, None)]);
        let mut session = subagent_session_with_brief("reviewer", None);
        session.system_prompt = Some("会话提示".to_string());

        assert_eq!(
            resolve_system_prompt(Some(&catalog), &prompts, &session),
            "你是审阅者"
        );

        let mut unknown = session.clone();
        unknown.agent_id = Some("ghost".to_string());
        assert_eq!(
            resolve_system_prompt(Some(&catalog), &prompts, &unknown),
            "会话提示",
            "目录里查不到时回退会话配置"
        );

        let mut primary = session.clone();
        primary.kind = "primary".to_string();
        assert_eq!(
            resolve_system_prompt(Some(&catalog), &prompts, &primary),
            "会话提示",
            "主会话不读 agent 定义"
        );
    }

    #[test]
    fn subagent_setup_reads_skills_and_prompt_appends_appendix() {
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(
            None,
            None,
            "你是审阅者",
            None,
            Some(vec!["skill-a".to_string()]),
        )]);
        let session = subagent_session_with_brief("reviewer", None);

        let setup = resolve_subagent_setup(Some(&catalog), &session).expect("setup");
        assert_eq!(setup.skills, vec!["skill-a".to_string()]);

        assert_eq!(
            append_skill_appendix("你是审阅者", Some("[skill: skill-a]")),
            "你是审阅者\n\n[skill: skill-a]"
        );
        assert_eq!(append_skill_appendix("只有提示", None), "只有提示");
    }

    fn tool_call(id: &str, name: &str, args: serde_json::Value) -> rig::message::ToolCall {
        use rig::message::{ToolCall, ToolFunction, ToolName};
        ToolCall::from_wire(
            id.to_string(),
            ToolFunction::new(ToolName::new(name).expect("合法工具名"), args),
        )
    }

    fn tool_result_message(id: &str, name: &str, content: &str) -> Message {
        use rig::message::{CallId, ToolName};
        Message::tool_result(
            CallId::from_wire(id.to_string()),
            ToolName::new(name).expect("合法工具名"),
            content.to_string(),
        )
    }

    #[test]
    fn transcript_rows_keep_assistant_tool_tool_order() {
        use rig::message::{AssistantContent, AssistantMessage};

        let messages = vec![
            Message::Assistant(AssistantMessage::new(vec![
                AssistantContent::text("let me compute"),
                AssistantContent::ToolCall(tool_call(
                    "call_1",
                    "calculator",
                    serde_json::json!({ "expression": "1 + 1" }),
                )),
            ])),
            tool_result_message("call_1", "calculator", "{\"result\":2}"),
            Message::assistant("答案是 2"),
        ];

        let rows = transcript_rows("s1", &messages);
        let roles: Vec<&str> = rows.iter().map(|row| row.role.as_str()).collect();
        assert_eq!(roles, vec!["assistant", "tool", "assistant"]);

        assert!(rows[0]
            .tool_calls
            .as_deref()
            .unwrap_or_default()
            .contains("call_1"));
        assert_eq!(rows[1].tool_name.as_deref(), Some("calculator"));
        assert_eq!(rows[1].tool_call_id.as_deref(), Some("call_1"));
    }

    #[test]
    fn history_restores_tool_call_and_real_tool_name() {
        use rig::message::{AssistantContent, UserContent};

        let mut assistant = db_message("assistant", "let me compute");
        assistant.tool_calls = Some(
            serde_json::to_string(&vec![tool_call(
                "call_1",
                "calculator",
                serde_json::json!({ "expression": "1 + 1" }),
            )])
            .expect("序列化工具调用"),
        );

        let mut tool = db_message("tool", "{\"result\":2}");
        tool.tool_call_id = Some("call_1".to_string());
        tool.tool_name = Some("calculator".to_string());

        let restored = history_messages(&[assistant, tool]);

        assert_eq!(restored.len(), 2);
        match &restored[0] {
            Message::Assistant(message) => assert!(message.content.iter().any(|item| {
                matches!(item, AssistantContent::ToolCall(call) if call.id.to_string() == "call_1")
            })),
            other => panic!("第一条应为 assistant: {:?}", other),
        }
        match &restored[1] {
            Message::User { content } => {
                let result = content
                    .iter()
                    .find_map(|item| match item {
                        UserContent::ToolResult(result) => Some(result),
                        _ => None,
                    })
                    .expect("应含工具结果");
                assert_eq!(result.name.to_string(), "calculator");
            }
            other => panic!("第二条应为 user(tool_result): {:?}", other),
        }
    }

    #[test]
    fn orphan_tool_row_is_skipped() {
        let mut orphan = db_message("tool", "stale result");
        orphan.tool_call_id = Some("missing-call".to_string());
        orphan.tool_name = Some("calculator".to_string());

        assert!(history_messages(&[orphan]).is_empty());
    }

    fn test_session() -> DbSession {
        DbSession {
            id: "session-1".to_string(),
            title: "session".to_string(),
            model_id: "test-model".to_string(),
            provider: "test".to_string(),
            system_prompt: None,
            persona_id: None,
            config: Default::default(),
            title_source: "manual".to_string(),
            archived: false,
            created_at: "2026-11-09T00:00:00Z".to_string(),
            updated_at: "2026-11-09T00:00:00Z".to_string(),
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
    fn fast_scaffold_injected_only_for_long_message() {
        let catalog = agent_core::prompts::builtin_catalog();
        assert!(fast_reasoning_scaffold(&catalog, "短消息").is_none());
        assert!(fast_reasoning_scaffold(&catalog, &"a".repeat(FAST_SCAFFOLD_MIN_CHARS)).is_some());
    }

    #[tokio::test]
    async fn pending_todos_reads_unfinished_items_from_session_task_state() {
        use crate::state::{AppState, Paths};

        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::new(
            Arc::new(agent_core::events::RecordingSink::default()),
            Paths {
                data_dir: dir.path().join("data"),
                config_dir: dir.path().join("config"),
                resource_dir: dir.path().join("resource"),
            },
        )
        .expect("state");
        let project_id = git_project_id(&state, &dir.path().join("repo")).await;
        let session = create_session(
            &state,
            "t".into(),
            "test-model".into(),
            String::new(),
            None,
            None,
            Some(project_id),
            None,
        )
        .await
        .expect("session");
        {
            let db = state.db.lock().await;
            db.upsert_session_task_state(&agent_core::db::models::SessionTaskState {
                session_id: session.id.clone(),
                mode: "todo".to_string(),
                payload: r#"{"kind":"todo","todos":[{"id":"1","content":"跑测试","status":"pending"},{"id":"2","content":"改代码","status":"completed"}]}"#.to_string(),
                updated_at: "2026-12-15T00:00:00Z".to_string(),
            })
            .expect("upsert task state");
        }
        assert_eq!(pending_todos(&state, &session.id).await, vec!["跑测试"]);
        assert!(pending_todos(&state, "missing-session").await.is_empty());
    }

    fn task_test_state() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::new(
            Arc::new(agent_core::events::RecordingSink::default()),
            crate::state::Paths {
                data_dir: dir.path().join("data"),
                config_dir: dir.path().join("config"),
                resource_dir: dir.path().join("resource"),
            },
        )
        .expect("state");
        (dir, state)
    }

    async fn git_project_id(state: &AppState, repo_dir: &std::path::Path) -> String {
        std::fs::create_dir_all(repo_dir).expect("repo dir");
        let run = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(repo_dir)
                .args(args)
                .output()
                .expect("run git");
            assert!(
                output.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&output.stderr)
            );
        };
        run(&["init", "-b", "main"]);
        run(&["config", "user.name", "Test"]);
        run(&["config", "user.email", "test@example.com"]);
        std::fs::write(repo_dir.join("README.md"), "init\n").expect("write readme");
        run(&["add", "-A"]);
        run(&["commit", "-m", "init"]);
        crate::project::create_project(
            state,
            "test-project".to_string(),
            repo_dir.to_string_lossy().into_owned(),
        )
        .await
        .expect("project")
        .id
    }

    fn task_test_turn(state: &AppState, task_mode: &str) -> PreparedTurn {
        let mut session = test_session();
        session.task_mode = task_mode.to_string();
        PreparedTurn {
            session,
            tools_enabled: true,
            allowed_tools: None,
            workspace: None,
            model_id: "test-model".to_string(),
            temperature: None,
            fast_messages: Vec::new(),
            user_content: "test".to_string(),
            turn_id: "turn-task-test".to_string(),
            prompt_catalog: state.prompt_catalog(),
        }
    }

    #[derive(Default)]
    struct RecordingTaskStore {
        saves: std::sync::Mutex<Vec<(String, TaskMode, String)>>,
    }

    #[async_trait::async_trait]
    impl agent_engine::tools::task::TaskStateStore for RecordingTaskStore {
        async fn save(
            &self,
            session_id: &str,
            mode: TaskMode,
            payload: &str,
        ) -> std::result::Result<(), String> {
            self.saves
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push((session_id.to_string(), mode, payload.to_string()));
            Ok(())
        }
    }

    struct NeverDagRunner;

    #[async_trait::async_trait]
    impl agent_engine::tools::task_executor::TaskExecutor for NeverDagRunner {
        async fn run(
            &self,
            _plan: agent_engine::tools::task_executor::TaskPlan,
        ) -> std::result::Result<agent_engine::tools::task_executor::TaskRunOutcome, String>
        {
            Err("runner should not be invoked".to_string())
        }
    }

    #[tokio::test]
    async fn task_tool_entries_auto_injects_both_tools() {
        let (_dir, state) = task_test_state();
        let turn = task_test_turn(&state, "auto");
        let entries = task_tool_entries(&state, &turn, 10, 200).expect("auto 应注入任务工具");
        let names: Vec<String> = entries.iter().map(|entry| entry.name()).collect();
        assert_eq!(
            names,
            vec![
                "todo_write".to_string(),
                "plan_dag".to_string(),
                "ask_user".to_string()
            ]
        );
    }

    #[tokio::test]
    async fn task_tool_entries_pinned_injects_single_tool() {
        let (_dir, state) = task_test_state();

        let todo_turn = task_test_turn(&state, "todo");
        let todo_entries =
            task_tool_entries(&state, &todo_turn, 10, 200).expect("todo 应注入 todo_write");
        let todo_names: Vec<String> = todo_entries.iter().map(|entry| entry.name()).collect();
        assert_eq!(
            todo_names,
            vec!["todo_write".to_string(), "ask_user".to_string()]
        );

        let dag_turn = task_test_turn(&state, "dag");
        let dag_entries =
            task_tool_entries(&state, &dag_turn, 10, 200).expect("dag 应注入 plan_dag");
        let dag_names: Vec<String> = dag_entries.iter().map(|entry| entry.name()).collect();
        assert_eq!(
            dag_names,
            vec!["plan_dag".to_string(), "ask_user".to_string()]
        );
    }

    #[tokio::test]
    async fn task_tool_entries_subagent_has_no_ask_user() {
        let (_dir, state) = task_test_state();
        let mut subagent = task_test_turn(&state, "todo");
        subagent.session.kind = "subagent".to_string();
        assert!(task_tool_entries(&state, &subagent, 10, 200).is_none());
    }

    #[tokio::test]
    async fn task_tool_entries_disabled_for_subagent_or_tools_off() {
        let (_dir, state) = task_test_state();

        let mut subagent = task_test_turn(&state, "auto");
        subagent.session.kind = "subagent".to_string();
        assert!(task_tool_entries(&state, &subagent, 10, 200).is_none());

        let mut tools_off = task_test_turn(&state, "auto");
        tools_off.tools_enabled = false;
        assert!(task_tool_entries(&state, &tools_off, 10, 200).is_none());
    }

    #[tokio::test]
    async fn update_session_task_mode_accepts_dag() {
        let (dir, state) = task_test_state();
        let project_id = git_project_id(&state, &dir.path().join("repo")).await;
        let session = create_session(
            &state,
            "t".into(),
            "test-model".into(),
            String::new(),
            None,
            None,
            Some(project_id),
            None,
        )
        .await
        .expect("session");

        update_session_task_mode(&state, session.id.clone(), "dag".into())
            .await
            .expect("应接受 dag");
        let stored = {
            let db = state.db.lock().await;
            db.get_session(&session.id)
                .expect("查询会话")
                .expect("会话应存在")
        };
        assert_eq!(stored.task_mode, "dag");

        let err = update_session_task_mode(&state, session.id.clone(), "bogus".into())
            .await
            .expect_err("非法模式应报错");
        assert!(err.to_string().contains("auto|todo|dag"), "err={err}");
    }

    #[tokio::test]
    async fn dag_and_todo_share_turn_lock() {
        let store = Arc::new(RecordingTaskStore::default());
        let turn_state = Arc::new(agent_engine::tools::task::TaskTurn::new(
            "session-1",
            store.clone(),
        ));
        let runner: Arc<dyn agent_engine::tools::task_executor::TaskExecutor> =
            Arc::new(NeverDagRunner);
        let broker = Arc::new(agent_engine::clarify::ClarificationBroker::new(Arc::new(
            agent_core::events::RecordingSink::default(),
        )));
        let entries = build_task_tool_entries(
            TaskMode::Auto,
            turn_state,
            Some(runner),
            None,
            Some(broker),
            "session-1",
        )
        .expect("应注入任务工具");
        let todo = entries
            .iter()
            .find(|entry| entry.name() == "todo_write")
            .expect("todo_write 条目");
        let dag = entries
            .iter()
            .find(|entry| entry.name() == "plan_dag")
            .expect("plan_dag 条目");

        todo.tool
            .run(serde_json::json!({
                "todos": [{"id": "1", "content": "步骤", "status": "pending"}]
            }))
            .await
            .expect("todo_write 首次调用应成功");

        let err = dag
            .tool
            .run(serde_json::json!({
                "rationale": "r",
                "nodes": [{"id": "a", "role": "editor", "instruction": "do"}],
                "edges": []
            }))
            .await
            .expect_err("同一回合已被 todo 锁定，plan_dag 必须拒绝");
        assert!(
            err.to_string().contains("任务模式已锁定为 'todo'"),
            "err={err}"
        );
    }

    #[tokio::test]
    async fn workspaces_follow_session_worktree() {
        let (dir, state) = task_test_state();
        let project_root = dir.path().join("project");
        let worktree = dir.path().join("worktree");
        std::fs::create_dir_all(&project_root).expect("project dir");
        std::fs::create_dir_all(&worktree).expect("worktree dir");
        let project = crate::project::create_project(
            &state,
            "p".into(),
            project_root.to_string_lossy().into_owned(),
        )
        .await
        .expect("project");

        let mut session = test_session();
        session.project_id = Some(project.id);
        assert_eq!(
            resolve_workspace(&state, &session).await,
            Some(project_root.clone()),
            "无 worktree 时回退项目路径"
        );

        session.worktree_path = Some(worktree.to_string_lossy().into_owned());
        assert_eq!(
            resolve_workspace(&state, &session).await,
            Some(worktree.clone()),
            "有 worktree 时优先 worktree"
        );

        std::fs::remove_dir_all(&worktree).expect("remove worktree");
        assert_eq!(
            resolve_workspace(&state, &session).await,
            Some(project_root),
            "worktree 目录不存在时回退项目路径"
        );
    }
}
