//! 会话 IPC 命令：会话 CRUD、消息收发与「回合」装配。
//!
//! 这里是整个应用最核心的对外接口。两个发送入口共用
//! [`prepare_turn`] 完成路由、模型解析与提示词组装，再按
//! [`PathSelection`] 分派到 fast / deep 两条执行路径——流式与非流式的区别
//! 只在于是否把中间过程 emit 给前端。
//!
//! 边界：本模块负责「一个回合」的编排，具体推理在 `agent::fast_loop` 与
//! `agent::orchestrator`；本模块不实现工具、不直接调用 LLM provider。

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde::Serialize;
use tokio::sync::Mutex;
use uuid::Uuid;

use agent_engine::fast_loop::{SegmentEnd, StreamEvent, ToolLoop};
use agent_engine::workers::agent_def::AgentCatalog;
use agent_engine::workers::profile::{effective_tools_for_role, AgentProfile};
use agent_engine::orchestrator::plan_types::{
    append_verify_step, CompletedStep, ExecutionHandle, ExecutionLogEntry, PlanBudget, PlanFailure,
    PlanProgressEvent, PlanRunMode,
};
use agent_engine::orchestrator::planner::LlmPlanner;
use agent_engine::orchestrator::runtime::ExecutionRuntime;
/// 会话领域绑定模式：无领域。
pub const MODE_NONE: &str = "none";
/// 会话领域绑定模式：固定到某领域。
pub const MODE_PINNED: &str = "pinned";
use crate::state::AppState;
use crate::turn_harness::{
    build_continuation_briefing, next_segment_messages, HarnessBudget, HarnessDecision,
    HarnessTracker, SegmentSummary,
};
use crate::ui::Ui;
use agent_core::db::models::{Message as DbMessage, Session as DbSession};
use agent_core::db::repository::Database;
use agent_core::error::{AppError, Result};
use agent_core::ipc::{StreamChunk, ToolCallEvent};
use agent_core::llm_trace::TraceCtx;
use agent_core::task_mode::TaskMode;
use agent_features::persona::{PersonaInfo, PersonaResolution};
use agent_llm::intent::{
    count_file_like_tokens, select_path, DecisionEvidence, DecisionSource, Decomposition,
    ExecutionPolicy, IntentCandidate, PathSelection, RouteContext, TaskShape,
};
use agent_llm::prompt::{compose, Fragment, PromptBudget};
use rig::completion::Message;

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

    let turn_id = state.turn_logs.stale_turn_for_session(session_id, MAX_IDLE)?;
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
fn assistant_row(session_id: &str, content: String) -> DbMessage {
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

/// 交给 planner 的上下文块字符上限。
const DEEP_CONTEXT_CHAR_LIMIT: usize = 4000;
/// 深度路径纳入上下文的持久化消息条数。
const DEEP_CONTEXT_MESSAGE_LIMIT: usize = 6;
/// 写入提示词的记忆条数（与 fast 路径保持一致）。
const MEMORY_PROMPT_LIMIT: i64 = 5;
/// 路由只看最近 6 条历史，更早的对话不参与分类。
const ROUTE_HISTORY_LIMIT: usize = 6;

/// 提示词片段优先级：数字越大越先被裁掉。
/// 系统提示词与人设是安全/身份底线，标记为不可裁；意图上下文先于它们被裁。
const PRIORITY_SESSION: i32 = 10;
const PRIORITY_PERSONA: i32 = 20;
const PRIORITY_INTENT: i32 = 30;

/// 新建会话。
///
/// `persona_id` / `project_id` 为 `None` 时表示不绑定。会话创建时**不**自动
/// 绑定全局活跃领域：领域必须由用户在发送首条消息前显式选择。返回值是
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
    let db = state.db.lock().await;
    let (intent_domain_id, intent_domain_mode) = initial_intent_binding();

    let now = Utc::now().to_rfc3339();
    let sess = DbSession {
        id: Uuid::new_v4().to_string(),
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
        execution_status: r#"{"type":"idle"}"#.to_string(),
        active_plan_id: None,
        project_id,
        intent_domain_id,
        intent_domain_mode: intent_domain_mode.to_string(),
        parent_session_id: None,
        agent_id: None,
        kind: "primary".to_string(),
        task_mode: "auto".to_string(),
    };

    db.create_session(&sess)?;
    // `create_session` 在 SQL 里解析继承来的默认领域，内存里的值会是 `None`。
    // 重新读一次，让调用方（会话头部选择器）拿到真实的领域状态。
    let stored = db.get_session(&sess.id)?.unwrap_or(sess);

    Ok(stored)
}

/// 新会话的初始领域绑定：不再继承全局 active 领域，一律为 `none`。
///
/// 领域是会话字段且必须在首条消息前选定；由前端选择器显式调用
/// `set_session_intent_domain` 写入。
pub(crate) fn initial_intent_binding() -> (Option<String>, &'static str) {
    (None, MODE_NONE)
}

/// 列出会话，默认不含已归档。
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
    if include_archived.unwrap_or(false) {
        Ok(all)
    } else {
        Ok(all.into_iter().filter(|s| !s.archived).collect())
    }
}

/// 把会话标记为已归档（不删除数据）。
pub async fn archive_session(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.set_session_archived(&id, true)
}

/// 取消会话的归档标记。
pub async fn unarchive_session(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.set_session_archived(&id, false)
}

/// 只列出已归档会话，供归档视图使用。
pub async fn list_archived_sessions(state: &AppState) -> Result<Vec<DbSession>> {
    let db = state.db.lock().await;
    let all = db.list_sessions()?;
    Ok(all.into_iter().filter(|s| s.archived).collect())
}

/// 按 id 读取单个会话；不存在时返回 `Ok(None)`（而不是错误），
/// 便于前端在会话被删除后做幂等处理。
pub async fn get_session(state: &AppState, id: String) -> Result<Option<DbSession>> {
    let db = state.db.lock().await;
    db.get_session(&id)
}

/// 永久删除会话及其消息。
pub async fn delete_session(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.delete_session(&id)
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

/// 覆盖会话的 JSON 配置（当前用于 `enabled_tools` 白名单）。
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

/// 发送一条消息并同步等待完整回复（非流式）。
///
/// 返回落库后的 assistant 消息。前端拿不到任何中间过程，适合脚本化调用；
/// 桌面聊天窗口应使用 [`send_message_stream`]。
///
/// `tools_enabled`：`None` 等价于 `true`。
/// `active_persona_id`：`Some(id)` 覆盖会话绑定的人设，`None` 沿用会话设置。
pub async fn send_message(
    state: &AppState,
    session_id: String,
    content: String,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
) -> Result<DbMessage> {
    if state.turn_logs.turn_for_session(&session_id).is_some() {
        settle_stale_turn(state, &session_id).await;
    }
    if let Some(active) = state.turn_logs.turn_for_session(&session_id) {
        return Err(AppError::Busy(format!(
            "这个会话还有一条消息正在处理（回合 {active}）。请等它结束，或重启应用后再试。"
        )));
    }
    let prepared = prepare_turn(
        state,
        &session_id,
        &content,
        tools_enabled,
        active_persona_id,
        None,
        None,
        // 非流式入口（脚本）只落库，不推实时日志事件。
        false,
    )
    .await;
    // 路由/落库失败也要收尾，否则残留回合会让会话永久 busy。
    let resolution = match prepared {
        Ok(resolution) => resolution,
        Err(error) => {
            if let Some(turn_id) = state.turn_logs.turn_for_session(&session_id) {
                state
                    .turn_logs
                    .finish(&state.db, &turn_id, "failed", "unknown")
                    .await;
            }
            return Err(error);
        }
    };
    let turn = match resolution {
        TurnResolution::Ready(turn) => turn,
        TurnResolution::Clarify(clarify) => {
            let row = assistant_row(&clarify.session_id, clarify.question.clone());
            {
                let db = state.db.lock().await;
                db.insert_message(&row)?;
            }
            log_turn(
                state,
                Some(&clarify.turn_id),
                "answer",
                "info",
                "输出追问",
                format!("第 {}/{} 轮", clarify.round, clarify.max_rounds),
                Some(serde_json::json!({
                    "clarification_id": clarify.clarification_id,
                    "round": clarify.round,
                })),
            );
            state
                .turn_logs
                .finish(&state.db, &clarify.turn_id, "completed", "clarify")
                .await;
            spawn_lifecycle_hooks(state, &clarify.session_id, &clarify.model_id);
            return Ok(row);
        }
        TurnResolution::Preview(preview) => {
            // 预览只写一条说明，计划本身由前端确认后走 `execute_plan`。
            let row = assistant_row(&preview.session_id, preview.summary.clone());
            {
                let db = state.db.lock().await;
                db.insert_message(&row)?;
            }
            log_turn(
                state,
                Some(&preview.turn_id),
                "answer",
                "info",
                "输出计划预览",
                preview.summary.clone(),
                Some(serde_json::json!({ "plan_id": preview.plan_id })),
            );
            state
                .turn_logs
                .finish(&state.db, &preview.turn_id, "completed", "planned")
                .await;
            return Ok(row);
        }
    };

    let result: Result<DbMessage> = async {
        let content = execute_harness_non_streaming(state, &turn).await?;
        let row = assistant_row(&session_id, content);
        let db = state.db.lock().await;
        db.insert_message(&row)?;
        Ok(row)
    }
    .await;

    match &result {
        Ok(row) => {
            log_turn(
                state,
                Some(&turn.turn_id),
                "answer",
                "info",
                "输出回答",
                format!("{} 字（非流式）", row.content.chars().count()),
                Some(serde_json::json!({
                    "preview": clip_text(&row.content, 200),
                })),
            );
            state
                .turn_logs
                .finish(&state.db, &turn.turn_id, "completed", path_label(turn.path))
                .await;
        }
        Err(e) => {
            log_turn(
                state,
                Some(&turn.turn_id),
                "notice",
                "error",
                "回合失败",
                e.to_string(),
                Some(serde_json::json!({ "error": e.to_string() })),
            );
            state
                .turn_logs
                .finish(&state.db, &turn.turn_id, "failed", path_label(turn.path))
                .await;
        }
    }

    let assistant_msg = result?;

    spawn_lifecycle_hooks(state, &session_id, &turn.session.model_id);

    Ok(assistant_msg)
}

/// 发送一条消息，把回复与执行过程通过 `stream_chunk` / `execution_log` /
/// `plan_progress` / `intent_resolved` 事件增量推给前端。
///
/// 返回最终拼接好的完整回复文本；调用方通常只把它当作「回合结束」的信号。
/// 与 [`send_message`] 共用 [`prepare_turn`]，两条路径的路由与提示词不会
/// 漂移。参数语义同 `send_message`。
pub async fn send_message_stream(
    state: &AppState,
    session_id: String,
    content: String,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    plan_id: Option<String>,
    turn_id: Option<String>,
) -> Result<String> {
    // 已确认的计划走独立入口：它不是一次新的用户输入，不能落第二条用户消息。
    if let Some(plan_id) = plan_id {
        return crate::intent_plan::execute_plan(state, &session_id, &plan_id).await;
    }
    // 拆解（decompose_message）与随后的普通聊天是同一逻辑回合，前端复用
    // 同一个 `turn_id`；只有确实不同的回合才视为并发发送。
    if let Some(active) = state.turn_logs.turn_for_session(&session_id) {
        if turn_id.as_deref() != Some(active.as_str()) {
            settle_stale_turn(state, &session_id).await;
        }
    }
    if let Some(active) = state.turn_logs.turn_for_session(&session_id) {
        if turn_id.as_deref() != Some(active.as_str()) {
            return Err(AppError::Busy(format!(
                "这个会话还有一条消息正在处理（回合 {active}）。请等它结束，或重启应用后再试。"
            )));
        }
    }
    let ui = Ui::from_state(state);
    // 外层持有回合 id：内部函数体返回 `Ok/Err` 时都能收尾（写库 + 推 done）。
    let turn_id = state
        .turn_logs
        .begin(&session_id, turn_id.as_deref(), &content, true);

    let result = run_stream_turn(
        state,
        &ui,
        session_id.clone(),
        content,
        tools_enabled,
        active_persona_id,
        plan_id,
        &turn_id,
    )
    .await;

    match result {
        Ok((full_content, path)) => {
            state
                .turn_logs
                .finish(&state.db, &turn_id, "completed", &path)
                .await;
            Ok(full_content)
        }
        Err(e) => {
            log_turn(
                state,
                Some(&turn_id),
                "notice",
                "error",
                "回合失败",
                e.to_string(),
                Some(serde_json::json!({ "error": e.to_string() })),
            );
            state
                .turn_logs
                .finish(&state.db, &turn_id, "failed", "unknown")
                .await;
            Err(e)
        }
    }
}

/// [`send_message_stream`] 的实际回合体：成功后返回回答与路径标签。
#[allow(clippy::too_many_arguments)]
async fn run_stream_turn(
    state: &AppState,
    app_handle: &Ui,
    session_id: String,
    content: String,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    plan_id: Option<String>,
    turn_id: &str,
) -> Result<(String, String)> {
    // 路由真正完成时才 emit `intent_resolved`；不要在工作开始前就先播报
    // 一个「分类中」的阶段。

    // 先校验计划再落用户消息：不可执行的计划不应留下孤儿用户消息。
    if let Some(plan_id) = plan_id.as_deref() {
        let db = state.db.lock().await;
        crate::intent_plan::load_confirmable_plan(&db, &session_id, plan_id)?;
    }

    // 两个入口共用同一个解析器：流式与非流式的路由、配方、模型与上下文
    // 不可能出现差异。
    let turn = match prepare_turn(
        state,
        &session_id,
        &content,
        tools_enabled,
        active_persona_id,
        plan_id.as_deref(),
        Some(turn_id),
        true,
    )
    .await?
    {
        TurnResolution::Ready(turn) => turn,
        TurnResolution::Clarify(clarify) => {
            // 追问回合不调用模型：问题本身就是本轮的输出。
            emit_content(app_handle, clarify.question.clone());
            let row = assistant_row(&clarify.session_id, clarify.question.clone());
            {
                let db = state.db.lock().await;
                db.insert_message(&row)?;
            }
            emit_done(app_handle, clarify.question.clone(), "completed");
            log_turn(
                state,
                Some(turn_id),
                "answer",
                "info",
                "输出追问",
                format!("第 {}/{} 轮", clarify.round, clarify.max_rounds),
                Some(serde_json::json!({
                    "clarification_id": clarify.clarification_id,
                    "round": clarify.round,
                })),
            );
            spawn_lifecycle_hooks(state, &clarify.session_id, &clarify.model_id);
            return Ok((clarify.question, "clarify".to_string()));
        }
        TurnResolution::Preview(preview) => {
            // 预览回合不调用模型：本轮输出就是一句说明 + `turn_intent` 事件。
            let summary = preview.summary.clone();
            emit_content(app_handle, summary.clone());
            let row = assistant_row(&preview.session_id, summary.clone());
            {
                let db = state.db.lock().await;
                db.insert_message(&row)?;
            }
            emit_done(app_handle, summary.clone(), "completed");
            log_turn(
                state,
                Some(&preview.turn_id),
                "answer",
                "info",
                "输出计划预览",
                summary.clone(),
                Some(serde_json::json!({ "plan_id": preview.plan_id })),
            );
            state
                .turn_logs
                .finish(&state.db, &preview.turn_id, "completed", "planned")
                .await;
            return Ok((summary, "planned".to_string()));
        }
    };

    // 调试视图：把组装好的请求存一份（fast 路径形状；deep 路径通过 planner
    // 消费同一份会话/系统配置）。
    let messages_json = serde_json::to_string(&turn.fast_messages).unwrap_or_default();
    app_handle.emit(
        "debug_messages",
        serde_json::to_value(&turn.fast_messages).unwrap_or_default(),
    );
    {
        let db = state.db.lock().await;
        let _ = db.set_setting(&format!("request_ctx:{}", session_id), &messages_json);
    }

    let full_content = if let Some(plan_id) = plan_id.as_deref() {
        emit_execution_log(
            app_handle,
            "info",
            "planner",
            format!("执行已确认的计划: {plan_id}"),
        );
        execute_planned_turn(state, app_handle, &turn, plan_id).await?
    } else {
        execute_harness_streaming(state, app_handle, &turn).await?
    };

    let db = state.db.lock().await;
    let assistant_msg = DbMessage {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.clone(),
        role: "assistant".to_string(),
        content: full_content.clone(),
        tool_calls: None,
        tool_call_id: None,
        tool_name: None,
        tokens: None,
        created_at: Utc::now().to_rfc3339(),
    };

    db.insert_message(&assistant_msg)?;
    drop(db);

    spawn_lifecycle_hooks(state, &session_id, &turn.session.model_id);

    let path = if plan_id.is_some() {
        "planned".to_string()
    } else {
        path_label(turn.path).to_string()
    };
    log_turn(
        state,
        Some(turn_id),
        "answer",
        "info",
        "输出回答",
        format!("{} 字", full_content.chars().count()),
        Some(serde_json::json!({
            "preview": clip_text(&full_content, 200),
            "path": path,
        })),
    );

    Ok((full_content, path))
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

// ── 共享的回合准备 ────────────────────────────────────────────────────────

/// `prepare_turn` 的产物：要么是可以执行的回合，要么是一个待回答的追问，
/// 要么是一份等待用户确认的计划预览。
pub(crate) enum TurnResolution {
    /// 意图已明确（或按普通聊天处理），可以进入模型执行。
    Ready(Box<PreparedTurn>),
    /// 信息不足，本轮只产出追问，不调用模型。
    Clarify(ClarificationTurn),
    /// 命中了任务意图：计划已落成 `pending`，本轮只产出预览，**不执行**。
    Preview(PlanPreview),
}

/// 一次计划预览回合：没有模型输出，用户确认后才由 `execute_plan` 接手。
pub(crate) struct PlanPreview {
    pub turn_id: String,
    pub session_id: String,
    pub plan_id: String,
    /// 落进消息时间线的简短说明。
    pub summary: String,
}

/// 一次追问回合：只落一条 assistant 消息，并把澄清会话推进一轮。
pub(crate) struct ClarificationTurn {
    pub turn_id: String,
    pub session_id: String,
    pub model_id: String,
    pub clarification_id: String,
    pub question: String,
    pub round: u32,
    pub max_rounds: u32,
}

/// 流式与非流式两个入口运行一个回合所需的全部输入。
///
/// 只构造一次，才能保证路由、意图配方、模型解析与提示词组装在两条路径上
/// 完全一致。
pub(crate) struct PreparedTurn {
    pub session: DbSession,
    pub messages: Vec<DbMessage>,
    /// 由拆解结果投影出的多意图执行策略（承载本轮全部意图）。
    pub policy: ExecutionPolicy,
    pub path: PathSelection,
    pub tools_enabled: bool,
    pub allowed_tools: Option<Vec<String>>,
    /// 本轮工作区根目录（文件工具与 shell 的相对路径基准）；`None` 为进程 CWD。
    pub workspace: Option<std::path::PathBuf>,
    pub model_id: String,
    pub max_iterations: Option<usize>,
    /// 生效的会话系统提示词（会话值或内置默认值）。
    pub session_system_prompt: String,
    /// 解析出人设时的 `你的当前角色：...` 块。
    pub persona_block: Option<String>,
    /// 本轮的 memory 上下文；每回合只注入一次。
    pub memory_prompt: Option<String>,
    /// 组装好的 fast 路径消息（system/persona/intents/memory/history）。
    pub fast_messages: Vec<Message>,
    /// 原始用户输入，planner 需要它作为目标。
    pub user_content: String,
    /// 本回合的任务模式快照；手动切换不影响已开始的回合。
    pub task_mode: TaskMode,
    /// 本回合的日志 id（由 `prepare_turn` 创建或复用）。
    pub turn_id: String,
    /// 本回合开始时的提示词快照；热加载不影响已开始的回合。
    pub prompt_catalog: Arc<agent_core::prompts::PromptCatalog>,
}

impl PreparedTurn {
    /// 系统提示词、人设（可选）与意图上下文片段。
    ///
    /// 系统提示词与人设是安全/身份底线，不可裁；意图上下文排在后面，先被裁掉。
    /// 只用于 planner；`agent_task` 子任务不继承会话提示（只带角色提示）。
    fn system_fragments(&self) -> Vec<Fragment> {
        let mut fragments = vec![Fragment::new(
            "session",
            PRIORITY_SESSION,
            self.session_system_prompt.clone(),
        )
        .required()];
        if let Some(persona) = &self.persona_block {
            fragments.push(Fragment::new("persona", PRIORITY_PERSONA, persona.clone()).required());
        }
        fragments.extend(intent_fragments(&self.policy));
        fragments.push(
            Fragment::new(
                "task_protocol",
                PRIORITY_INTENT,
                crate::task_protocol::task_protocol_text(&self.prompt_catalog, self.task_mode),
            )
            .required(),
        );
        fragments
    }

    /// 有界的 planner 上下文：配置、记忆与最近若干条消息。
    fn deep_context(&self) -> String {
        let budget = PromptBudget::from_chars(DEEP_CONTEXT_CHAR_LIMIT);
        let system_block = compose(self.system_fragments(), &budget).text;
        build_deep_context(
            Some(&system_block),
            self.memory_prompt.as_deref(),
            &self.messages,
            DEEP_CONTEXT_CHAR_LIMIT,
        )
    }
}

/// 把多意图策略拆成片段：每个意图一个片段，后插入的先被裁掉。
///
/// 首个片段带 `[已选意图]` 表头；片段之间用单换行，保持原有排版。
fn intent_fragments(policy: &ExecutionPolicy) -> Vec<Fragment> {
    policy
        .intents
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let mut text = String::new();
            if index == 0 {
                text.push_str("[已选意图]\n");
            }
            let description = item.intent.description.trim();
            if description.is_empty() {
                text.push_str(&format!("- {} ({})", item.intent.name, item.intent.id));
            } else {
                text.push_str(&format!(
                    "- {} ({}): {}",
                    item.intent.name, item.intent.id, description
                ));
            }
            if let Some(appendix) = item
                .intent
                .config
                .system_prompt_appendix
                .as_deref()
                .map(str::trim)
                .filter(|appendix| !appendix.is_empty())
            {
                text.push_str("\n  ");
                text.push_str(appendix);
            }

            let fragment =
                Fragment::new(format!("intent.{}", item.intent.id), PRIORITY_INTENT, text);
            if index == 0 {
                fragment
            } else {
                fragment.with_separator("\n")
            }
        })
        .collect()
}

/// 把多意图策略渲染成注入 system prompt 的上下文块。
///
/// 零意图返回 `None`：普通聊天不需要任何意图说明。
pub(crate) fn intent_context_block(policy: &ExecutionPolicy) -> Option<String> {
    let fragments = intent_fragments(policy);
    if fragments.is_empty() {
        return None;
    }

    Some(
        fragments
            .into_iter()
            .map(|fragment| fragment.text)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// 记录一条回合日志；`turn_id` 缺失时静默跳过。
pub(crate) fn log_turn(
    state: &AppState,
    turn_id: Option<&str>,
    stage: &str,
    level: &str,
    title: &str,
    summary: impl Into<String>,
    detail: Option<serde_json::Value>,
) {
    if let Some(turn_id) = turn_id {
        let summary = summary.into();
        state
            .turn_logs
            .push(turn_id, stage, level, title, &summary, detail);
    }
}

/// 回合日志中使用的稳定路径标签。
fn path_label(path: PathSelection) -> &'static str {
    match path {
        PathSelection::Fast => "fast",
        PathSelection::Deep => "deep",
        PathSelection::Orchestrate => "orchestrate",
    }
}

/// 按字符数截断长文本（工具入参与结果落日志时使用）。
fn clip_text(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push_str("…(truncated)");
    out
}

/// 把已完成的计划步骤逐条写进回合日志（label、产出摘录）。
fn log_completed_steps(
    state: &AppState,
    turn_id: &str,
    completed: &[CompletedStep],
    total_steps: usize,
) {
    for step in completed {
        log_turn(
            state,
            Some(turn_id),
            "execute",
            "info",
            &format!("步骤 {}/{} 执行", step.index + 1, total_steps),
            format!("{} · 完成", step.label),
            Some(serde_json::json!({
                "label": step.label,
                "step_id": step.id,
                "result": clip_text(&step_summary(&step.result), 300),
            })),
        );
    }
}

/// 解析一个普通回合：把用户消息落库、生成本轮拆解结果、套用意图配方并组装提示词。
///
/// `plan_id` 为 `Some` 时，用户已确认该计划：本轮不发起拆解调用，意图上下文
/// 直接来自该计划。`None` 时每条消息都重新拆解一次。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn prepare_turn(
    state: &AppState,
    session_id: &str,
    content: &str,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    plan_id: Option<&str>,
    turn_id: Option<&str>,
    emit_log: bool,
) -> Result<TurnResolution> {
    // 拆解阶段可能已经落库本条用户消息；发送时复用，不再重复插入。
    let existing_user_message = turn_id.and_then(|id| state.turn_logs.user_message_for_turn(id));
    let inputs =
        load_turn_inputs(state, session_id, content, existing_user_message.as_deref()).await?;
    prepare_turn_with_inputs(
        state,
        inputs,
        content,
        tools_enabled,
        active_persona_id,
        plan_id,
        turn_id,
        emit_log,
    )
    .await
}

/// 组装「执行已确认计划」这一回合：没有新的用户输入，因此不写用户消息。
pub(crate) async fn prepare_planned_turn(
    state: &AppState,
    session_id: &str,
    plan_id: &str,
    turn_id: Option<&str>,
) -> Result<PreparedTurn> {
    let inputs = load_session_inputs(state, session_id).await?;
    let content = planned_turn_content(&inputs);
    let resolution = prepare_turn_with_inputs(
        state,
        inputs,
        &content,
        None,
        None,
        Some(plan_id),
        turn_id,
        true,
    )
    .await?;
    match resolution {
        TurnResolution::Ready(turn) => Ok(*turn),
        // 计划回合不会重新组装计划。
        TurnResolution::Preview(preview) => Err(AppError::InvalidInput(format!(
            "已确认的计划不能再生成预览: {}",
            preview.plan_id
        ))),
        // `plan_id` 存在时不会进入澄清判定，这里只是把不可能的分支显式化。
        TurnResolution::Clarify(_) => Err(AppError::InvalidInput(
            "已确认的计划不能进入澄清回合".to_string(),
        )),
    }
}

/// 计划回合没有新的用户输入：用最近一条用户消息当回合内容。
///
/// 它只影响记忆检索、persona 匹配与回合日志标题，不参与意图判定。
fn planned_turn_content(inputs: &TurnInputs) -> String {
    inputs
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "user")
        .map(|message| message.content.clone())
        .unwrap_or_else(|| "执行已确认的计划".to_string())
}

/// 把本轮的意图产物推给前端（`emit == false` 的非流式入口不推）。
fn emit_turn_intent(
    state: &AppState,
    session_id: &str,
    turn_id: Option<&str>,
    outcome: &crate::turn_intent::TurnIntentOutcome,
    emit: bool,
) {
    use crate::turn_intent::TurnIntentOutcome;

    // trace：每条消息都能看出被路由成了哪一种产物。
    let (kind, clarification_id, round, plan_id) = match outcome {
        TurnIntentOutcome::Chat => ("chat", None, None, None),
        TurnIntentOutcome::Clarify {
            clarification_id,
            round,
            ..
        } => (
            "clarify",
            Some(clarification_id.clone()),
            Some(*round),
            None,
        ),
        TurnIntentOutcome::Task { plan_id, .. } => ("task", None, None, Some(plan_id.clone())),
        TurnIntentOutcome::Unavailable => ("unavailable", None, None, None),
    };
    log_turn(
        state,
        turn_id,
        "route",
        "info",
        "回合意图产物",
        kind.to_string(),
        Some(serde_json::json!({
            "outcome": kind,
            "clarification_id": clarification_id,
            "round": round,
            "plan_id": plan_id,
        })),
    );

    if !emit {
        return;
    }
    Ui::from_state(state).emit(
        "turn_intent",
        serde_json::json!({
            "session_id": session_id,
            "outcome": outcome,
        }),
    );
}

/// 不需要预览时的产物：只有不可用需要单独提示，其余一律按闲聊处理。
fn fallback_outcome(decomposition: &Decomposition) -> crate::turn_intent::TurnIntentOutcome {
    use crate::turn_intent::{classify_outcome, IntentDecision, TurnIntentOutcome};

    match classify_outcome(decomposition) {
        IntentDecision::Unavailable => TurnIntentOutcome::Unavailable,
        _ => TurnIntentOutcome::Chat,
    }
}

/// 命中任务意图时组装 pending 计划并生成预览；其它判定返回 `None`。
///
/// 计划只落 `pending`，**不写 `active_plan_id`**：执行绑定要等用户确认。
async fn build_plan_preview(
    state: &AppState,
    session_id: &str,
    inputs: &TurnInputs,
    decomposition: &Decomposition,
    turn_id: &str,
    emit_log: bool,
) -> Result<Option<PlanPreview>> {
    use crate::turn_intent::{classify_outcome, IntentDecision};

    if !matches!(classify_outcome(decomposition), IntentDecision::Task { .. }) {
        return Ok(None);
    }

    let session_tools = session_enabled_tools(&inputs.session);
    let planner = LlmPlanner::new(state.providers.clone(), state.tools.clone())
        .with_prompts(state.prompts.clone());
    let plan = crate::intent_plan::persist_preview_plan(
        &state.db,
        session_id,
        Some(inputs.session.model_id.as_str()),
        decomposition,
        session_tools.clone(),
        &planner,
    )
    .await?;
    let outcome = crate::intent_plan::task_outcome(decomposition, &plan.id, session_tools.as_deref());

    state.turn_logs.bind_plan(turn_id, &plan.id);
    log_turn(
        state,
        Some(turn_id),
        "plan",
        "info",
        "生成执行计划",
        format!("{} 步，等待确认", plan.steps.len()),
        Some(serde_json::json!({
            "plan_id": plan.id,
            "steps": plan.steps.iter().map(|step| serde_json::json!({
                "label": step.label,
                "intent": step.intent_id,
            })).collect::<Vec<_>>(),
        })),
    );
    emit_turn_intent(state, session_id, Some(turn_id), &outcome, emit_log);

    Ok(Some(PlanPreview {
        turn_id: turn_id.to_string(),
        session_id: session_id.to_string(),
        plan_id: plan.id.clone(),
        summary: format!("已生成 {} 步执行计划，确认后开始执行。", plan.steps.len()),
    }))
}

/// [`prepare_turn`] 的主体：输入已就位，是否落过用户消息由调用方决定。
#[allow(clippy::too_many_arguments)]
async fn prepare_turn_with_inputs(
    state: &AppState,
    inputs: TurnInputs,
    content: &str,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    plan_id: Option<&str>,
    turn_id: Option<&str>,
    emit_log: bool,
) -> Result<TurnResolution> {
    let session_id = inputs.session.id.clone();
    let session_id = session_id.as_str();
    // 回合开始即建缓冲；已有同 id 缓冲（decompose_message 建过）时直接复用。
    let turn_id = state
        .turn_logs
        .begin(session_id, turn_id, content, emit_log);

    // 灰度开关：关闭时不产出澄清与计划预览，回到「直接回答」的旧行为。
    let (per_turn_routing, orchestrate_enabled, clarify_max_rounds) = {
        let config = state.config.lock().await;
        (
            config.intent.per_turn_routing,
            config.intent.orchestrate,
            config.intent.clarify_max_rounds.max(1),
        )
    };

    let (decomposition, origin) =
        resolve_turn_intents(state, session_id, &inputs, content, plan_id, &turn_id).await?;

    // 意图只解释当次问题：按 turn_id 落到 turn log，不写会话字段。
    state.turn_logs.set_intent(
        &turn_id,
        serde_json::json!({
            "intents": decomposition.intents.iter().map(|item| serde_json::json!({
                "intent_id": item.intent.id,
                "name": item.intent.name,
                "instruction": item.instruction,
                "confidence": item.confidence,
                "uncertain": item.uncertain,
            })).collect::<Vec<_>>(),
            "source": decomposition.source,
            "confidence": decomposition.confidence,
            "at": Utc::now().to_rfc3339(),
        })
        .to_string(),
    );

    // 已确认的计划不参与澄清判定：用户已经点过「确认」。
    if plan_id.is_none() && per_turn_routing {
        if let Some(clarify) = resolve_clarification_turn(
            state,
            session_id,
            &inputs,
            content,
            &decomposition,
            &turn_id,
            clarify_max_rounds,
        )
        .await?
        {
            emit_turn_intent(
                state,
                session_id,
                Some(&turn_id),
                &crate::turn_intent::TurnIntentOutcome::Clarify {
                    clarification_id: clarify.clarification_id.clone(),
                    question: clarify.question.clone(),
                    round: clarify.round,
                    max_rounds: clarify.max_rounds,
                },
                emit_log,
            );
            return Ok(TurnResolution::Clarify(clarify));
        }
    }

    let policy = ExecutionPolicy::from_decomposition(&decomposition);

    // understand：拆解结果的人话摘要与完整证据。
    let intent_names: Vec<String> = decomposition
        .intents
        .iter()
        .map(|item| format!("{} {:.0}%", item.intent.name, item.confidence * 100.0))
        .collect();
    if decomposition.intents.is_empty() {
        if decomposition.source == DecisionSource::Unavailable {
            log_turn(
                state,
                Some(&turn_id),
                "understand",
                "warn",
                "理解与拆解",
                "意图拆解不可用，按普通对话处理",
                Some(serde_json::json!({
                    "llm_calls": decomposition.evidence.llm_calls,
                    "probe": decomposition.evidence.probe_used,
                })),
            );
        } else {
            log_turn(
                state,
                Some(&turn_id),
                "understand",
                "info",
                "理解与拆解",
                "未识别到明确意图，按普通对话处理",
                Some(serde_json::json!({
                    "candidates": decomposition
                        .candidates
                        .iter()
                        .map(|candidate| serde_json::json!({
                            "intent_id": candidate.intent_id,
                            "score": candidate.score,
                        }))
                        .collect::<Vec<_>>(),
                })),
            );
        }
    } else {
        log_turn(
            state,
            Some(&turn_id),
            "understand",
            "info",
            "理解与拆解",
            format!(
                "识别到 {} 个意图（{}）· {}ms",
                decomposition.intents.len(),
                intent_names.join("、"),
                decomposition.evidence.elapsed_ms
            ),
            Some(serde_json::json!({
                "domain": decomposition.intents.first().map(|item| item.intent.domain_id.clone()),
                "intents": decomposition.intents.iter().map(|item| serde_json::json!({
                    "id": item.intent.id,
                    "name": item.intent.name,
                    "confidence": item.confidence,
                    "uncertain": item.uncertain,
                })).collect::<Vec<_>>(),
                "confidence": decomposition.confidence,
                "uncertain": decomposition.uncertain,
                "llm_calls": decomposition.evidence.llm_calls,
                "probe": decomposition.evidence.probe_used,
                "elapsed_ms": decomposition.evidence.elapsed_ms,
                "scope": decomposition.scope_status.label(),
            })),
        );
    }

    // 任务意图：只产出待确认计划，本轮不执行（PRD §5.1）。
    if plan_id.is_none() && per_turn_routing {
        match build_plan_preview(
            state,
            session_id,
            &inputs,
            &decomposition,
            &turn_id,
            emit_log,
        )
        .await?
        {
            Some(preview) => return Ok(TurnResolution::Preview(preview)),
            // 非任务：把 chat / unavailable 也明确告诉前端，避免它靠副作用猜测。
            None => emit_turn_intent(
                state,
                session_id,
                Some(&turn_id),
                &fallback_outcome(&decomposition),
                emit_log,
            ),
        }
    }

    let prompt_catalog = state.prompt_catalog();
    let session_system_prompt = resolve_system_prompt(&prompt_catalog, &inputs.session);
    let (persona_block, persona_model, persona_name) =
        resolve_persona_context(state, &inputs.session, content, active_persona_id).await;
    // 已确认的计划由编排链路执行；其余消息按任务形状与本轮拆解出的意图决定路径。
    let shape = TaskShape {
        subgoals: policy.intents.len(),
        files: count_file_like_tokens(content),
        roles: distinct_role_count(&policy),
    };
    let path = turn_path(&policy, origin, plan_id.is_some(), shape, orchestrate_enabled);
    state.turn_logs.set_path(&turn_id, path_label(path));
    let route_summary = if plan_id.is_some() {
        "执行已确认计划".to_string()
    } else if path == PathSelection::Orchestrate {
        format!(
            "编排执行（{} 个意图 / {} 个文件 / {} 类角色）",
            shape.subgoals, shape.files, shape.roles
        )
    } else if policy.intents.len() > 1 {
        format!("深度执行（{} 个意图）", policy.intents.len())
    } else {
        "快速回答".to_string()
    };
    log_turn(
        state,
        Some(&turn_id),
        "route",
        "info",
        "选择执行路径",
        route_summary,
        Some(serde_json::json!({
            "path": path_label(path),
            "plan_id": plan_id,
            "intents": policy
                .intents
                .iter()
                .map(|item| item.intent.id.clone())
                .collect::<Vec<_>>(),
            "zero_intent": policy.is_empty(),
        })),
    );
    let (model_id, skipped_models) =
        resolve_turn_model(state, &inputs.session, &policy, persona_model.as_deref()).await;
    report_skipped_models(state, &skipped_models);

    // 偏好角色优先在运行时 agent 目录里解析（Markdown 定义），静态 profile 仅作回退。
    let agent_catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));

    let allowed_tools = resolve_allowed_tools(
        state,
        &inputs.session,
        &policy,
        agent_catalog.as_deref(),
    );
    state
        .turn_logs
        .set_meta(&turn_id, Some(&model_id), persona_name.as_deref());
    log_turn(
        state,
        Some(&turn_id),
        "prepare",
        "info",
        "准备上下文",
        format!(
            "模型「{}」· 上下文 {} 条消息 · 工具{}",
            model_id,
            inputs.messages.len(),
            if tools_enabled.unwrap_or(true) {
                "已开启"
            } else {
                "已关闭"
            }
        ),
        Some(serde_json::json!({
            "model_id": model_id,
            "persona": persona_model,
            "history_count": inputs.messages.len(),
            "tools_enabled": tools_enabled.unwrap_or(true),
            "allowed_tools": allowed_tools,
            "zero_intent": policy.is_empty(),
        })),
    );
    let task_mode = TaskMode::parse(&inputs.session.task_mode).unwrap_or_default();
    let task_protocol = tools_enabled
        .unwrap_or(true)
        .then(|| crate::task_protocol::task_protocol_text(&prompt_catalog, task_mode));
    let memory_prompt = load_memory_prompt(state, content).await;
    let scaffold = fast_reasoning_scaffold(&prompt_catalog, &policy, content);
    let fast_messages = assemble_fast_messages(
        &session_system_prompt,
        persona_block.as_deref(),
        &policy,
        task_protocol.as_deref(),
        scaffold.as_deref(),
        memory_prompt.as_deref(),
        &inputs.messages,
    );
    let fast_messages =
        compress_context_if_needed(state, session_id, &model_id, fast_messages).await?;

    let max_iterations = resolve_max_iterations(&policy, agent_catalog.as_deref());

    let workspace = resolve_workspace(state, &inputs.session).await;

    Ok(TurnResolution::Ready(Box::new(PreparedTurn {
        session: inputs.session,
        messages: inputs.messages,
        policy,
        path,
        tools_enabled: tools_enabled.unwrap_or(true),
        allowed_tools,
        workspace,
        model_id,
        max_iterations,
        session_system_prompt,
        persona_block,
        memory_prompt,
        fast_messages,
        user_content: content.to_string(),
        task_mode,
        turn_id,
        prompt_catalog,
    })))
}

/// 按分类结果决定「继续追问」还是「结束澄清」，并在需要时把追问落库。
///
/// 返回 `Some` 表示本轮只产出追问；`None` 表示可以继续按普通回合执行。
async fn resolve_clarification_turn(
    state: &AppState,
    session_id: &str,
    inputs: &TurnInputs,
    content: &str,
    decomposition: &Decomposition,
    turn_id: &str,
    max_rounds: u32,
) -> Result<Option<ClarificationTurn>> {
    let decision = crate::turn_intent::classify_outcome(decomposition);
    let db = state.db.lock().await;
    db.cancel_stale_clarifications(24)?;
    let pending = db.latest_pending_clarification(session_id)?;
    let prev_round = pending.as_ref().map(|session| session.round).unwrap_or(0);

    let outcome = crate::clarification::decide_round_with_limit(
        &decision,
        pending.is_some(),
        prev_round,
        max_rounds,
        content,
    );
    match outcome {
        crate::clarification::RoundOutcome::Proceed => Ok(None),
        crate::clarification::RoundOutcome::CancelStale => {
            if let Some(pending) = pending.as_ref() {
                let phase = if matches!(decision, crate::turn_intent::IntentDecision::Task { .. }) {
                    agent_core::db::clarification_repo::PHASE_RESOLVED
                } else {
                    agent_core::db::clarification_repo::PHASE_CANCELLED
                };
                db.finish_clarification(&pending.id, phase, None)?;
            }
            Ok(None)
        }
        crate::clarification::RoundOutcome::StopAsking => {
            if let Some(pending) = pending.as_ref() {
                db.finish_clarification(
                    &pending.id,
                    agent_core::db::clarification_repo::PHASE_CANCELLED,
                    None,
                )?;
            }
            Ok(None)
        }
        crate::clarification::RoundOutcome::Ask(round) => {
            if let Some(pending) = pending.as_ref() {
                db.record_clarification_answer(&pending.id, content)?;
            }
            // 追问由模型生成：先把库锁让出来，别让一次网络调用卡住整个会话。
            let answered = match pending.as_ref() {
                Some(pending) => db.get_clarification(&pending.id)?,
                None => None,
            };
            drop(db);
            let question = next_clarification_question(state, answered.as_ref(), round).await;
            let db = state.db.lock().await;
            ask_clarification(
                state,
                &db,
                session_id,
                inputs,
                content,
                turn_id,
                &pending,
                &question,
                max_rounds,
            )
            .map(Some)
        }
    }
}

/// 追问优先让模型生成；没有上下文或模型这一步失败时回落到固定模板。
async fn next_clarification_question(
    state: &AppState,
    pending: Option<&agent_core::db::clarification_repo::ClarificationSession>,
    round: u32,
) -> String {
    let Some(pending) = pending else {
        return crate::clarification::template_question(round);
    };
    state
        .intent_router
        .clarify_question(&clarify_context_from(pending))
        .await
        .unwrap_or_else(|| crate::clarification::template_question(round))
}

/// 把一条澄清记录转成路由与追问 prompt 使用的上下文。
fn clarify_context_from(
    pending: &agent_core::db::clarification_repo::ClarificationSession,
) -> agent_llm::intent::ClarifyContext {
    let rounds = serde_json::from_str::<Vec<serde_json::Value>>(&pending.answers_json)
        .unwrap_or_default()
        .into_iter()
        .map(|entry| agent_llm::intent::ClarifyRound {
            question: entry
                .get("question")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string(),
            answer: entry
                .get("answer")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string(),
        })
        .collect();
    agent_llm::intent::ClarifyContext {
        original_content: pending.original_content.clone(),
        rounds,
        round: pending.round,
    }
}

/// 把这一轮问题写进澄清会话（必要时新建），并组装成一次追问回合。
#[allow(clippy::too_many_arguments)]
fn ask_clarification(
    state: &AppState,
    db: &Database,
    session_id: &str,
    inputs: &TurnInputs,
    content: &str,
    turn_id: &str,
    pending: &Option<agent_core::db::clarification_repo::ClarificationSession>,
    question: &str,
    max_rounds: u32,
) -> Result<ClarificationTurn> {
    let record = match pending {
        Some(pending) => db.push_clarification_round(&pending.id, question, None)?,
        None => {
            let created = db.create_clarification(
                agent_core::db::clarification_repo::NewClarification {
                    session_id,
                    turn_id,
                    original_content: content,
                    max_rounds,
                    candidates_json: "[]",
                },
            )?;
            db.push_clarification_round(&created.id, question, None)?
        }
    };

    log_turn(
        state,
        Some(turn_id),
        "route",
        "info",
        "意图澄清",
        format!("第 {}/{} 轮追问", record.round, record.max_rounds),
        Some(serde_json::json!({
            "clarification_id": record.id,
            "round": record.round,
            "max_rounds": record.max_rounds,
        })),
    );

    Ok(ClarificationTurn {
        turn_id: turn_id.to_string(),
        session_id: session_id.to_string(),
        model_id: inputs.session.model_id.clone(),
        clarification_id: record.id,
        question: question.to_string(),
        round: record.round,
        max_rounds: record.max_rounds,
    })
}

/// 一个回合的原始输入：会话、历史消息、以及本轮用户消息 id。
///
/// `user_message_id` 为 `None` 表示这一回合没有新的用户输入（执行已确认的
/// 计划），历史裁剪退化为取末尾若干条。
pub(crate) struct TurnInputs {
    pub session: DbSession,
    pub messages: Vec<DbMessage>,
    pub user_message_id: Option<String>,
}

/// 读出会话与完整消息列表，并把本轮用户消息先落库。
///
/// 必须先写后读：`messages` 里要包含本轮用户输入，fast 与 deep 两条路径都
/// 直接复用这份列表。
async fn load_turn_inputs(
    state: &AppState,
    session_id: &str,
    content: &str,
    existing_user_message_id: Option<&str>,
) -> Result<TurnInputs> {
    let db = state.db.lock().await;

    let session = db
        .get_session(session_id)?
        .ok_or_else(|| AppError::NotFound("Session not found".to_string()))?;

    // 领域必须在首条消息前选定：首条消息时领域为空直接拒绝。
    // 已有消息的历史会话允许领域为空，保持普通聊天兜底。
    if session.intent_domain_id.is_none() && db.get_messages(session_id)?.is_empty() {
        return Err(AppError::InvalidInput(
            "intent domain must be selected before the first message".to_string(),
        ));
    }

    // 拆解已落库时复用原消息；记录不可信（查不到）才回退插入，避免重复。
    let existing = existing_user_message_id.and_then(|id| {
        db.get_messages(session_id)
            .ok()
            .and_then(|messages| messages.into_iter().find(|message| message.id == id))
    });
    let user_msg = match existing {
        Some(message) => message,
        None => {
            let row = user_row(session_id, content);
            db.insert_message(&row)?;
            row
        }
    };

    let messages = db.get_messages(session_id)?;

    Ok(TurnInputs {
        session,
        messages,
        user_message_id: Some(user_msg.id),
    })
}

/// 读出会话与完整消息列表，**不写任何消息**。
///
/// 执行已确认的计划用这个入口：用户消息在拆解那一轮就已经落库，确认不是
/// 一次新的输入。
async fn load_session_inputs(state: &AppState, session_id: &str) -> Result<TurnInputs> {
    let db = state.db.lock().await;

    let session = db
        .get_session(session_id)?
        .ok_or_else(|| AppError::NotFound("Session not found".to_string()))?;
    let messages = db.get_messages(session_id)?;

    Ok(TurnInputs {
        session,
        messages,
        user_message_id: None,
    })
}

/// 解析本轮沿用的拆解结果。
///
/// 优先级：
/// 1. `plan_id`（用户已确认的计划）→ 只读该计划，不发起拆解调用；
/// 2. 其余情况一律发起一次新的拆解（意图按消息判定，不跨回合缓存）。
async fn resolve_turn_intents(
    state: &AppState,
    session_id: &str,
    inputs: &TurnInputs,
    content: &str,
    plan_id: Option<&str>,
    turn_id: &str,
) -> Result<(Decomposition, IntentOrigin)> {
    // 路由超时不能卡住发送：超时一律按不可用处理，后续消息可以重试。
    let route_timeout_ms = {
        let config = state.config.lock().await;
        config.intent.route_timeout_ms.max(1)
    };
    // 意图路由的原文留痕：与回合共用出口，stage=route。
    let trace = TraceCtx {
        sink: state.llm_traces.clone(),
        turn_id: turn_id.to_string(),
        session_id: session_id.to_string(),
        stage: "route".to_string(),
    };
    let routing = resolve_decomposition_traced(
        state.intent_router.as_ref(),
        &state.db,
        session_id,
        &inputs.session,
        &inputs.messages,
        inputs.user_message_id.as_deref(),
        content,
        plan_id,
        Some(&trace),
    );
    let resolved = match within_budget(route_timeout_ms, routing).await {
        Some(result) => result?,
        None => {
            log_turn(
                state,
                None,
                "route",
                "warn",
                "意图路由超时",
                format!("超过 {route_timeout_ms}ms，按不可用处理"),
                Some(serde_json::json!({ "route_timeout_ms": route_timeout_ms })),
            );
            ResolvedIntent {
                decomposition: unavailable_decomposition(),
                origin: IntentOrigin::Fresh,
            }
        }
    };
    emit_intent_resolved(state, session_id, &resolved.decomposition);
    Ok((resolved.decomposition, resolved.origin))
}

/// 给路由 future 套一层硬超时；超时返回 `None`，由调用方降级处理。
async fn within_budget<F, T>(timeout_ms: u64, fut: F) -> Option<T>
where
    F: std::future::Future<Output = T>,
{
    tokio::time::timeout(std::time::Duration::from_millis(timeout_ms.max(1)), fut)
        .await
        .ok()
}

/// 路由超时 / 调用失败时的产物：零意图 + `Unavailable`，不落任何计划。
fn unavailable_decomposition() -> Decomposition {
    Decomposition::zero_intent(
        DecisionSource::Unavailable,
        Vec::new(),
        DecisionEvidence::default(),
    )
}

/// 本轮意图上下文的来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntentOrigin {
    /// 用户确认的计划（本轮执行计划，不走普通聊天）。
    Plan,
    /// 本轮按消息重新拆解。
    Fresh,
}

/// 解析结果及其来源。
pub(crate) struct ResolvedIntent {
    pub decomposition: Decomposition,
    pub origin: IntentOrigin,
}

/// 本轮走哪条执行路径。
///
/// 已确认的计划一律走普通对话（计划由编排链路执行）；其余消息按本轮拆解出的
/// 意图决定，因为意图现在每条消息都会重新判定。
pub(crate) fn turn_path(
    policy: &ExecutionPolicy,
    _origin: IntentOrigin,
    has_plan: bool,
    shape: TaskShape,
    orchestrate_enabled: bool,
) -> PathSelection {
    select_path(policy.path, shape, orchestrate_enabled, has_plan)
}

/// 统计本轮各意图声明偏好角色的去重数量，作为编排判据的「角色数」输入。
fn distinct_role_count(policy: &ExecutionPolicy) -> usize {
    let mut roles = std::collections::HashSet::new();
    for item in &policy.intents {
        for role in &item.intent.config.preferred_roles {
            roles.insert(role.as_str());
        }
    }
    roles.len()
}

/// 解析本轮要沿用的拆解结果（不依赖 `AppState`，便于单测）。
///
/// 优先级：
/// 1. `plan_id`（用户已确认的计划）→ 只读该计划，不发起拆解调用；读不到时
///    直接报错，绝不静默退化为零意图（那会掩盖掉计划数据损坏）；
/// 2. 其余情况一律发起新的拆解：意图是按消息判定的，不跨回合缓存。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn resolve_decomposition(
    router: &agent_llm::intent::router::IntentRouter,
    db: &Arc<Mutex<Database>>,
    session_id: &str,
    session: &DbSession,
    messages: &[DbMessage],
    user_message_id: Option<&str>,
    content: &str,
    plan_id: Option<&str>,
) -> Result<ResolvedIntent> {
    resolve_decomposition_traced(
        router,
        db,
        session_id,
        session,
        messages,
        user_message_id,
        content,
        plan_id,
        None,
    )
    .await
}

/// 同 [`resolve_decomposition`]，但把路由调用的请求/响应原文投递给留痕出口。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn resolve_decomposition_traced(
    router: &agent_llm::intent::router::IntentRouter,
    db: &Arc<Mutex<Database>>,
    session_id: &str,
    session: &DbSession,
    messages: &[DbMessage],
    user_message_id: Option<&str>,
    content: &str,
    plan_id: Option<&str>,
    trace: Option<&TraceCtx>,
) -> Result<ResolvedIntent> {
    if let Some(plan_id) = plan_id {
        let decomposition = {
            let db = db.lock().await;
            crate::intent_plan::decomposition_from_plan(&db, session_id, plan_id)
        };
        let Some(decomposition) = decomposition else {
            return Err(AppError::NotFound(format!(
                "confirmed plan '{plan_id}' is not readable for session '{session_id}'"
            )));
        };
        return Ok(ResolvedIntent {
            decomposition,
            origin: IntentOrigin::Plan,
        });
    }

    let decomposition = decompose_with_session_traced(
        router,
        db,
        session_id,
        session,
        messages,
        user_message_id,
        content,
        trace,
    )
    .await;
    Ok(ResolvedIntent {
        decomposition,
        origin: IntentOrigin::Fresh,
    })
}

/// 用会话绑定的领域拆解一条消息。领域是硬过滤：无绑定时候选为空，直接走
/// 普通聊天兜底。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn decompose_with_session_traced(
    router: &agent_llm::intent::router::IntentRouter,
    db: &Arc<Mutex<Database>>,
    session_id: &str,
    session: &DbSession,
    messages: &[DbMessage],
    user_message_id: Option<&str>,
    content: &str,
    trace: Option<&TraceCtx>,
) -> Decomposition {
    let pinned = session.intent_domain_mode == MODE_PINNED && session.intent_domain_id.is_some();
    let project_root: Option<std::path::PathBuf> = {
        let db = db.lock().await;
        session
            .project_id
            .as_deref()
            .and_then(|id| db.get_project(id).ok().flatten())
            .map(|project| std::path::PathBuf::from(project.path))
    };
    let recent_messages: Vec<DbMessage> = match user_message_id {
        Some(id) => recent_history(messages, id),
        None => tail_history(messages),
    };
    let session_tools = session_enabled_tools(session);
    let clarify = load_clarify_context(db, session_id).await;
    router
        .decompose_traced(
            RouteContext {
                session_id,
                content,
                recent_messages: &recent_messages,
                prior_domain: session.intent_domain_id.as_deref(),
                pinned,
                project_root: project_root.as_deref(),
                session_tools: session_tools.as_deref(),
                clarify: clarify.as_ref(),
            },
            trace.cloned(),
        )
        .await
}

/// 读出仍在进行中的澄清会话，转成路由 prompt 使用的上下文。
///
/// 读不到（无待答问题、JSON 损坏）时返回 `None`：澄清只是辅助信息，缺了它
/// 路由照常按当前消息判定。
async fn load_clarify_context(
    db: &Arc<Mutex<Database>>,
    session_id: &str,
) -> Option<agent_llm::intent::ClarifyContext> {
    let pending = db
        .lock()
        .await
        .latest_pending_clarification(session_id)
        .ok()
        .flatten()?;
    Some(clarify_context_from(&pending))
}

/// 零意图拆解结果：普通聊天兜底，不执行任何领域意图。
pub(crate) fn zero_decomposition() -> Decomposition {
    Decomposition::zero_intent(
        DecisionSource::Fallback,
        Vec::<IntentCandidate>::new(),
        DecisionEvidence::default(),
    )
}

/// 路由只需要最近几条历史，且要排除本轮用户输入（它单独作为 `content`）。
fn recent_history(messages: &[DbMessage], user_message_id: &str) -> Vec<DbMessage> {
    let recent: Vec<DbMessage> = messages
        .iter()
        .filter(|message| message.id != user_message_id)
        .cloned()
        .collect();
    tail_history(&recent)
}

/// 只保留最后 [`ROUTE_HISTORY_LIMIT`] 条历史。
fn tail_history(messages: &[DbMessage]) -> Vec<DbMessage> {
    let mut recent = messages.to_vec();
    if recent.len() > ROUTE_HISTORY_LIMIT {
        recent = recent.split_off(recent.len() - ROUTE_HISTORY_LIMIT);
    }
    recent
}

/// 会话系统提示词；未配置或为空时回退到内置默认值。
fn resolve_system_prompt(
    catalog: &agent_core::prompts::PromptCatalog,
    session: &DbSession,
) -> String {
    session
        .system_prompt
        .as_ref()
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| catalog.get(agent_core::prompts::ids::SESSION_DEFAULT).to_string())
}

/// 解析本轮生效的人设。
///
/// 返回 `(人设提示词块, 人设指定的模型名, 人设名称)`；未命中人设时三者都是 `None`。
/// `active_persona_id` 优先于会话绑定的人设。
async fn resolve_persona_context(
    state: &AppState,
    session: &DbSession,
    content: &str,
    active_persona_id: Option<String>,
) -> (Option<String>, Option<String>, Option<String>) {
    let effective_persona_id = active_persona_id.or_else(|| session.persona_id.clone());
    let project_dir = state
        .paths
        .resource_dir
        .parent()
        .map(|pp| pp.to_string_lossy().to_string());
    let active_persona = state
        .persona
        .resolve(
            content,
            project_dir.as_deref(),
            effective_persona_id.as_deref(),
        )
        .await;

    (
        persona_block(&active_persona),
        persona_model_name(&active_persona),
        persona_info(&active_persona).map(|persona| persona.name.clone()),
    )
}

/// 模型优先级：意图 > 人设 > 会话，跳过未注册的候选。
///
/// 多意图时取第一个意图的模型：它们是同一份计划里的步骤，模型在计划组装时
/// 已经落到每一步上。
///
/// 返回最终模型 id 与被跳过的候选列表（由调用方记日志）。
async fn resolve_turn_model(
    state: &AppState,
    session: &DbSession,
    policy: &ExecutionPolicy,
    persona_model: Option<&str>,
) -> (String, Vec<String>) {
    let config = state.config.lock().await;
    let available: Vec<crate::config::ModelRef> = config
        .providers
        .iter()
        .flat_map(|provider| {
            provider
                .models
                .iter()
                .map(move |model| crate::config::ModelRef {
                    provider: provider.id.clone(),
                    model_id: model.id.clone(),
                })
        })
        .collect();

    let infer = |model_id: Option<&str>, prefer: &str| -> Option<crate::config::ModelRef> {
        let model_id = model_id?.trim();
        if model_id.is_empty() {
            return None;
        }
        if let Some(hit) = available
            .iter()
            .find(|reference| reference.model_id == model_id && reference.provider == prefer)
        {
            return Some(hit.clone());
        }
        available
            .iter()
            .find(|reference| reference.model_id == model_id)
            .cloned()
    };

    let intent_model = policy
        .first()
        .and_then(|item| item.intent.config.model_id.as_deref());
    let intent_ref = infer(intent_model, &session.provider);
    let persona_ref = infer(persona_model, &session.provider);
    let session_ref = infer(Some(session.model_id.as_str()), &session.provider);
    let default_ref = config.default_model.clone();

    let mut skipped: Vec<String> = Vec::new();
    for raw in [
        intent_model,
        persona_model,
        Some(session.model_id.as_str()),
    ]
    .into_iter()
    .flatten()
    {
        let raw = raw.trim();
        if raw.is_empty()
            || available.iter().any(|reference| reference.model_id == raw)
            || skipped.iter().any(|seen| seen == raw)
        {
            continue;
        }
        skipped.push(raw.to_string());
    }
    let selected = resolve_model_ref(
        intent_ref.as_ref(),
        persona_ref.as_ref(),
        session_ref.as_ref(),
        None,
    )
    .or_else(|| {
        default_ref
            .clone()
            .filter(|reference| available.contains(reference))
            .or_else(|| available.first().cloned())
    });

    let target = match &selected {
        Some(reference) => config
            .get_provider(&reference.provider)
            .map(|provider| build_model_config(provider, &reference.model_id)),
        None => None,
    };
    let (provider, model_id) = match selected {
        Some(reference) => (reference.provider, reference.model_id),
        None => (session.provider.clone(), session.model_id.clone()),
    };
    drop(config);

    // 用正确的 provider 覆盖注册表里同名裸键，避免跨 provider 同名歧义。
    if let Some(target) = target {
        let mut registry = state.providers.lock().await;
        if let Err(error) = registry.get_or_build(&target) {
            log::warn!("failed to build provider for {provider}/{model_id}: {error}");
        }
    }

    (model_id, skipped)
}

/// 把被跳过的模型同时写进服务端日志与前端执行日志。
fn report_skipped_models(state: &AppState, skipped_models: &[String]) {
    for skipped in skipped_models {
        log::warn!(
            "model '{}' is not registered; falling back to the next candidate",
            skipped
        );
        emit_execution_log(
            &Ui::from_state(state),
            "warn",
            "intent",
            format!("模型 {} 不可用，已回退", skipped),
        );
    }
}

/// 本轮工作区根目录，优先级：会话所属项目的 `projects.path` → 全局 `default_workspace` → 兜底目录。
///
/// 目录不存在时记录告警并返回 `None`（退回进程 CWD），不让整轮失败。
pub(crate) async fn resolve_workspace(
    state: &AppState,
    session: &DbSession,
) -> Option<std::path::PathBuf> {
    // 1) 会话所属项目的路径：项目即项目空间。
    if let Some(project_id) = session.project_id.as_deref() {
        let project = state.db.lock().await.get_project(project_id).ok().flatten();
        if let Some(project) = project {
            let path = std::path::PathBuf::from(project.path.trim());
            if path.is_dir() {
                return Some(path);
            }
            log::warn!(
                "project '{}' path '{}' is not a directory; trying other workspace sources",
                project_id,
                project.path
            );
        }
    }

    // 2) 无项目的会话：全局 default_workspace；3) 兜底目录。
    let candidate = state
        .db
        .lock()
        .await
        .get_setting("default_workspace")
        .ok()
        .flatten();

    let Some(candidate) = candidate.filter(|p| !p.trim().is_empty()) else {
        return Some(crate::config::fallback_workspace_dir(&state.paths));
    };
    let path = std::path::PathBuf::from(candidate.trim());
    if path.is_dir() {
        Some(path)
    } else {
        log::warn!(
            "workspace '{}' is not a directory; using fallback workspace",
            path.display()
        );
        Some(crate::config::fallback_workspace_dir(&state.paths))
    }
}

/// 会话配置里的工具白名单；`config` 缺失或结构不对时返回 `None`（不限制）。
pub(crate) fn session_enabled_tools(session: &DbSession) -> Option<Vec<String>> {
    session.config.as_ref().and_then(|c| {
        serde_json::from_str::<serde_json::Value>(c)
            .ok()
            .and_then(|v| v.get("enabled_tools").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
    })
}

/// 偏好角色 → 运行时 agent 目录里的定义；未知时告警并回退到内置 profile。
fn role_from_catalog<'a>(
    catalog: Option<&'a AgentCatalog>,
    role: &str,
) -> Option<&'a agent_engine::workers::agent_def::ResolvedAgent> {
    let found = catalog.and_then(|catalog| catalog.get(role));
    if found.is_none() {
        log::warn!(
            "agent role '{role}' is missing from the agent catalog; falling back to builtin profiles"
        );
    }
    found
}

/// 把角色工具集与已有上限取交集；上限为 `None` 时角色集合就是新上限。
fn intersect_ceiling(ceiling: Option<Vec<String>>, allowed: &[String]) -> Option<Vec<String>> {
    match ceiling {
        Some(list) => {
            let allowed: std::collections::HashSet<String> = allowed
                .iter()
                .map(|tool| tool.to_ascii_lowercase())
                .collect();
            Some(
                list.into_iter()
                    .filter(|tool| allowed.contains(&tool.to_ascii_lowercase()))
                    .collect(),
            )
        }
        None => Some(allowed.to_vec()),
    }
}

/// 工具白名单：`会话上限 ∩ 意图上限 ∩ 偏好角色工具集`。
///
/// 前两层沿用并集取交集，不允许借「多意图」放宽任何一项；角色层只在新配置
/// 显式给出 `preferred_roles` 时生效——旧意图的 `default_agent` 是 worker
/// 类型而非角色，映射过去会让单 agent 路径丢掉它需要的能力（如 shell）。
///
/// 角色先查运行时 agent 目录（Markdown 定义可覆盖内置角色），未命中再回退
/// 内置静态 profile 并告警。
fn resolve_allowed_tools(
    state: &AppState,
    session: &DbSession,
    policy: &ExecutionPolicy,
    catalog: Option<&AgentCatalog>,
) -> Option<Vec<String>> {
    let session_allowed_tools = session_enabled_tools(session);
    let intent_tools: Vec<Option<Vec<String>>> = policy
        .intents
        .iter()
        .map(|item| item.intent.config.enabled_tools.clone())
        .collect();
    let ceiling = state
        .intent_router
        .resolve_union_tools(session_allowed_tools, &intent_tools);

    // 子会话按自身 agent 定义收窄：Markdown agent 声明的 `tools` 是硬边界，
    // 不能沿用父会话的意图上限（否则子代理能用到自己没声明的工具）。
    if session.kind == "subagent" {
        if let Some(tools) = session
            .agent_id
            .as_deref()
            .and_then(|id| catalog.and_then(|catalog| catalog.get(id)))
            .and_then(|agent| agent.def.tools.clone())
        {
            return intersect_ceiling(ceiling, &tools);
        }
    }

    let role = policy
        .intents
        .iter()
        .find_map(|item| item.intent.config.preferred_roles.first().cloned());

    match role {
        Some(role) => {
            if let Some(agent) = role_from_catalog(catalog, &role) {
                return match agent.def.tools.clone() {
                    Some(tools) => intersect_ceiling(ceiling, &tools),
                    // 目录定义未声明工具集：沿用意图上限，不额外收窄。
                    None => ceiling,
                };
            }
            effective_tools_for_role(&role, ceiling.as_deref(), None)
        }
        None => ceiling,
    }
}

/// 本轮迭代上限：意图预算与偏好角色的轮数上限取较小值。
///
/// 角色只有在新配置显式给出 `preferred_roles` 时参与，旧意图保持原预算；
/// 两侧都没有则沿用全局默认。角色的轮数同样先查 agent 目录的 `steps`。
#[allow(dead_code)]
fn resolve_max_iterations(policy: &ExecutionPolicy, catalog: Option<&AgentCatalog>) -> Option<usize> {
    let budget = policy
        .first()
        .and_then(|item| item.intent.config.budget_cap);
    let role_rounds = policy
        .intents
        .iter()
        .find_map(|item| item.intent.config.preferred_roles.first().cloned())
        .and_then(|role| match role_from_catalog(catalog, &role) {
            Some(agent) => agent.def.steps,
            None => AgentProfile::by_name(&role).map(|profile| profile.max_rounds as usize),
        });

    match (budget, role_rounds) {
        (Some(budget), Some(rounds)) => Some(budget.min(rounds)),
        (Some(budget), None) => Some(budget),
        (None, Some(rounds)) => Some(rounds),
        (None, None) => None,
    }
}

/// 本轮记忆上下文；召回失败时静默降级为「无记忆」。
async fn load_memory_prompt(state: &AppState, content: &str) -> Option<String> {
    state
        .memory
        .build_context_prompt(content, MEMORY_PROMPT_LIMIT)
        .await
        .ok()
        .flatten()
}

/// 长消息阈值：超过该字符数的用户输入被视为「复杂」，注入推理脚手架。
const FAST_SCAFFOLD_MIN_CHARS: usize = 800;

/// 轻量推理脚手架：低置信或长消息时给 fast 路径补一句内部梳理提示。
///
/// 只在 `policy` 有低置信意图或用户输入偏长时注入；零意图的普通聊天不注入，
/// 避免给闲聊加负担。脚手架要求内部推理、不输出，尽量减少额外 token。
fn fast_reasoning_scaffold(
    catalog: &agent_core::prompts::PromptCatalog,
    policy: &ExecutionPolicy,
    content: &str,
) -> Option<String> {
    // 零意图是普通闲聊，不注入脚手架。
    if policy.is_empty() {
        return None;
    }
    let low_confidence = policy.intents.iter().any(|item| item.uncertain);
    let long_message = content.chars().count() >= FAST_SCAFFOLD_MIN_CHARS;
    if !low_confidence && !long_message {
        return None;
    }
    Some(catalog.get(agent_core::prompts::ids::SESSION_SCAFFOLD).to_string())
}

/// 组装 fast 路径消息：系统提示词、人设、意图上下文、推理脚手架、记忆、历史。
fn assemble_fast_messages(
    system_prompt: &str,
    persona: Option<&str>,
    policy: &ExecutionPolicy,
    task_protocol: Option<&str>,
    scaffold: Option<&str>,
    memory: Option<&str>,
    messages: &[DbMessage],
) -> Vec<Message> {
    let mut fast_messages: Vec<Message> = Vec::new();
    fast_messages.push(Message::system(system_prompt.to_string()));
    if let Some(persona) = persona {
        fast_messages.push(Message::system(persona.to_string()));
    }
    if let Some(intent) = intent_context_block(policy) {
        fast_messages.push(Message::system(intent));
    }
    if let Some(protocol) = task_protocol {
        fast_messages.push(Message::system(protocol.to_string()));
    }
    if let Some(scaffold) = scaffold {
        fast_messages.push(Message::system(scaffold.to_string()));
    }
    if let Some(memory) = memory {
        fast_messages.push(Message::system(memory.to_string()));
    }
    fast_messages.extend(history_messages(messages));
    fast_messages
}

/// 模型配置了上下文窗口时压缩历史；未配置则原样返回。
async fn compress_context_if_needed(
    state: &AppState,
    session_id: &str,
    model_id: &str,
    fast_messages: Vec<Message>,
) -> Result<Vec<Message>> {
    let context_window = state
        .config
        .lock()
        .await
        .providers
        .iter()
        .flat_map(|provider| provider.models.iter())
        .find(|model| model.id == model_id)
        .and_then(|model| model.context_window)
        .map(|value| value as usize);

    let Some(ctx) = context_window else {
        return Ok(fast_messages);
    };

    let db = state.db.lock().await;
    agent_features::session::lifecycle::compactor::compress_context(
        &db,
        session_id,
        fast_messages,
        ctx,
    )
}

// ── 模型解析 ──────────────────────────────────────────────────────────────

/// 纯函数：按 `intent > persona > session > default` 取第一个非空候选。
pub(crate) fn resolve_model_ref(
    intent: Option<&crate::config::ModelRef>,
    persona: Option<&crate::config::ModelRef>,
    session: Option<&crate::config::ModelRef>,
    default: Option<&crate::config::ModelRef>,
) -> Option<crate::config::ModelRef> {
    intent.or(persona).or(session).or(default).cloned()
}

/// 用 provider 凭证 + 模型名构造瞬态 [`ModelConfig`]，供注册表惰性构建。
fn build_model_config(
    provider: &crate::config::ProviderConfig,
    model_id: &str,
) -> agent_llm::model::ModelConfig {
    let api_key =
        agent_core::keychain::resolve_provider_key(&provider.id, Some(model_id), &provider.api_key);
    agent_llm::model::ModelConfig {
        id: model_id.to_string(),
        name: model_id.to_string(),
        display_name: model_id.to_string(),
        provider: provider.id.clone(),
        client: provider.resolved_client(),
        headers: provider.headers.clone(),
        api_key,
        base_url: if provider.base_url.trim().is_empty() {
            None
        } else {
            Some(provider.base_url.clone())
        },
        is_default: false,
        enabled: true,
        context_window: provider
            .models
            .iter()
            .find(|model| model.id == model_id)
            .and_then(|model| model.context_window),
        max_tokens: None,
    }
}

// ── 深度上下文 ────────────────────────────────────────────────────────────

/// 组装 planner 上下文：回合配置、记忆、最近
/// [`DEEP_CONTEXT_MESSAGE_LIMIT`] 条持久化消息，整体不超过 `limit` 字符。
///
/// 配置块在构造上就不会被截断：历史预算等于 `limit` 减去固定段落，所以
/// 截断丢掉的是旧对话文本，而不是会话指令。
pub(crate) fn build_deep_context(
    system_block: Option<&str>,
    memory: Option<&str>,
    messages: &[DbMessage],
    limit: usize,
) -> String {
    let mut fixed = String::new();

    if let Some(block) = system_block.map(str::trim).filter(|b| !b.is_empty()) {
        fixed.push_str("## 回合配置\n");
        fixed.push_str(block);
        fixed.push_str("\n\n");
    }

    if let Some(memory) = memory.map(str::trim).filter(|m| !m.is_empty()) {
        fixed.push_str(memory);
        fixed.push_str("\n\n");
    }

    let history: Vec<String> = messages
        .iter()
        .rev()
        .take(DEEP_CONTEXT_MESSAGE_LIMIT)
        .rev()
        .map(|m| format!("{}: {}", m.role, m.content))
        .collect();
    let history_text = history.join("\n");

    let remaining = limit.saturating_sub(fixed.chars().count());
    let history_text = truncate_tail(&history_text, remaining);

    let mut block = fixed;
    block.push_str(&history_text);
    truncate_tail(&block, limit)
}

/// 截断时保留末尾 `limit` 个字符（即最新的上下文）。
fn truncate_tail(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().rev().take(limit).collect();
    chars.reverse();
    chars.into_iter().collect()
}

// ── 深度失败的降级选择 ────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeepFailureAction {
    /// 什么都还没执行：可以安全地退回 fast 路径回答。
    FallbackToFast,
    /// 步骤已经跑过（产生了副作用）：只能返回已有结果。
    ReturnPartial,
}

/// 执行前失败可以降级；执行中失败绝不能重放副作用。
pub(crate) fn deep_failure_action(execution_started: bool) -> DeepFailureAction {
    if execution_started {
        DeepFailureAction::ReturnPartial
    } else {
        DeepFailureAction::FallbackToFast
    }
}

// ── 执行辅助 ──────────────────────────────────────────────────────────────

enum DeepAttempt {
    Completed { text: String },
    Partial { text: String, failed_step: String },
    PlannerFailed { error: String },
}

/// 本回合可启动的子代理与运行级权限。
///
/// 子会话不再向下派生子代理，避免无界递归；主会话只暴露按 mode 过滤后的
/// 可见项（意图白名单在 `intent_plan` 层进一步收窄）。
fn subagent_run_config(
    state: &AppState,
    turn: &PreparedTurn,
) -> (
    Option<Vec<(String, String)>>,
    Option<agent_engine::tools::policy::RunPolicy>,
) {
    let Ok(catalog) = state.agents.read() else {
        return (None, None);
    };
    let session = &turn.session;
    let policy = session
        .agent_id
        .as_deref()
        .and_then(|id| catalog.get(id))
        .map(agent_engine::tools::policy::compile_policy);
    let agents = if session.kind == "subagent" {
        None
    } else {
        // 意图白名单：非空时只保留被点名的 agent；空表示不额外限制。
        let whitelist: Vec<&str> = turn
            .policy
            .intents
            .iter()
            .flat_map(|policy| {
                policy
                    .intent
                    .config
                    .allowed_subagents
                    .iter()
                    .map(String::as_str)
            })
            .collect();
        let mut visible: Vec<(String, String)> = catalog
            .visible_subagents()
            .into_iter()
            .filter(|(id, _)| whitelist.is_empty() || whitelist.contains(id))
            .map(|(id, description)| (id.to_string(), description.to_string()))
            .collect();
        visible.sort();
        (!visible.is_empty()).then_some(visible)
    };
    (agents, policy)
}

/// 本回合的任务工具条目：统一暴露 `todo_write`。
///
/// 任务模式已收敛为 auto / todo；手动模式预置锁定。会话未显式设置时按 `auto` 处理。
fn task_tool_entries(
    state: &AppState,
    turn: &PreparedTurn,
) -> Option<Vec<agent_engine::tools::convert::ToolEntry>> {
    let mode = TaskMode::parse(&turn.session.task_mode).unwrap_or_default();
    // 子会话不再向下编排；工具关闭时不注入任何任务工具。
    if turn.session.kind == "subagent" || !turn.tools_enabled {
        return None;
    }
    let store = Arc::new(crate::task_runtime::DbTaskStateStore::new(
        state.db.clone(),
        state.events.clone(),
    ));
    let session_id = turn.session.id.clone();
    let turn_state = Arc::new(match mode {
        TaskMode::Auto => agent_engine::tools::task::TaskTurn::new(session_id, store),
        pinned => agent_engine::tools::task::TaskTurn::pinned(session_id, pinned, store),
    });
    let extras: Vec<_> = crate::task_protocol::allowed_task_tools(mode)
        .iter()
        .filter_map(|name| match *name {
            "todo_write" => Some(agent_engine::tools::convert::into_dynamic(
                agent_engine::tools::todo_write::TodoWrite::new(turn_state.clone()),
            )),
            _ => None,
        })
        .collect();
    (!extras.is_empty()).then_some(extras)
}

/// 读取会话当前待办载荷中未完成的事项；读取或解析失败时返回空列表。
async fn pending_todos(state: &AppState, session_id: &str) -> Vec<String> {
    let db = state.db.lock().await;
    match db.load_session_task_state(session_id) {
        Ok(Some(task_state)) => crate::turn_harness::pending_todo_items(&task_state.payload),
        _ => Vec::new(),
    }
}

/// 按回合配置构造工具循环；流式/非流式与各段共用同一组 builder 参数。
fn build_tool_loop(state: &AppState, turn: &PreparedTurn, per_segment_turns: usize) -> ToolLoop {
    let (subagent_agents, agent_policy) = subagent_run_config(state, turn);
    // 单段回合上限至少 1，避免预算为 0 时工具循环立刻无效结束。
    let max_turns = per_segment_turns.clamp(1, 100);
    ToolLoop::new(state.providers.clone(), state.tools.clone())
        .with_workspace(turn.workspace.clone())
        .with_trace(Some(TraceCtx {
            sink: state.llm_traces.clone(),
            turn_id: turn.turn_id.clone(),
            session_id: turn.session.id.clone(),
            stage: "execute".to_string(),
        }))
        .with_session_id(Some(turn.session.id.clone()))
        .with_policy(agent_policy)
        .with_subagent_agents(subagent_agents)
        .with_task_extras(task_tool_entries(state, turn))
        .with_max_iterations(max_turns)
}

/// 读取当前预算：锁内复制纯值后立即释放配置锁。
async fn harness_budget(state: &AppState) -> HarnessBudget {
    let config = state.config.lock().await;
    config.harness.to_budget()
}

/// 一段执行的汇总结果，供段循环构造 [`SegmentSummary`]。
struct SegmentOutcome {
    text: String,
    end: SegmentEnd,
    turns_used: usize,
    failed_tools: usize,
}

/// 消费一段流式事件：落库工具调用/结果并写日志；`app_handle` 为 `None` 时
/// 不向前端推任何实时事件（非流式路径复用同一套持久化逻辑）。
async fn consume_segment_stream(
    state: &AppState,
    app_handle: Option<&Ui>,
    turn: &PreparedTurn,
    mut stream: tokio::sync::mpsc::Receiver<StreamEvent>,
    per_segment_turns: usize,
) -> SegmentOutcome {
    let sess_id = turn.session.id.clone();
    let mut full_content = String::new();
    let mut tool_calls = 0usize;
    let mut failed_tools = 0usize;
    let mut end = SegmentEnd::Completed;
    let mut tool_starts: HashMap<String, (String, std::time::Instant)> = HashMap::new();
    let model_started = std::time::Instant::now();

    if let Some(ui) = app_handle {
        emit_phase(ui, "thinking");
    }

    while let Some(chunk) = stream.recv().await {
        match chunk {
            StreamEvent::Content(text) => {
                full_content.push_str(&text);
                if let Some(ui) = app_handle {
                    emit_content(ui, text);
                }
            }
            StreamEvent::ToolCall(tool_call) => {
                tool_calls += 1;
                // 先把 assistant 的工具调用落库，保证顺序是
                // assistant(call) → tool(result) → assistant(final)。
                tool_starts.insert(
                    tool_call.id.clone(),
                    (
                        clip_text(&tool_call.arguments.to_string(), 2000),
                        std::time::Instant::now(),
                    ),
                );
                persist_tool_call(state, &sess_id, &tool_call).await;
                if let Some(ui) = app_handle {
                    emit_tool_status(
                        ui,
                        ToolCallEvent {
                            id: tool_call.id,
                            name: tool_call.name,
                            status: "calling".to_string(),
                            result: None,
                            is_error: false,
                            arguments: Some(tool_call.arguments),
                        },
                        Some("executing_tool"),
                    );
                }
            }
            StreamEvent::ToolResult(tool_result) => {
                // 工具结果落库后才能进入会话历史。
                persist_tool_result(state, &sess_id, &tool_result).await;
                if tool_result.is_error {
                    failed_tools += 1;
                }

                let (arguments, elapsed_ms) = match tool_starts.remove(&tool_result.call_id) {
                    Some((args, started)) => (args, Some(started.elapsed().as_millis() as u64)),
                    None => (String::new(), None),
                };
                let title = format!("调用工具 {}", tool_result.name);
                let summary = format!(
                    "{} · {:.1}s",
                    if tool_result.is_error {
                        "失败"
                    } else {
                        "成功"
                    },
                    elapsed_ms.unwrap_or(0) as f64 / 1000.0
                );
                log_turn(
                    state,
                    Some(&turn.turn_id),
                    "execute",
                    if tool_result.is_error {
                        "error"
                    } else {
                        "info"
                    },
                    &title,
                    summary,
                    Some(serde_json::json!({
                        "tool": tool_result.name.clone(),
                        "is_error": tool_result.is_error,
                        "elapsed_ms": elapsed_ms,
                        "arguments": arguments,
                        "result": clip_text(&tool_result.result, 4000),
                    })),
                );

                if let Some(ui) = app_handle {
                    emit_tool_status(
                        ui,
                        ToolCallEvent {
                            id: tool_result.call_id,
                            name: tool_result.name,
                            status: tool_status(tool_result.is_error).to_string(),
                            result: Some(tool_result.result),
                            is_error: tool_result.is_error,
                            arguments: None,
                        },
                        None,
                    );
                    // 工具结果返回后模型会继续思考 —— 重新上报 thinking 阶段。
                    emit_phase(ui, "thinking");
                }
            }
            StreamEvent::Error(message) => {
                log::error!("streaming segment failed: {}", message);
                end = SegmentEnd::Failed(message);
            }
            StreamEvent::TurnLimitReached => {
                // 工具循环触达上限：按段结束处理，等待随后的 Done。
                log::warn!("streaming segment reached max turns limit");
                end = SegmentEnd::HitTurnLimit;
            }
            StreamEvent::Done => break,
        }
    }

    // 模型生成耗时（含多轮工具往返）与输出规模。
    let elapsed_ms = model_started.elapsed().as_millis() as u64;
    log_turn(
        state,
        Some(&turn.turn_id),
        "execute",
        "info",
        "模型生成",
        format!(
            "耗时 {:.1}s · 输出 {} 字",
            elapsed_ms as f64 / 1000.0,
            full_content.chars().count()
        ),
        Some(serde_json::json!({
            "model_id": turn.model_id,
            "messages": turn.fast_messages.len(),
            "output_chars": full_content.chars().count(),
            "answer": full_content.clone(),
            "elapsed_ms": elapsed_ms,
        })),
    );

    let turns_used = match end {
        SegmentEnd::HitTurnLimit => per_segment_turns.clamp(1, 100),
        _ => tool_calls.max(1),
    };

    SegmentOutcome {
        text: full_content,
        end,
        turns_used,
        failed_tools,
    }
}

/// 根据决策与当前进度生成下一段简报（续跑模板或收尾核对模板）。
fn next_briefing(
    turn: &PreparedTurn,
    budget: &HarnessBudget,
    tracker: &HarnessTracker,
    summary: &SegmentSummary,
    closure: bool,
) -> String {
    let template = if closure {
        turn.prompt_catalog
            .get(agent_core::prompts::ids::SESSION_CLOSURE)
    } else {
        turn.prompt_catalog
            .get(agent_core::prompts::ids::SESSION_CONTINUATION)
    };
    build_continuation_briefing(
        template,
        &turn.user_content,
        summary,
        budget.total_turns.saturating_sub(tracker.turns_used()),
        tracker.segment_no(),
        budget.max_segments,
    )
}

/// 把续跑简报追加到消息列表：有上一段输出时先补 assistant 文本，再追加 user 简报。
fn append_briefing(messages: &mut Vec<Message>, last_text: &str, briefing: &str) {
    if !last_text.trim().is_empty() {
        messages.push(Message::assistant(last_text.to_string()));
    }
    *messages = next_segment_messages(messages, briefing);
}

/// 统一回合执行器的流式路径：按段循环运行工具循环并自动续跑/收尾。
async fn execute_harness_streaming(
    state: &AppState,
    app_handle: &Ui,
    turn: &PreparedTurn,
) -> Result<String> {
    let budget = harness_budget(state).await;
    let per_segment_turns = budget.per_segment_turns.clamp(1, 100);
    let mut tracker = HarnessTracker::new(turn.user_content.clone(), budget);
    let started = std::time::Instant::now();

    // 记录完整提示词：模型调用的完整输入（messages）。
    log_turn(
        state,
        Some(&turn.turn_id),
        "question",
        "info",
        "完整提示词",
        format!("{} 条消息", turn.fast_messages.len()),
        Some(serde_json::json!({
            "messages": turn.fast_messages.clone(),
        })),
    );

    let mut messages = turn.fast_messages.clone();

    loop {
        let agent = build_tool_loop(state, turn, per_segment_turns);
        let stream = agent
            .run_stream(
                &turn.model_id,
                messages.clone(),
                turn.tools_enabled,
                turn.allowed_tools.clone(),
            )
            .await?;
        let outcome =
            consume_segment_stream(state, Some(app_handle), turn, stream, per_segment_turns).await;
        let pending = pending_todos(state, &turn.session.id).await;
        let summary = SegmentSummary {
            end: outcome.end.clone(),
            turns_used: outcome.turns_used,
            text: outcome.text.clone(),
            failed_tools: outcome.failed_tools,
            pending_todos: pending,
        };
        let decision = tracker.on_segment(&summary, started.elapsed().as_secs());
        match decision {
            HarnessDecision::Continue { .. } | HarnessDecision::Closure { .. } => {
                let closure = matches!(decision, HarnessDecision::Closure { .. });
                let briefing = next_briefing(turn, &budget, &tracker, &summary, closure);
                let first_line = briefing.lines().next().unwrap_or("").trim().to_string();
                emit_execution_log(
                    app_handle,
                    "info",
                    "planner",
                    format!(
                        "{}{}/{}：{}",
                        if closure { "收尾核对 " } else { "续跑 " },
                        tracker.segment_no(),
                        budget.max_segments,
                        clip_text(&first_line, 120)
                    ),
                );
                append_briefing(&mut messages, &outcome.text, &briefing);
                emit_phase(app_handle, "thinking");
            }
            HarnessDecision::Finish { text, .. } => {
                let final_text = if !text.trim().is_empty() {
                    text
                } else if !outcome.text.trim().is_empty() {
                    outcome.text.clone()
                } else {
                    String::new()
                };
                // 预算耗尽生成的收尾文本是新的内容，需要流式补发一次。
                if final_text != outcome.text && !final_text.is_empty() {
                    emit_content(app_handle, final_text.clone());
                }
                emit_done(app_handle, final_text.clone(), "completed");
                return Ok(final_text);
            }
            HarnessDecision::Abort { error } => {
                log::error!("turn harness aborted: {}", error);
                emit_done(app_handle, String::new(), "failed");
                return Err(AppError::Provider(error));
            }
        }
    }
}

/// 统一回合执行器的非流式路径：复用事件收集与段决策，但不推实时事件。
async fn execute_harness_non_streaming(state: &AppState, turn: &PreparedTurn) -> Result<String> {
    let budget = harness_budget(state).await;
    let per_segment_turns = budget.per_segment_turns.clamp(1, 100);
    let mut tracker = HarnessTracker::new(turn.user_content.clone(), budget);
    let started = std::time::Instant::now();
    let mut messages = turn.fast_messages.clone();

    loop {
        let agent = build_tool_loop(state, turn, per_segment_turns);
        let stream = agent
            .run_stream(
                &turn.model_id,
                messages.clone(),
                turn.tools_enabled,
                turn.allowed_tools.clone(),
            )
            .await?;
        let outcome =
            consume_segment_stream(state, None, turn, stream, per_segment_turns).await;
        let pending = pending_todos(state, &turn.session.id).await;
        let summary = SegmentSummary {
            end: outcome.end.clone(),
            turns_used: outcome.turns_used,
            text: outcome.text.clone(),
            failed_tools: outcome.failed_tools,
            pending_todos: pending,
        };
        let decision = tracker.on_segment(&summary, started.elapsed().as_secs());
        match decision {
            HarnessDecision::Continue { .. } | HarnessDecision::Closure { .. } => {
                let closure = matches!(decision, HarnessDecision::Closure { .. });
                let briefing = next_briefing(turn, &budget, &tracker, &summary, closure);
                append_briefing(&mut messages, &outcome.text, &briefing);
            }
            HarnessDecision::Finish { text, .. } => {
                if !text.trim().is_empty() {
                    return Ok(text);
                }
                if !outcome.text.trim().is_empty() {
                    return Ok(outcome.text);
                }
                return Ok(String::new());
            }
            HarnessDecision::Abort { error } => {
                log::error!("turn harness aborted: {}", error);
                return Err(AppError::Provider(error));
            }
        }
    }
}

/// deep 路径的非流式执行：planner 失败则降级到 fast，执行失败则返回部分结果。
#[allow(dead_code)]
async fn execute_deep_non_streaming(state: &AppState, turn: &PreparedTurn) -> Result<String> {
    let ui = Ui::from_state(state);
    let attempt = run_deep_turn(state, turn, &ui, false).await;

    match attempt {
        DeepAttempt::PlannerFailed { error } => {
            log::error!("deep planning failed, falling back to fast path: {}", error);
            emit_execution_log(
                &ui,
                "error",
                "planner",
                format!("计划生成失败，降级到普通聊天模式: {}", error),
            );
            // 降级分支的判定与流式路径共用，避免「规划失败 vs 步骤失败」
            // 两条规则各写一份后走偏。
            match deep_failure_action(false) {
                DeepFailureAction::FallbackToFast => {
                    execute_harness_non_streaming(state, turn).await
                }
                DeepFailureAction::ReturnPartial => unreachable!(),
            }
        }
        DeepAttempt::Completed { text } => Ok(text),
        DeepAttempt::Partial { text, failed_step } => {
            log::warn!(
                "deep execution failed at step '{}'; returning partial result",
                failed_step
            );
            Ok(text)
        }
    }
}

/// 根据工具是否失败，计算上报给前端的工具调用状态。
///
/// 状态值与前端 `ChatArea.tsx` 的渲染分支一一对应：
/// `completed` 显示绿色对勾，`failed` 显示红色叉号。
fn tool_status(is_error: bool) -> &'static str {
    if is_error {
        "failed"
    } else {
        "completed"
    }
}

///
/// 先于工具结果落库，历史顺序才能保持
/// `assistant(call)` → `tool(result)` → `assistant(final)`。
async fn persist_tool_call(
    state: &AppState,
    session_id: &str,
    call: &agent_engine::fast_loop::ToolCallInfo,
) {
    use rig::message::{ToolCall, ToolFunction, ToolName};

    let Ok(name) = ToolName::new(call.name.clone()) else {
        log::warn!(
            "skipping persistence of tool call with invalid name: {}",
            call.name
        );
        return;
    };
    let tool_call = ToolCall::from_wire(
        call.id.clone(),
        ToolFunction::new(name, call.arguments.clone()),
    );

    let row = DbMessage {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.to_string(),
        role: "assistant".to_string(),
        content: String::new(),
        tool_calls: serde_json::to_string(&vec![tool_call]).ok(),
        tool_call_id: None,
        tool_name: None,
        tokens: None,
        created_at: Utc::now().to_rfc3339(),
    };

    let db = state.db.lock().await;
    if let Err(e) = db.insert_message(&row) {
        log::error!("failed to persist tool call '{}': {}", call.id, e);
    }
}

/// 把一条工具结果写入消息表。
///
/// 写入失败不中断流式响应，但必须留下日志：静默丢弃会让工具输出从会话
/// 历史里消失，模型下一轮就看不到自己刚查到的内容。
async fn persist_tool_result(
    state: &AppState,
    session_id: &str,
    tool_result: &agent_engine::fast_loop::ToolResultInfo,
) {
    let db = state.db.lock().await;
    let tool_msg = DbMessage {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.to_string(),
        role: "tool".to_string(),
        content: tool_result.result.clone(),
        tool_calls: None,
        tool_call_id: Some(tool_result.call_id.clone()),
        tool_name: Some(tool_result.name.clone()),
        tokens: None,
        created_at: Utc::now().to_rfc3339(),
    };
    if let Err(e) = db.insert_message(&tool_msg) {
        log::error!(
            "failed to persist tool result for call '{}': {}",
            tool_msg.tool_call_id.as_deref().unwrap_or("<none>"),
            e
        );
    }
}

/// 发送一个只携带阶段名的空 chunk（文本与工具调用字段都为空）。
fn emit_phase(app_handle: &Ui, phase: &str) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content: String::new(),
            done: false,
            tool_calls: None,
            phase: Some(phase.to_string()),
        },
    );
}

/// 发送一个增量文本 chunk，不改变当前阶段。
fn emit_content(app_handle: &Ui, text: String) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content: text,
            done: false,
            tool_calls: None,
            phase: None,
        },
    );
}

/// 发送一次工具调用状态变化，`phase` 为 `None` 时保持前端当前阶段。
fn emit_tool_status(app_handle: &Ui, tool_call: ToolCallEvent, phase: Option<&str>) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content: String::new(),
            done: false,
            tool_calls: Some(vec![tool_call]),
            phase: phase.map(str::to_string),
        },
    );
}

/// 发送结束 chunk；`phase` 取 `completed` 或 `failed`。
fn emit_done(app_handle: &Ui, content: String, phase: &str) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content,
            done: true,
            tool_calls: None,
            phase: Some(phase.to_string()),
        },
    );
}

/// deep 路径的流式执行：计划执行结果以 `plan_progress` 事件推送，
/// 最终文本作为一个结束 chunk 发出。
#[allow(dead_code)]
async fn execute_deep_streaming(
    state: &AppState,
    app_handle: &Ui,
    turn: &PreparedTurn,
) -> Result<String> {
    let attempt = run_deep_turn(state, turn, app_handle, true).await;

    match attempt {
        DeepAttempt::PlannerFailed { error } => {
            log::error!("deep planning failed, falling back to fast path: {}", error);
            emit_execution_log(
                app_handle,
                "warn",
                "degradation",
                format!("深度编排降级为快速回答：{}", error),
            );
            match deep_failure_action(false) {
                DeepFailureAction::FallbackToFast => {
                    execute_harness_streaming(state, app_handle, turn).await
                }
                DeepFailureAction::ReturnPartial => unreachable!(),
            }
        }
        DeepAttempt::Completed { text } => {
            emit_done(app_handle, text.clone(), "completed");
            Ok(text)
        }
        DeepAttempt::Partial { text, failed_step } => {
            log::warn!(
                "deep execution failed at step '{}'; returning partial result",
                failed_step
            );
            // runtime 已经发过 `plan_failed`；这里只是把聊天回合本身标记为
            // 失败，不重跑任何步骤。
            emit_done(app_handle, text.clone(), "failed");
            Ok(text)
        }
    }
}

/// 以 `Interactive` 作用域规划并执行一个深度回合。
///
/// 执行期间注册 `ExecutionHandle`，让现有的 cancel 命令能停掉它；无论成功
/// 失败都会移除句柄，避免 `active_executions` 泄漏。
async fn run_deep_turn(
    state: &AppState,
    turn: &PreparedTurn,
    app_handle: &Ui,
    forward_progress: bool,
) -> DeepAttempt {
    // 规划阶段对前端可见：deep 路径先报 planning，拿到计划后回到 deep_think。
    if forward_progress {
        emit_phase(app_handle, "planning");
    }
    let plan = match plan_deep_turn(state, turn).await {
        Ok(plan) => plan,
        Err(error) => return DeepAttempt::PlannerFailed { error },
    };
    if forward_progress {
        emit_phase(app_handle, "deep_think");
    }

    let total_steps = plan.steps.len();
    log_turn(
        state,
        Some(&turn.turn_id),
        "plan",
        "info",
        "生成执行计划",
        format!("{total_steps} 步，开始执行"),
        Some(serde_json::json!({
            "plan_id": plan.id,
            "steps": plan.steps.iter().map(|step| serde_json::json!({
                "label": step.label,
                "intent": step.intent_id,
            })).collect::<Vec<_>>(),
        })),
    );
    emit_execution_log(
        app_handle,
        "info",
        "planner",
        format!("计划生成成功: {} 步", total_steps),
    );

    // 不 emit `plan_generated`：聊天回合不能弹出计划确认框，进度事件才是
    // 唯一的 UI 信号。
    let handle = ExecutionHandle::new(turn.session.id.clone(), plan.id.clone());
    let cancel_flag = handle.cancel_flag.clone();
    let pause_flag = handle.pause_flag.clone();
    state
        .active_executions
        .lock()
        .await
        .insert(turn.session.id.clone(), handle);

    let runtime = ExecutionRuntime::new(
        state.providers.clone(),
        state.tools.clone(),
        state.db.clone(),
    )
    .with_agent_catalog(state.agents.read().ok().map(|guard| Arc::clone(&guard)))
    .with_prompts(state.prompts.clone())
    .with_session_id(Some(turn.session.id.clone()))
    .with_resolver(state.tool_resolver.clone())
    .with_usage_sink(state.usage_sink())
    .with_events(state.events.clone())
    .with_tool_policy(turn.allowed_tools.clone(), turn.tools_enabled)
    // 子任务只带角色提示：会话人格、意图与任务协议都不进 agent_task。
    .with_system_prompt(None)
    .with_max_iterations(turn.max_iterations)
    // 步骤没写模型的旧计划也要跑会话模型，别退回全局默认。
    .with_session_model(Some(turn.model_id.clone()))
    .with_workspace(turn.workspace.clone())
    .with_trace(Some(TraceCtx {
        sink: state.llm_traces.clone(),
        turn_id: turn.turn_id.clone(),
        session_id: turn.session.id.clone(),
        stage: "execute".to_string(),
    }));

    let (event_tx, event_rx) = tokio::sync::mpsc::channel::<PlanProgressEvent>(32);
    let forwarder = spawn_progress_forwarder(app_handle, event_rx, forward_progress);

    let result = runtime
        .run(
            plan,
            event_tx,
            cancel_flag,
            pause_flag,
            PlanRunMode::Interactive,
        )
        .await;

    if let Some(forwarder) = forwarder {
        let _ = forwarder.await;
    }
    state
        .active_executions
        .lock()
        .await
        .remove(&turn.session.id);

    match result {
        Ok(outcome) => {
            log_completed_steps(state, &turn.turn_id, &outcome.completed, total_steps);
            log_turn(
                state,
                Some(&turn.turn_id),
                "review",
                "info",
                "评审",
                "通过",
                Some(serde_json::json!({ "completed_steps": outcome.completed.len() })),
            );
            DeepAttempt::Completed {
                text: deep_success_text(&outcome.completed, total_steps),
            }
        }
        Err(failure) => {
            log_completed_steps(state, &turn.turn_id, &failure.completed, total_steps);
            log_turn(
                state,
                Some(&turn.turn_id),
                "review",
                "warn",
                "评审",
                "需要修正",
                Some(serde_json::json!({
                    "failed_step": failure.failed_step,
                    "message": failure.message,
                })),
            );
            match deep_failure_action(true) {
                DeepFailureAction::ReturnPartial => {
                    emit_execution_log(
                        app_handle,
                        "error",
                        "execution",
                        format!(
                            "执行在第「{}」步失败: {}",
                            failure.failed_step, failure.message
                        ),
                    );
                    DeepAttempt::Partial {
                        text: deep_partial_text(&failure),
                        failed_step: failure.failed_step,
                    }
                }
                DeepFailureAction::FallbackToFast => unreachable!(),
            }
        }
    }
}

/// 以 `Planned` 模式顺序执行一个已确认的会话计划。
///
/// 计划在确认前已落库为 `pending`；这里只接受 `pending` 计划（`cancelled`
/// 或已在执行的计划会被拒绝），因此「确认前无副作用」由状态机保证。
///
/// 执行结果按步骤顺序落成 assistant 消息，最终综合结果（各步骤文本按顺序
/// 用空行拼接）作为结束 chunk 推给前端。
pub(crate) async fn execute_planned_turn(
    state: &AppState,
    app_handle: &Ui,
    turn: &PreparedTurn,
    plan_id: &str,
) -> Result<String> {
    let plan = {
        let db = state.db.lock().await;
        crate::intent_plan::load_confirmable_plan(&db, &turn.session.id, plan_id)?
    };
    let total_steps = plan.steps.len();
    log_turn(
        state,
        Some(&turn.turn_id),
        "confirm",
        "info",
        "确认计划",
        format!("用户确认，开始执行 {total_steps} 步"),
        Some(serde_json::json!({
            "plan_id": plan.id,
            "steps": plan.steps.iter().map(|step| serde_json::json!({
                "label": step.label,
                "intent": step.intent_id,
            })).collect::<Vec<_>>(),
        })),
    );

    emit_execution_log(
        app_handle,
        "info",
        "planner",
        format!("计划已确认，开始执行: {total_steps} 步"),
    );

    let handle = ExecutionHandle::new(turn.session.id.clone(), plan.id.clone());
    let cancel_flag = handle.cancel_flag.clone();
    let pause_flag = handle.pause_flag.clone();
    state
        .active_executions
        .lock()
        .await
        .insert(turn.session.id.clone(), handle);

    let runtime = ExecutionRuntime::new(
        state.providers.clone(),
        state.tools.clone(),
        state.db.clone(),
    )
    .with_agent_catalog(state.agents.read().ok().map(|guard| Arc::clone(&guard)))
    .with_prompts(state.prompts.clone())
    .with_session_id(Some(turn.session.id.clone()))
    .with_resolver(state.tool_resolver.clone())
    .with_events(state.events.clone())
    // 步骤级白名单是权威来源；运行级只保留工具总开关。
    .with_tool_policy(None, turn.tools_enabled)
    // 子任务只带角色提示：会话人格、意图与任务协议都不进 agent_task。
    .with_system_prompt(None)
    .with_max_iterations(turn.max_iterations)
    // 计划步骤不是模型自己生成就是旧版本落库的；缺 `model_id` 时用会话模型。
    .with_session_model(Some(turn.model_id.clone()))
    .with_workspace(turn.workspace.clone())
    .with_trace(Some(TraceCtx {
        sink: state.llm_traces.clone(),
        turn_id: turn.turn_id.clone(),
        session_id: turn.session.id.clone(),
        stage: "execute".to_string(),
    }));

    let (event_tx, event_rx) = tokio::sync::mpsc::channel::<PlanProgressEvent>(32);
    let forwarder = spawn_progress_forwarder(app_handle, event_rx, true);

    let result = runtime
        .run(
            plan,
            event_tx,
            cancel_flag,
            pause_flag,
            PlanRunMode::Planned,
        )
        .await;

    if let Some(forwarder) = forwarder {
        let _ = forwarder.await;
    }
    state
        .active_executions
        .lock()
        .await
        .remove(&turn.session.id);

    match result {
        Ok(outcome) => {
            log_completed_steps(state, &turn.turn_id, &outcome.completed, total_steps);
            log_turn(
                state,
                Some(&turn.turn_id),
                "review",
                "info",
                "评审",
                "通过",
                Some(serde_json::json!({ "completed_steps": outcome.completed.len() })),
            );
            let text =
                persist_plan_outcome(state, &turn.session.id, &outcome.completed, None).await;
            emit_done(app_handle, text.clone(), "completed");
            Ok(text)
        }
        Err(failure) => {
            log_completed_steps(state, &turn.turn_id, &failure.completed, total_steps);
            log_turn(
                state,
                Some(&turn.turn_id),
                "review",
                "warn",
                "评审",
                "需要修正",
                Some(serde_json::json!({
                    "failed_step": failure.failed_step,
                    "message": failure.message,
                })),
            );
            emit_execution_log(
                app_handle,
                "error",
                "execution",
                format!(
                    "执行在第「{}」步失败: {}",
                    failure.failed_step, failure.message
                ),
            );
            let reason = format!(
                "执行在第「{}」步失败：{}",
                failure.failed_step, failure.message
            );
            let text =
                persist_plan_outcome(state, &turn.session.id, &failure.completed, Some(&reason))
                    .await;
            emit_done(app_handle, text.clone(), "failed");
            Ok(text)
        }
    }
}

/// 把已完成步骤的结果按顺序落成 assistant 消息，返回最终综合文本。
///
/// `combined_result()` 就是各步骤文本按空行拼接，因此逐条落库后历史里就包含
/// 完整轨迹与最终综合结果；只有失败原因这类额外文本才单独补一条消息。
async fn persist_plan_outcome(
    state: &AppState,
    session_id: &str,
    completed: &[CompletedStep],
    failure_reason: Option<&str>,
) -> String {
    let final_text = plan_outcome_text(completed, failure_reason);
    let contents = plan_result_contents(completed, failure_reason);

    let base = Utc::now();
    let messages: Vec<DbMessage> = contents
        .into_iter()
        .enumerate()
        .map(|(index, content)| DbMessage {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            role: "assistant".to_string(),
            content,
            tool_calls: None,
            tool_call_id: None,
            tool_name: None,
            tokens: None,
            created_at: (base + chrono::Duration::microseconds(index as i64)).to_rfc3339(),
        })
        .collect();

    {
        let db = state.db.lock().await;
        for row in &messages {
            if let Err(error) = db.insert_message(row) {
                log::error!(
                    "failed to persist plan result for session '{}': {}",
                    session_id,
                    error
                );
            }
        }
    }

    final_text
}

/// 计划执行结果要落成哪些 assistant 消息（按顺序）。
///
/// 每个已完成步骤一条，保持历史里的完整轨迹；失败时补一条说明失败的最终
/// 消息；全部成功但没有任何文本产出时补一条步骤摘要。
pub(crate) fn plan_result_contents(
    completed: &[CompletedStep],
    failure_reason: Option<&str>,
) -> Vec<String> {
    let mut contents: Vec<String> = completed.iter().filter_map(completed_step_text).collect();

    match failure_reason {
        Some(reason) => contents.push(reason.to_string()),
        None if contents.is_empty() => contents.push(format!(
            "计划已执行完成（{} 步），但没有产生文本结果。",
            completed.len()
        )),
        None => {}
    }

    contents
}

/// 计划执行结果流式输出的最终文本。
pub(crate) fn plan_outcome_text(
    completed: &[CompletedStep],
    failure_reason: Option<&str>,
) -> String {
    let combined = completed
        .iter()
        .filter_map(completed_step_text)
        .collect::<Vec<_>>()
        .join("\n\n");

    match failure_reason {
        Some(reason) if combined.is_empty() => reason.to_string(),
        Some(reason) => format!("{combined}\n\n> {reason}"),
        None if combined.is_empty() => {
            format!(
                "计划已执行完成（{} 步），但没有产生文本结果。",
                completed.len()
            )
        }
        None => combined,
    }
}

/// 单个步骤结果的文本形态；与 [`PlanOutcome::combined_result`] 的口径一致。
fn completed_step_text(step: &CompletedStep) -> Option<String> {
    match &step.result {
        serde_json::Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
        serde_json::Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// 让 planner 生成一个深度执行计划。
///
/// 失败时按 [`deep_failure_action`] 判定：规划阶段还没执行任何步骤，因此
/// 一律允许调用方降级到 fast 路径。
async fn plan_deep_turn(
    state: &AppState,
    turn: &PreparedTurn,
) -> std::result::Result<agent_engine::orchestrator::plan_types::ExecutionPlan, String> {
    let planner = LlmPlanner::new(state.providers.clone(), state.tools.clone())
        .with_prompts(state.prompts.clone());
    let context = turn.deep_context();
    // 规划调用的原文留痕：与回合共用出口，stage=plan。
    let trace = TraceCtx {
        sink: state.llm_traces.clone(),
        turn_id: turn.turn_id.clone(),
        session_id: turn.session.id.clone(),
        stage: "plan".to_string(),
    };

    // FR-3.4：本轮意图共同指向一个可加载的计划模板时，优先用模板编译，
    // 不消耗规划模型调用；模板不可用则回落 LLM 生成。
    if let Some(name) = shared_plan_template(turn) {
        let vars = HashMap::from([("goal".to_string(), turn.user_content.clone())]);
        match LlmPlanner::plan_from_template(&name, &turn.session.id, &vars) {
            Ok(plan) => {
                let mut plan = plan;
                // FR-5.2：模板计划同样补验证步骤（受节点预算约束）。
                append_verify_step(&mut plan, PlanBudget::default().max_nodes);
                if let Err(reason) = PlanBudget::default().check(&plan) {
                    log::warn!("template plan exceeds budget, degrading: {}", reason);
                    return Err(reason);
                }
                if let Some(rationale) = plan.rationale.as_deref() {
                    trace.record_meta(
                        None,
                        Utc::now(),
                        Some(0),
                        &turn.user_content,
                        Some(serde_json::json!({ "rationale": rationale }).to_string()),
                        false,
                        None,
                    );
                }
                log::info!("plan compiled from template '{}'", name);
                return Ok(plan);
            }
            Err(error) => log::warn!(
                "plan template '{}' is not usable, falling back to LLM: {}",
                name,
                error
            ),
        }
    }

    match planner
        .generate_plan_with_policy_traced(
            &turn.user_content,
            &turn.session.id,
            Some(&turn.model_id),
            turn.allowed_tools.as_deref(),
            turn.tools_enabled,
            Some(&context),
            Some(&trace),
        )
        .await
    {
        Ok(plan) => {
            let mut plan = plan;
            // FR-5.2：末尾补验证步骤，失败会走既有的一次重规划。
            append_verify_step(&mut plan, PlanBudget::default().max_nodes);
            match PlanBudget::default().check(&plan) {
                Ok(()) => Ok(plan),
                Err(reason) => {
                    log::warn!("generated plan exceeds budget, degrading: {}", reason);
                    Err(reason)
                }
            }
        }
        Err(error) => match deep_failure_action(false) {
            DeepFailureAction::FallbackToFast => Err(error.to_string()),
            DeepFailureAction::ReturnPartial => unreachable!(),
        },
    }
}

/// 本轮意图共同指向的计划模板名。
///
/// 只有所有非空 `workflow` 都指向同一个名字时才返回它：多模板合并成一张
/// DAG 不在本期范围内，混合时交给 LLM 生成。
fn shared_plan_template(turn: &PreparedTurn) -> Option<String> {
    let mut names = turn
        .policy
        .intents
        .iter()
        .filter_map(|policy| policy.intent.config.workflow.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let first = names.next()?;
    if names.all(|name| name == first) {
        Some(first.to_string())
    } else {
        None
    }
}

/// 把执行进度事件转发给前端；非流式模式下直接丢弃接收端。
///
/// 返回转发任务的句柄，调用方必须 await 它，否则最后的进度事件可能在
/// 回合结束前丢掉。
fn spawn_progress_forwarder(
    app_handle: &Ui,
    event_rx: tokio::sync::mpsc::Receiver<PlanProgressEvent>,
    forward_progress: bool,
) -> Option<tokio::task::JoinHandle<()>> {
    if !forward_progress {
        drop(event_rx);
        return None;
    }

    let handle = app_handle.clone();
    let mut rx = event_rx;
    Some(tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            handle.emit("plan_progress", event);
        }
    }))
}

/// 为已完成的计划挑选要展示给用户的助手文本。
///
/// 优先取最后一个产出了文本的步骤（最终答案通常在那里）；都没有时退化为
/// 紧凑的步骤摘要。
fn deep_success_text(completed: &[CompletedStep], total_steps: usize) -> String {
    if let Some(text) = completed.iter().rev().find_map(|step| match &step.result {
        serde_json::Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
        _ => None,
    }) {
        return text;
    }

    if completed.is_empty() {
        return format!("计划已执行完成（{} 步），但没有产生文本结果。", total_steps);
    }

    completed
        .iter()
        .map(|step| format!("- {}：{}", step.label, step_summary(&step.result)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 汇报已完成步骤，并附上失败步骤与原因。
fn deep_partial_text(failure: &PlanFailure) -> String {
    let reason = format!(
        "执行在第「{}」步失败：{}",
        failure.failed_step, failure.message
    );
    match failure.combined_result() {
        Some(text) => format!("{}\n\n> {}", text, reason),
        None => reason,
    }
}

/// 把单步结果压成一行摘要，最多 200 字符。
fn step_summary(result: &serde_json::Value) -> String {
    match result {
        serde_json::Value::String(text) => text.chars().take(200).collect(),
        other => other.to_string().chars().take(200).collect(),
    }
}

// ── 零散共享辅助 ──────────────────────────────────────────────────────────

/// 从人设解析结果中取出人设本体；未命中时返回 `None`。
fn persona_info(resolution: &PersonaResolution) -> Option<&PersonaInfo> {
    match resolution {
        PersonaResolution::Manual(persona)
        | PersonaResolution::Auto(persona)
        | PersonaResolution::Default(persona) => Some(persona),
        PersonaResolution::None => None,
    }
}

/// 人设提示词块：`你的当前角色：<emoji> <title>` 加人设正文。
fn persona_block(resolution: &PersonaResolution) -> Option<String> {
    persona_info(resolution).map(|persona| {
        format!(
            "你的当前角色：{} {}\n{}",
            persona.emoji, persona.title, persona.system_prompt
        )
    })
}

/// 人设自带的模型名；空串视为未指定。
fn persona_model_name(resolution: &PersonaResolution) -> Option<String> {
    persona_info(resolution)
        .map(|persona| persona.model_name.trim().to_string())
        .filter(|model| !model.is_empty())
}

/// 通过 `execution_log` 事件把一条执行日志推给前端。
fn emit_execution_log(app_handle: &Ui, level: &str, step: &str, message: String) {
    let entry = ExecutionLogEntry::new(level, step, message);
    app_handle.emit("execution_log", entry);
}

#[derive(Serialize, Clone)]
struct IntentResolvedItem {
    intent_id: String,
    intent_name: String,
    instruction: String,
    confidence: f32,
    uncertain: bool,
}

#[derive(Serialize, Clone)]
struct IntentResolvedEvent {
    session_id: String,
    domain_id: String,
    domain_name: String,
    /// 本次拆解得到的意图列表；空 = 零意图。
    intents: Vec<IntentResolvedItem>,
    confidence: f32,
    uncertain: bool,
    source: DecisionSource,
    candidates: Vec<IntentCandidate>,
    elapsed_ms: u64,
    llm_calls: usize,
    probe_used: bool,
}

/// 把本回合的拆解结果 emit 给前端（用于意图徽标）。
pub(crate) fn emit_intent_resolved(
    state: &AppState,
    session_id: &str,
    decomposition: &Decomposition,
) {
    let event = build_intent_resolved_event(session_id, decomposition);
    Ui::from_state(state).emit("intent_resolved", event);
}

/// 构造 `intent_resolved` 的事件 payload（与 emit 分离以便单测）。
fn build_intent_resolved_event(
    session_id: &str,
    decomposition: &Decomposition,
) -> IntentResolvedEvent {
    let intents: Vec<IntentResolvedItem> = decomposition
        .intents
        .iter()
        .map(|item| IntentResolvedItem {
            intent_id: item.intent.id.clone(),
            intent_name: item.intent.name.clone(),
            instruction: item.instruction.clone(),
            confidence: item.confidence,
            uncertain: item.uncertain,
        })
        .collect();
    let first = decomposition.intents.first();

    IntentResolvedEvent {
        session_id: session_id.to_string(),
        domain_id: first
            .map(|item| item.intent.domain_id.clone())
            .unwrap_or_default(),
        domain_name: first
            .map(|item| item.intent.domain_name.clone())
            .unwrap_or_default(),
        intents,
        confidence: decomposition.confidence,
        uncertain: decomposition.uncertain,
        source: decomposition.source,
        candidates: decomposition.candidates.clone(),
        elapsed_ms: decomposition.evidence.elapsed_ms,
        llm_calls: decomposition.evidence.llm_calls,
        probe_used: decomposition.evidence.probe_used,
    }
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

    #[tokio::test]
    async fn routing_timeout_degrades_to_unavailable() {
        // 超时一律降级为不可用：不落计划，也不让慢模型卡住发送路径。
        let slow = within_budget(10, async {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            zero_decomposition()
        })
        .await;

        let decomposition = slow.unwrap_or_else(unavailable_decomposition);

        assert!(decomposition.intents.is_empty());
        assert!(matches!(decomposition.source, DecisionSource::Unavailable));
    }

    #[tokio::test]
    async fn routing_within_budget_keeps_result() {
        let fast = within_budget(1000, async { zero_decomposition() }).await;

        assert!(fast.is_some(), "预算内完成的路由结果不能被丢弃");
    }

    #[test]
    fn resolution_priority_then_default_then_none() {
        let intent = model_ref("a", "1");
        let persona = model_ref("b", "2");
        let session = model_ref("c", "3");
        let default = model_ref("d", "4");

        assert_eq!(
            resolve_model_ref(Some(&intent), Some(&persona), Some(&session), Some(&default)),
            Some(intent)
        );
        assert_eq!(
            resolve_model_ref(None, None, None, Some(&default)),
            Some(default)
        );
        assert_eq!(resolve_model_ref(None, None, None, None), None);
    }

    #[test]
    fn initial_binding_does_not_pin_the_active_domain() {
        let db = Database::new_test().expect("in-memory db");
        agent_features::intent_management::seeds::seed_builtin_intents(&db)
            .expect("seed builtin domain");

        // 新会话不再自动绑定全局 active 领域：领域必须在首条消息前由用户选定。
        let (domain_id, mode) = initial_intent_binding();

        assert!(domain_id.is_none());
        assert_eq!(mode, MODE_NONE);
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
    fn deep_context_keeps_only_the_last_six_messages() {
        let messages: Vec<DbMessage> = (1..=8)
            .map(|index| db_message("user", &format!("MESSAGE_{}", index)))
            .collect();

        let context = build_deep_context(None, None, &messages, DEEP_CONTEXT_CHAR_LIMIT);

        assert!(!context.contains("MESSAGE_1"));
        assert!(!context.contains("MESSAGE_2"));
        assert!(context.contains("MESSAGE_3"));
        assert!(context.contains("MESSAGE_8"));
    }

    #[test]
    fn deep_context_truncates_the_whole_block_and_keeps_configuration() {
        let messages: Vec<DbMessage> = (0..6)
            .map(|index| db_message("assistant", &format!("{}{}", "x".repeat(1500), index)))
            .collect();

        let context = build_deep_context(
            Some("SYSTEM_BLOCK"),
            Some("MEMORY_BLOCK"),
            &messages,
            DEEP_CONTEXT_CHAR_LIMIT,
        );

        assert!(context.chars().count() <= DEEP_CONTEXT_CHAR_LIMIT);
        assert!(context.contains("SYSTEM_BLOCK"));
        assert!(context.contains("MEMORY_BLOCK"));
    }

    #[test]
    fn deep_failure_before_execution_falls_back_to_fast() {
        assert_eq!(
            deep_failure_action(false),
            DeepFailureAction::FallbackToFast
        );
    }

    #[test]
    fn deep_failure_after_execution_started_returns_partial() {
        assert_eq!(deep_failure_action(true), DeepFailureAction::ReturnPartial);
    }

    fn intent_result(id: &str, path: PathSelection) -> IntentResult {
        IntentResult {
            id: id.to_string(),
            name: "实现功能".to_string(),
            description: "实现一个功能并补齐验证".to_string(),
            domain_id: "test.domain".to_string(),
            domain_name: "程序开发".to_string(),
            config: agent_llm::intent::IntentConfig {
                system_prompt_appendix: Some("be strict".to_string()),
                enabled_tools: Some(vec!["file_system".to_string()]),
                model_id: Some("model-a".to_string()),
                max_iterations: Some(7),
                auto_escalate: false,
                workflow: None,
                preferred_roles: Vec::new(),
                allowed_subagents: Vec::new(),
                budget_cap: None,
            },
            path,
            confidence: 0.4,
        }
    }

    fn policy_with(budget: Option<usize>, roles: &[&str]) -> ExecutionPolicy {
        let mut intent = intent_result("a", PathSelection::Fast);
        intent.config.budget_cap = budget;
        intent.config.preferred_roles = roles.iter().map(|role| (*role).to_string()).collect();
        ExecutionPolicy {
            intents: vec![IntentPolicy {
                intent,
                instruction: "do it".to_string(),
                confidence: 0.9,
                uncertain: false,
            }],
            path: PathSelection::Fast,
        }
    }

    #[test]
    fn max_iterations_takes_min_of_budget_and_role_rounds() {
        // editor.max_rounds = 2，预算更大时按角色收窄。
        assert_eq!(resolve_max_iterations(&policy_with(Some(8), &["editor"]), None), Some(2));
        // 预算更小时按预算收窄。
        assert_eq!(resolve_max_iterations(&policy_with(Some(1), &["editor"]), None), Some(1));
        // 没有偏好角色时只受预算约束。
        assert_eq!(resolve_max_iterations(&policy_with(Some(5), &[]), None), Some(5));
        // 没有预算时按角色轮数上限。
        assert_eq!(resolve_max_iterations(&policy_with(None, &["planner"]), None), Some(2));
        // 两者都没有则沿用全局默认。
        assert_eq!(resolve_max_iterations(&policy_with(None, &[]), None), None);
        // 歧义或未知角色不参与收窄，预算仍然生效。
        assert_eq!(resolve_max_iterations(&policy_with(Some(5), &["thinker"]), None), Some(5));
        assert_eq!(resolve_max_iterations(&policy_with(Some(5), &["nope"]), None), Some(5));
    }

    #[test]
    fn role_limits_come_from_the_agent_catalog_first() {
        use agent_engine::workers::agent_def::{AgentDef, AgentMode, AgentSource};
        // 目录里的同 id 定义覆盖内置 profile 的轮数（editor 静态为 2）。
        let catalog = AgentCatalog::from_defs(vec![AgentDef {
            id: "editor".to_string(),
            description: "自定义编辑角色".to_string(),
            mode: AgentMode::All,
            model: None,
            system: String::new(),
            tools: Some(vec!["read".to_string(), "write".to_string()]),
            permissions: Vec::new(),
            steps: Some(7),
            hidden: false,
            color: None,
            source: AgentSource::Project(std::path::PathBuf::from("agents/editor.md")),
            disabled: false,
        }]);

        let policy = policy_with(None, &["editor"]);
        assert_eq!(resolve_max_iterations(&policy, Some(&catalog)), Some(7));
        // 目录未命中时回退内置 profile。
        let empty = AgentCatalog::default();
        assert_eq!(resolve_max_iterations(&policy, Some(&empty)), Some(2));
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

    #[tokio::test]
    async fn subagent_session_tools_narrow_to_its_agent_definition() {
        use agent_engine::workers::agent_def::{AgentDef, AgentMode, AgentSource};

        let dir = tempfile::tempdir().expect("tempdir");
        let state = crate::state::AppState::new_shared(
            std::sync::Arc::new(agent_core::events::RecordingSink::default()),
            crate::state::Paths {
                data_dir: dir.path().join("data"),
                config_dir: dir.path().join("config"),
                resource_dir: dir.path().join("resource"),
            },
        )
        .expect("AppState");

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
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Project(std::path::PathBuf::from("agents/reviewer.md")),
            disabled: false,
        }]);

        let policy = policy_with(None, &[]);
        assert_eq!(
            resolve_allowed_tools(&state, &session, &policy, Some(&catalog)),
            Some(vec!["read".to_string()]),
            "子会话只能使用 agent 定义里声明的工具"
        );
    }

    fn decomposition_of(intents: Vec<DecomposedIntent>) -> Decomposition {
        Decomposition::from_intents(
            intents,
            DecisionSource::Llm,
            vec![IntentCandidate {
                intent_id: "test.intent".to_string(),
                name: "实现功能".to_string(),
                domain_id: "test.domain".to_string(),
                score: 0.4,
                signal: DecisionSource::Llm,
            }],
            DecisionEvidence {
                llm_calls: 1,
                elapsed_ms: 12,
                ..Default::default()
            },
        )
    }

    #[test]
    fn execution_policy_carries_every_intent_and_its_recipe() {
        let decomposition = decomposition_of(vec![
            DecomposedIntent::new(
                intent_result("test.intent", PathSelection::Deep),
                "do it",
                0.4,
                false,
            ),
            DecomposedIntent::new(
                intent_result("test.other", PathSelection::Fast),
                "do more",
                0.9,
                false,
            ),
        ]);

        let policy = ExecutionPolicy::from_decomposition(&decomposition);

        assert_eq!(policy.intents.len(), 2);
        assert_eq!(policy.path, PathSelection::Deep);
        assert_eq!(policy.intents[0].instruction, "do it");
        assert_eq!(
            policy.intents[0].intent.config.model_id.as_deref(),
            Some("model-a")
        );
        assert_eq!(policy.intents[0].intent.config.max_iterations, Some(7));
        assert_eq!(
            policy.intents[0]
                .intent
                .config
                .system_prompt_appendix
                .as_deref(),
            Some("be strict")
        );
    }

    #[test]
    fn uncertainty_does_not_change_the_intent_recipe() {
        let certain =
            ExecutionPolicy::from_decomposition(&decomposition_of(vec![DecomposedIntent::new(
                intent_result("test.intent", PathSelection::Fast),
                "do it",
                0.9,
                false,
            )]));
        let uncertain =
            ExecutionPolicy::from_decomposition(&decomposition_of(vec![DecomposedIntent::new(
                intent_result("test.intent", PathSelection::Fast),
                "do it",
                0.1,
                true,
            )]));

        assert_eq!(
            certain.intents[0].intent.config.enabled_tools,
            uncertain.intents[0].intent.config.enabled_tools
        );
        assert_eq!(
            certain.intents[0].intent.config.model_id,
            uncertain.intents[0].intent.config.model_id
        );
    }

    #[test]
    fn intent_resolved_event_exposes_the_intent_list_and_drops_widened() {
        let decomposition = decomposition_of(vec![
            DecomposedIntent::new(
                intent_result("test.intent", PathSelection::Fast),
                "do it",
                0.4,
                true,
            ),
            DecomposedIntent::new(
                intent_result("test.other", PathSelection::Fast),
                "do more",
                0.9,
                false,
            ),
        ]);

        let value = serde_json::to_value(build_intent_resolved_event("session", &decomposition))
            .expect("event serializes");

        assert_eq!(value["intents"].as_array().map(Vec::len), Some(2));
        assert_eq!(value["intents"][0]["intent_id"], "test.intent");
        assert_eq!(value["intents"][0]["instruction"], "do it");
        assert_eq!(value["intents"][0]["uncertain"], true);
        let confidence = value["intents"][1]["confidence"]
            .as_f64()
            .expect("confidence");
        assert!((confidence as f32 - 0.9).abs() < 1e-6);
        assert_eq!(value["uncertain"], true);
        assert!(value.get("widened").is_none());
    }

    #[test]
    fn intent_context_block_injects_names_descriptions_and_appendices() {
        let mut first = intent_result("test.intent", PathSelection::Fast);
        first.description = "实现一个功能".to_string();
        let mut second = intent_result("test.other", PathSelection::Fast);
        second.description = String::new();
        second.config.system_prompt_appendix = None;

        let policy = ExecutionPolicy::from_decomposition(&decomposition_of(vec![
            DecomposedIntent::new(first, "do it", 0.9, false),
            DecomposedIntent::new(second, "do more", 0.9, false),
        ]));

        let block = intent_context_block(&policy).expect("non-empty policy has a context block");

        assert!(block.contains("实现一个功能"));
        assert!(block.contains("test.intent"));
        assert!(block.contains("be strict"));
        assert!(block.contains("test.other"));
    }

    #[test]
    fn zero_intent_policy_has_no_context_block() {
        let policy = ExecutionPolicy::from_decomposition(&zero_decomposition());
        assert!(intent_context_block(&policy).is_none());
        assert!(policy.is_empty());
        assert_eq!(policy.path, PathSelection::Fast);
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

    // ── 拆解缓存与计划执行结果 ────────────────────────────────────────────

    use agent_core::db::models::{IntentDomainRecord, IntentRecord};
    use agent_llm::intent::classifier::{DecomposeOutcome, IntentDecomposer};
    use agent_llm::intent::router::IntentRouter;
    use agent_llm::intent::{DecomposedIntent, IntentPolicy, IntentResult, RouterConfig};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingDecomposer {
        calls: AtomicUsize,
    }

    impl CountingDecomposer {
        fn new() -> Self {
            Self {
                calls: AtomicUsize::new(0),
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait::async_trait]
    impl IntentDecomposer for CountingDecomposer {
        async fn decompose(
            &self,
            _message: &str,
            _recent_messages: &[agent_core::db::models::Message],
            _candidates: &[IntentRecord],
        ) -> DecomposeOutcome {
            self.calls.fetch_add(1, Ordering::SeqCst);
            DecomposeOutcome::Unavailable
        }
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
            execution_status: String::new(),
            active_plan_id: None,
            project_id: None,
            intent_domain_id: Some("test.domain".to_string()),
            intent_domain_mode: MODE_PINNED.to_string(),
            parent_session_id: None,
            agent_id: None,
            kind: "primary".to_string(),
            task_mode: "auto".to_string(),
        }
    }

    fn seed_domain(db: &Database) {
        db.insert_intent_domain(&IntentDomainRecord {
            id: "test.domain".to_string(),
            name: "test.domain".to_string(),
            description: String::new(),
            is_active: false,
            source: "user".to_string(),
            version: 1,
            created_at: "2026-11-09T00:00:00Z".to_string(),
            updated_at: "2026-11-09T00:00:00Z".to_string(),
        })
        .expect("insert domain");
        db.insert_intent(&IntentRecord {
            id: "test.intent".to_string(),
            domain_id: "test.domain".to_string(),
            name: "实现功能".to_string(),
            description: "实现一个功能".to_string(),
            examples: vec!["实现".to_string()],
            workflow: String::new(),
            allowed_tools: vec!["read".to_string()],
            default_agent: String::new(),
            scope: "global".to_string(),
            enabled: true,
            version: 1,
            confidence_threshold: 0.5,
            fallback_intent: String::new(),
            path: "fast".to_string(),
            auto_escalate: false,
            system_prompt_appendix: String::new(),
            model_id: String::new(),
            max_iterations: None,
            role_config: Default::default(),
            sort_order: 0,
            created_at: "2026-11-09T00:00:00Z".to_string(),
            updated_at: "2026-11-09T00:00:00Z".to_string(),
        })
        .expect("insert intent");
    }

    fn plan_with_intent(
        session_id: &str,
        intent_id: &str,
    ) -> agent_engine::orchestrator::plan_types::ExecutionPlan {
        use agent_engine::orchestrator::plan_types::{
            ExecStep, ExecutionPlan, PlanSource, PlanStatus, PlanStep, StepStatus,
        };

        ExecutionPlan {
            id: "plan-1".to_string(),
            session_id: session_id.to_string(),
            source: PlanSource::Dynamic {
                goal: "继续任务".to_string(),
                generated_by: "test".to_string(),
            },
            steps: vec![PlanStep {
                id: "step-1".to_string(),
                label: "实现功能".to_string(),
                execution: ExecStep::AgentTask {
                    instruction: "继续实现".to_string(),
                    model_id: Some("model-a".to_string()),
                    max_iterations: Some(5),
                    allowed_tools: Some(vec!["read".to_string()]),
                    temperature: None,
                    task_appendix: Some("be strict".to_string()),
                    role: None,
                },
                status: StepStatus::Pending,
                result: None,
                error: None,
                started_at: None,
                duration_ms: None,
                intent_id: Some(intent_id.to_string()),
                confidence: Some(0.9),
                uncertain: false,
                scope: None,
                prompt_appendix: None,
                workflow: None,
            }],
            status: PlanStatus::Pending,
            created_at: "2026-11-09T00:00:00Z".to_string(),
            finished_at: None,
            rationale: None,
            edges: Vec::new(),
        }
    }

    #[tokio::test]
    async fn every_turn_reroutes_even_when_active_plan_exists() {
        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        let decomposer = Arc::new(CountingDecomposer::new());
        let router = IntentRouter::new(
            db.clone(),
            None,
            decomposer.clone(),
            RouterConfig::default(),
        );

        let mut session = test_session();
        let plan = plan_with_intent("session-1", "test.intent");
        {
            let guard = db.lock().await;
            seed_domain(&guard);
            crate::intent_plan::persist_pending_plan(&guard, &plan).expect("persist plan");
            guard
                .set_session_active_plan("session-1", Some(&plan.id))
                .expect("mount plan");
        }
        session.active_plan_id = Some(plan.id.clone());

        let resolved =
            resolve_decomposition(&router, &db, "session-1", &session, &[], None, "继续", None)
                .await
                .expect("resolve fresh decomposition");

        assert_eq!(
            resolved.origin,
            IntentOrigin::Fresh,
            "挂载中的旧计划不再充当意图缓存"
        );
        assert_eq!(decomposer.calls(), 1, "每条新消息都必须重新路由");
    }

    #[tokio::test]
    async fn without_a_cache_the_first_message_decomposes_once() {
        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        let decomposer = Arc::new(CountingDecomposer::new());
        let router = IntentRouter::new(
            db.clone(),
            None,
            decomposer.clone(),
            RouterConfig::default(),
        );
        {
            let guard = db.lock().await;
            seed_domain(&guard);
        }

        let session = test_session();
        let resolved =
            resolve_decomposition(&router, &db, "session-1", &session, &[], None, "你好", None)
                .await
                .expect("resolve fresh decomposition");

        assert_eq!(resolved.origin, IntentOrigin::Fresh);
        assert!(resolved.decomposition.is_empty());
        assert_eq!(decomposer.calls(), 1);
    }

    /// 零意图不是会话级状态：后续每条消息仍然各自路由一次。
    #[tokio::test]
    async fn zero_intent_turns_reroute_each_message() {
        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        let decomposer = Arc::new(CountingDecomposer::new());
        let router = IntentRouter::new(
            db.clone(),
            None,
            decomposer.clone(),
            RouterConfig::default(),
        );
        {
            let guard = db.lock().await;
            seed_domain(&guard);
        }

        let session = test_session();
        for round in 1..=2 {
            let resolved =
                resolve_decomposition(&router, &db, "session-1", &session, &[], None, "继续", None)
                    .await
                    .expect("resolve per-turn decomposition");
            assert_eq!(resolved.origin, IntentOrigin::Fresh, "第 {round} 条消息");
            assert!(resolved.decomposition.is_empty());
        }

        assert_eq!(decomposer.calls(), 2, "每条消息都必须重新路由");
    }

    #[tokio::test]
    async fn missing_cached_plan_falls_back_to_a_fresh_decomposition() {
        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        let decomposer = Arc::new(CountingDecomposer::new());
        let router = IntentRouter::new(
            db.clone(),
            None,
            decomposer.clone(),
            RouterConfig::default(),
        );
        {
            let guard = db.lock().await;
            seed_domain(&guard);
        }

        let mut session = test_session();
        // 指向一个不存在的计划：必须视为缓存不可用，而不是零意图。
        session.active_plan_id = Some("missing-plan".to_string());

        let resolved =
            resolve_decomposition(&router, &db, "session-1", &session, &[], None, "继续", None)
                .await
                .expect("resolve with missing cache");

        assert_eq!(resolved.origin, IntentOrigin::Fresh);
        assert_eq!(decomposer.calls(), 1, "计划不可用时必须重新拆解");
    }

    #[tokio::test]
    async fn unparseable_cached_plan_falls_back_to_a_fresh_decomposition() {
        use agent_core::db::models::ExecutionPlanRecord;

        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        let decomposer = Arc::new(CountingDecomposer::new());
        let router = IntentRouter::new(
            db.clone(),
            None,
            decomposer.clone(),
            RouterConfig::default(),
        );
        {
            let guard = db.lock().await;
            seed_domain(&guard);
            guard
                .insert_execution_plan(&ExecutionPlanRecord {
                    id: "plan-broken".to_string(),
                    session_id: "session-1".to_string(),
                    source: "dynamic".to_string(),
                    goal: Some("损坏的计划".to_string()),
                    plan_json: "{not json".to_string(),
                    status: "pending".to_string(),
                    created_at: "2026-11-09T00:00:00Z".to_string(),
                    finished_at: None,
                })
                .expect("insert broken plan");
        }

        let mut session = test_session();
        session.active_plan_id = Some("plan-broken".to_string());

        let resolved =
            resolve_decomposition(&router, &db, "session-1", &session, &[], None, "继续", None)
                .await
                .expect("resolve with broken cache");

        assert_eq!(resolved.origin, IntentOrigin::Fresh);
        assert_eq!(decomposer.calls(), 1, "计划不可解析时也必须重新拆解");
    }

    #[tokio::test]
    async fn a_confirmed_plan_replaces_routing_without_decomposing() {
        let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
        let decomposer = Arc::new(CountingDecomposer::new());
        let router = IntentRouter::new(
            db.clone(),
            None,
            decomposer.clone(),
            RouterConfig::default(),
        );

        let session = test_session();
        let plan = plan_with_intent("session-1", "test.intent");
        {
            let guard = db.lock().await;
            seed_domain(&guard);
            crate::intent_plan::persist_pending_plan(&guard, &plan).expect("persist plan");
        }

        let resolved = resolve_decomposition(
            &router,
            &db,
            "session-1",
            &session,
            &[],
            None,
            "执行计划",
            Some(&plan.id),
        )
        .await
        .expect("resolve confirmed plan");

        assert_eq!(resolved.origin, IntentOrigin::Plan);
        assert_eq!(resolved.decomposition.intents.len(), 1);
        assert_eq!(decomposer.calls(), 0);
    }

    fn completed_step(index: usize, text: &str) -> CompletedStep {
        CompletedStep {
            index,
            id: format!("step-{}", index + 1),
            label: format!("Step {}", index + 1),
            result: serde_json::Value::String(text.to_string()),
        }
    }

    #[test]
    fn plan_results_become_one_assistant_message_per_step() {
        let completed = vec![completed_step(0, "第一步"), completed_step(1, "第二步")];

        let contents = plan_result_contents(&completed, None);

        assert_eq!(contents, vec!["第一步".to_string(), "第二步".to_string()]);
        assert_eq!(plan_outcome_text(&completed, None), "第一步\n\n第二步");
    }

    #[test]
    fn a_failed_plan_reports_the_completed_steps_and_the_reason() {
        let completed = vec![completed_step(0, "第一步")];

        let contents = plan_result_contents(&completed, Some("执行在第「Step 2」步失败：boom"));
        assert_eq!(contents.len(), 2);
        assert_eq!(contents[0], "第一步");
        assert!(contents[1].contains("boom"));
        assert_eq!(
            plan_outcome_text(&completed, Some("执行在第「Step 2」步失败：boom")),
            "第一步\n\n> 执行在第「Step 2」步失败：boom"
        );
    }

    #[test]
    fn a_plan_without_textual_output_still_persists_a_summary() {
        let contents = plan_result_contents(&[], None);
        assert_eq!(contents.len(), 1);
        assert!(contents[0].contains("没有产生文本结果"));

        let contents = plan_result_contents(&[], Some("执行失败"));
        assert_eq!(contents, vec!["执行失败".to_string()]);
    }

    #[test]
    fn fast_scaffold_injected_for_low_confidence_or_long_message() {
        let low = ExecutionPolicy {
            intents: vec![agent_llm::intent::IntentPolicy {
                intent: intent_result("test.low", PathSelection::Fast),
                instruction: "do it".to_string(),
                confidence: 0.3,
                uncertain: true,
            }],
            path: PathSelection::Fast,
        };
        let catalog = agent_core::prompts::builtin_catalog();
        assert!(fast_reasoning_scaffold(&catalog, &low, "短消息").is_some());

        let high = ExecutionPolicy {
            intents: vec![agent_llm::intent::IntentPolicy {
                intent: intent_result("test.high", PathSelection::Fast),
                instruction: "do it".to_string(),
                confidence: 0.95,
                uncertain: false,
            }],
            path: PathSelection::Fast,
        };
        assert!(fast_reasoning_scaffold(&catalog, &high, "短消息").is_none());
        assert!(
            fast_reasoning_scaffold(&catalog, &high, &"a".repeat(FAST_SCAFFOLD_MIN_CHARS))
                .is_some()
        );

        // 零意图普通聊天即使很长也不注入。
        let empty = ExecutionPolicy {
            intents: Vec::new(),
            path: PathSelection::Fast,
        };
        assert!(fast_reasoning_scaffold(&catalog, &empty, "短消息").is_none());
    }

    #[test]
    fn turn_path_follows_the_current_turn_intents_unless_a_plan_is_confirmed() {
        let mut deep = intent_result("test.deep", PathSelection::Deep);
        deep.path = PathSelection::Deep;
        let policy =
            ExecutionPolicy::from_decomposition(&decomposition_of(vec![DecomposedIntent::new(
                deep, "do it", 0.9, false,
            )]));
        let shape = TaskShape {
            subgoals: 1,
            files: 0,
            roles: 0,
        };

        assert_eq!(
            turn_path(&policy, IntentOrigin::Fresh, false, shape, false),
            PathSelection::Deep
        );
        assert_eq!(
            turn_path(&policy, IntentOrigin::Plan, true, shape, false),
            PathSelection::Fast
        );
        // 开关开启且任务形状达标时升级为编排。
        let big = TaskShape {
            subgoals: 2,
            files: 0,
            roles: 0,
        };
        assert_eq!(
            turn_path(&policy, IntentOrigin::Fresh, false, big, true),
            PathSelection::Orchestrate
        );
    }

    /// 确认计划不是一次新的用户输入：准备这一回合不得再落一条用户消息。
    ///
    /// 只断言准备阶段（不跑 `runtime.run`），因此不触发任何模型调用。
    #[tokio::test]
    async fn planned_turn_preparation_does_not_insert_a_user_message() {
        use crate::state::{AppState, Paths};
        use agent_engine::orchestrator::plan_types::{
            ExecStep, ExecutionPlan, PlanSource, PlanStatus, PlanStep, StepStatus,
        };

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
        let session = create_session(
            &state,
            "t".into(),
            "test-model".into(),
            String::new(),
            None,
            None,
            None,
        )
        .await
        .expect("session");
        let plan = ExecutionPlan {
            id: "plan-planned-turn".to_string(),
            session_id: session.id.clone(),
            source: PlanSource::Dynamic {
                goal: "验证确认不重复落消息".to_string(),
                generated_by: "test".to_string(),
            },
            steps: vec![PlanStep {
                id: "step-1".to_string(),
                label: "实现功能".to_string(),
                execution: ExecStep::AgentTask {
                    instruction: "确认计划不重复落用户消息".to_string(),
                    model_id: None,
                    max_iterations: Some(1),
                    allowed_tools: Some(Vec::new()),
                    temperature: None,
                    task_appendix: None,
                    role: None,
                },
                status: StepStatus::Pending,
                result: None,
                error: None,
                started_at: None,
                duration_ms: None,
                intent_id: Some("intent.test".to_string()),
                confidence: Some(0.9),
                uncertain: false,
                scope: None,
                prompt_appendix: None,
                workflow: None,
            }],
            status: PlanStatus::Pending,
            created_at: "2026-12-04T00:00:00Z".to_string(),
            finished_at: None,
            rationale: None,
            edges: Vec::new(),
        };
        {
            let db = state.db.lock().await;
            crate::intent_plan::persist_pending_plan(&db, &plan).expect("persist");
        }

        let turn = prepare_planned_turn(&state, &session.id, &plan.id, None)
            .await
            .expect("prepare planned turn");

        assert_eq!(turn.session.id, session.id);
        let db = state.db.lock().await;
        let messages = db.get_messages(&session.id).expect("messages");
        assert!(
            messages.iter().all(|message| message.role != "user"),
            "确认计划不得追加用户消息"
        );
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
        let session = create_session(
            &state,
            "t".into(),
            "test-model".into(),
            String::new(),
            None,
            None,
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
}
