//! 会话 IPC 命令：会话 CRUD、消息收发与「回合」装配。
//!
//! 这里是整个应用最核心的对外接口。两个发送入口共用
//! [`prepare_turn`] 完成路由、模型解析与提示词组装，再按
//! 直接走 fast 执行路径——流式与非流式的区别
//! 只在于是否把中间过程 emit 给前端。
//!
//! 边界：本模块负责「一个回合」的编排，具体推理在 `agent::fast_loop` 与
//! `agent::orchestrator`；本模块不实现工具、不直接调用 LLM provider。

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
use agent_core::db::models::{Message as DbMessage, Session as DbSession};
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

mod lifecycle;
mod prompt;
mod harness;
mod turn;

pub(crate) use harness::*;
pub(crate) use prompt::*;

pub use lifecycle::{
    archive_session, delete_session, get_session, list_archived_sessions, session_delete_risk,
    ArchiveOutcome, SessionDeleteRisk,
};
pub use turn::{cancel_session, send_message, send_message_stream};

/// 回合执行路径标签：持久化与协议字段兼容值，勿改为其他字面量。
pub(crate) const TURN_PATH_FAST: &str = "fast";

/// 解析持久化的工具调用 JSON（`[{id, name, arguments}]` 或 Rig 的 ToolCall 形态）。
fn parse_tool_calls(raw: Option<&str>) -> Vec<rig::message::ToolCall> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<rig::message::ToolCall>>(raw).unwrap_or_default()
}

/// 把数据库消息还原成 Rig 的对话消息。
///
/// - assistant 行还原 `AssistantContent::ToolCall`；
/// - tool 行用真实工具名还原 `Message::tool_result`；
/// - 没有对应 assistant 调用的 tool 行直接跳过（旧数据可能残留孤立行）；
/// - user / system 原样还原。
fn history_messages(messages: &[DbMessage]) -> Vec<Message> {
    use rig::message::{AssistantContent, AssistantMessage, CallId, ToolName};
    use std::collections::HashSet;

    let mut out: Vec<Message> = Vec::new();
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
                    out.push(Message::Assistant(AssistantMessage::new(content)));
                }
            }
            "tool" => {
                let Some(call_id) = message.tool_call_id.clone() else {
                    continue;
                };
                // 孤立的工具结果无法对应任何调用，喂给模型只会报错。
                if !pending_calls.remove(&call_id) {
                    continue;
                }
                let name = message
                    .tool_name
                    .clone()
                    .unwrap_or_else(|| "tool".to_string());
                if let Ok(name) = ToolName::new(name) {
                    out.push(Message::tool_result(
                        CallId::from_wire(call_id),
                        name,
                        message.content.clone(),
                    ));
                }
            }
            "system" => out.push(Message::system(message.content.clone())),
            _ => out.push(Message::user(message.content.clone())),
        }
    }

    out
}

/// 把一轮 transcript 展开成待落库的消息行。
///
/// 只遍历 **content 变体**：`Assistant` 行写文本 + `tool_calls`；`User` 里的
/// `ToolResult` 写 `role="tool"` 行；本轮 prompt / 重问反馈跳过。
#[allow(dead_code)]
fn transcript_rows(session_id: &str, messages: &[Message]) -> Vec<DbMessage> {
    use rig::message::{AssistantContent, UserContent};

    let mut rows: Vec<DbMessage> = Vec::new();
    // 同一轮的多行几乎同时创建；给每行加一点微秒偏移，保证
    // `ORDER BY created_at` 还原出 transcript 的顺序。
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

/// 把 transcript 行按顺序写入数据库；单行失败只记日志，不中断整轮。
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

/// 结束一个长时间无活动的回合（异常退出残留），避免会话永久卡在 busy。
///
/// 返回被结束的回合 id；没有可清理的回合时返回 `None`。
pub(crate) async fn settle_stale_turn(state: &AppState, session_id: &str) -> Option<String> {
    /// 超过这个空闲时长就视为残留；正常执行中的回合会不断产生日志。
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

/// 组装一条用户消息行；拆解与发送入口共用同一构造，避免字段漂移。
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

/// 组装一条最终的 assistant 行（transcript 为空时的兜底）。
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

/// 写入提示词的记忆条数（与 fast 路径保持一致）。
const MEMORY_PROMPT_LIMIT: i64 = 5;

/// 新建会话。
///
/// 会话必须绑定项目，并从项目当前分支与 HEAD 建立独立 worktree 与会话分支
/// `ai/<id>`。`persona_id` 为 `None` 时表示不绑定人设。返回值是
/// **落库后重新读取**的行。
pub async fn create_session(
    state: &AppState,
    title: String,
    model_id: String,
    provider: String,
    system_prompt: Option<String>,
    persona_id: Option<String>,
    project_id: Option<String>,
) -> Result<DbSession> {
    let project_id = project_id
        .ok_or_else(|| AppError::InvalidInput("session must bind a project".to_string()))?;

    // 先读项目路径，再在锁外完成 Git 准备，避免长时间占用数据库锁。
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
    let base_branch = git
        .current_branch()?
        .ok_or_else(|| AppError::Workspace("cannot resolve current branch".to_string()))?;
    let base_commit = git
        .head()?
        .ok_or_else(|| AppError::Workspace("repository has no commits".to_string()))?;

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
        config: None,
        title_source: String::from("manual"),
        archived: false,
        created_at: now.clone(),
        updated_at: now,
        mode: "chat".to_string(),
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
    };

    {
        let db = state.db.lock().await;
        if let Err(error) = db.create_session(&sess) {
            // 落库失败：尽力回滚 worktree 与分支，不覆盖原始错误。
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

/// 子代理会话只在父会话内查看，不出现在任何主列表。
fn is_subagent(session: &DbSession) -> bool {
    session.kind == "subagent"
}

/// 列出会话，默认不含已归档；子代理子会话永远不返回。
///
/// - `include_archived`：`Some(true)` 时连同归档会话一起返回，`None`/`false` 只返回未归档。
/// - `project_id`：`Some(id)` 时只返回该项目下的会话，`None` 表示不按项目过滤。
pub async fn list_sessions(
    state: &AppState,
    include_archived: Option<bool>,
    project_id: Option<String>,
) -> Result<Vec<DbSession>> {
    let db = state.db.lock().await;
    let all = if let Some(pid) = project_id {
        db.get_sessions_by_project(&pid)?
    } else {
        db.list_sessions()?
    };
    let all: Vec<DbSession> = all.into_iter().filter(|s| !is_subagent(s)).collect();
    if include_archived.unwrap_or(false) {
        Ok(all)
    } else {
        Ok(all.into_iter().filter(|s| !s.archived).collect())
    }
}

/// 子会话列表项：会话字段平铺，附加该子会话当前是否有后台任务在跑。
#[derive(Debug, Clone, Serialize)]
pub struct ChildSessionInfo {
    #[serde(flatten)]
    pub session: DbSession,
    pub running: bool,
}

/// 列出某个父会话的全部子会话（按创建时间升序），并标注运行状态。
///
/// 父会话不存在或没有子会话时返回空数组，不报错。
pub async fn list_child_sessions(
    state: &AppState,
    parent_session_id: String,
) -> Result<Vec<ChildSessionInfo>> {
    let children = {
        let db = state.db.lock().await;
        db.child_sessions(&parent_session_id)?
    };
    Ok(children
        .into_iter()
        .map(|session| ChildSessionInfo {
            running: state.background.is_running(&session.id),
            session,
        })
        .collect())
}


/// 修改会话标题（会同时把 `title_source` 标记为手动）。
pub async fn update_session_title(state: &AppState, id: String, title: String) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_title(&id, &title)
}

/// 修改会话使用的模型 id。
pub async fn update_session_model(
    state: &AppState,
    id: String,
    provider: String,
    model_id: String,
) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_model(&id, &provider, &model_id)
}

/// 覆盖会话的系统提示词。传空串表示回到内置默认提示词。
pub async fn update_session_system_prompt(
    state: &AppState,
    id: String,
    system_prompt: String,
) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_system_prompt(&id, &system_prompt)
}

/// 覆盖会话的 JSON 配置（当前用于 `enabled_tools` 勾选免确认列表）。
///
/// `config` 是序列化后的 JSON 字符串，后端不校验结构，读取方按需解析。
pub async fn update_session_config(state: &AppState, id: String, config: String) -> Result<()> {
    let db = state.db.lock().await;
    db.update_session_config(&id, &config)
}

/// 修改会话任务模式；只接受 `auto` / `todo` / `dag`。
///
/// 手动选择优先于模型自选：写入后下一回合直接按该模式锁定工具与提示片段，
/// 进行中的回合不受影响。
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

/// 读取会话当前任务状态；没有记录返回 `None`。
///
/// 载荷是工具写入的 JSON 字符串，前端自行解析；这里不做结构校验，
/// 以免旧版本写入的载荷因 schema 演进读不出来。
pub async fn get_session_task_state(
    state: &AppState,
    session_id: String,
) -> Result<Option<agent_core::db::models::SessionTaskState>> {
    let db = state.db.lock().await;
    db.load_session_task_state(&session_id)
}

/// 清空会话内的全部消息，保留会话本身。
pub async fn clear_session(state: &AppState, session_id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.clear_messages(&session_id)
}


/// 按时间顺序读取会话的全部消息，供聊天窗口回填历史。
pub async fn get_messages(state: &AppState, session_id: String) -> Result<Vec<DbMessage>> {
    let db = state.db.lock().await;
    db.get_messages(&session_id)
}

/// 列出某会话的历史回合摘要（按开始时间倒序，最新在前）。
pub async fn get_session_turn_logs(
    state: &AppState,
    session_id: String,
) -> Result<Vec<agent_core::db::models::TurnLogSummary>> {
    let db = state.db.lock().await;
    db.list_turn_logs(&session_id)
}

/// 读取单个回合的完整日志；不存在时返回 `None`。
pub async fn get_session_turn_log(
    state: &AppState,
    turn_id: String,
) -> Result<Option<agent_core::db::models::TurnLogRecord>> {
    let db = state.db.lock().await;
    db.get_turn_log(&turn_id)
}

/// 列出某回合的全部 LLM 调用摘要，按调用序号升序。
pub async fn get_session_llm_traces(
    state: &AppState,
    turn_id: String,
) -> Result<Vec<agent_core::db::models::LlmTraceSummary>> {
    let db = state.db.lock().await;
    db.list_llm_traces(&turn_id)
}

/// 读取单次 LLM 调用的完整原文；不存在时返回 `None`。
pub async fn get_session_llm_trace(
    state: &AppState,
    id: String,
) -> Result<Option<agent_core::db::models::LlmTraceRecord>> {
    let db = state.db.lock().await;
    db.get_llm_trace(&id)
}

/// 覆盖保存「上一次请求上下文」的调试快照（key 为 `request_ctx:<session_id>`）。
///
/// 仅用于排查提示词问题，不参与推理。
pub async fn save_request_context(
    state: &AppState,
    session_id: String,
    messages_json: String,
) -> Result<()> {
    let db = state.db.lock().await;
    db.set_setting(&format!("request_ctx:{}", session_id), &messages_json)
}

/// 读取调试用的请求上下文快照；从未保存过时返回 `None`。
pub async fn get_request_context(state: &AppState, session_id: String) -> Result<Option<String>> {
    let db = state.db.lock().await;
    db.get_setting(&format!("request_ctx:{}", session_id))
}



/// 异步触发回合后的生命周期钩子：自动标题与自动摘要。
///
/// 两者都是尽力而为：失败只丢弃结果，不影响已经返回给用户的回复。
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
    tokio::spawn(async move {
        let _ = agent_features::session::lifecycle::summarizer::maybe_generate_summary(
            &lifecycle2,
            &sid2,
            &mid2,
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
        // 没有既有上限时，角色集合本身成为上限。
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

    /// 子代理测试用 agent 定义；id 固定 `reviewer`。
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
        session.config = Some(r#"{"enabled_tools":["read","shell"]}"#.to_string());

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
    // ── task 6：transcript 落库与历史还原 ────────────────────────────────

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
            config: None,
            title_source: "manual".to_string(),
            archived: false,
            created_at: "2026-11-09T00:00:00Z".to_string(),
            updated_at: "2026-11-09T00:00:00Z".to_string(),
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
        }
    }

    #[test]
    fn fast_scaffold_injected_only_for_long_message() {
        let catalog = agent_core::prompts::builtin_catalog();
        assert!(fast_reasoning_scaffold(&catalog, "短消息").is_none());
        assert!(fast_reasoning_scaffold(&catalog, &"a".repeat(FAST_SCAFFOLD_MIN_CHARS)).is_some());
    }

    /// 待办解析：从会话任务状态载荷中取出 pending/in_progress 项。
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

    /// 在 `repo_dir` 下建一个已初始化 Git 的项目，返回其 id（供 create_session 绑定）。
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

    /// 构造最简回合输入，仅覆盖任务工具注入所需字段。
    fn task_test_turn(state: &AppState, task_mode: &str) -> PreparedTurn {
        let mut session = test_session();
        session.task_mode = task_mode.to_string();
        PreparedTurn {
            session,
            tools_enabled: true,
            allowed_tools: None,
            workspace: None,
            model_id: "test-model".to_string(),
            fast_messages: Vec::new(),
            user_content: "test".to_string(),
            turn_id: "turn-task-test".to_string(),
            prompt_catalog: state.prompt_catalog(),
        }
    }

    /// 只记录保存调用的任务存储。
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

    /// 不应被调用的 DAG 执行器替身。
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

    /// 规划回合注入 `ask_user` 时，子代理会话仍不暴露任何任务工具。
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
        // todo 不注入执行器：本测试只验证两工具共享模式锁。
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

    /// 任务 3：工作区根优先取会话 worktree，目录缺失时回退项目路径。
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
