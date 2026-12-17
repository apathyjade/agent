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
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use uuid::Uuid;

use agent_engine::fast_loop::{SegmentEnd, StreamEvent, ToolLoop};
use agent_engine::agents_catalog::agent_def::{AgentCatalog, AgentDef, AgentExecutionSpec};
use agent_engine::tools::subagent::SubagentBrief;
use agent_engine::agents_catalog::profile::{effective_tools_for_role, AgentProfile};
use agent_engine::orchestrator::plan_types::{ExecStep, ExecutionLogEntry, ExecutionPlan, StepStatus};
use agent_engine::orchestrator::planner::LlmPlanner;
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
use agent_features::workspace::git::{GitIntegration, MergeOutcome};
use agent_llm::prompt::Fragment;
use agent_llm::intent::{
    count_file_like_tokens, select_path, DecisionEvidence, DecisionSource, DecomposedIntent,
    Decomposition, ExecutionPolicy, IntentCandidate, IntentConfig, IntentResult, PathSelection,
    RouteContext, ScopeStatus, TaskShape,
};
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
/// 路由只看最近 6 条历史，更早的对话不参与分类。
const ROUTE_HISTORY_LIMIT: usize = 6;

/// 意图上下文片段的裁剪优先级。
const PRIORITY_INTENT: i32 = 30;

/// 新建会话。
///
/// 会话必须绑定项目，并从项目当前分支与 HEAD 建立独立 worktree 与会话分支
/// `ai/<id>`。`persona_id` 为 `None` 时表示不绑定人设。会话创建时**不**自动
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

    let (intent_domain_id, intent_domain_mode) = initial_intent_binding();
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
        execution_status: r#"{"type":"idle"}"#.to_string(),
        active_plan_id: None,
        project_id: Some(project_id),
        intent_domain_id,
        intent_domain_mode: intent_domain_mode.to_string(),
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
    // `create_session` 在 SQL 里解析继承来的默认领域，内存里的值会是 `None`。
    // 重新读一次，让调用方（会话头部选择器）拿到真实的领域状态。
    let db = state.db.lock().await;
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

/// 归档会话的结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ArchiveOutcome {
    Merged {
        target_branch: String,
        base_commit: String,
        merge_commit: String,
        changed_paths: Vec<String>,
    },
    FastForwarded {
        target_branch: String,
        base_commit: String,
        merge_commit: String,
        changed_paths: Vec<String>,
    },
    NothingToMerge {
        target_branch: String,
    },
    Conflict {
        paths: Vec<String>,
        message: String,
    },
    Legacy {
        archived: bool,
    },
}

/// `branch_merged` 事件负载。
#[derive(Serialize)]
struct BranchMergedPayload<'a> {
    target_branch: &'a str,
    source_branch: &'a str,
    base_commit: &'a str,
    merge_commit: &'a str,
    changed_paths: &'a [String],
}

/// 归档 Git 阶段的结果（同步阶段内创建并释放 git 句柄，不跨 await 持有）。
enum ArchiveGitStep {
    Conflict { paths: Vec<String> },
    NothingToMerge,
    Merged {
        merge_commit: String,
        changed_paths: Vec<String>,
        fast_forward: bool,
    },
}

/// 同步执行归档的 Git 阶段：提交 worktree 改动、预检主工作区、合并会话分支。
///
/// `GitIntegration` 持有非 `Send` 的 `git2::Repository`，必须在本函数内创建并
/// 释放，不能跨 `.await` 持有。
#[allow(clippy::too_many_arguments)]
fn prepare_archive_git(
    project_root: &std::path::Path,
    worktree_path: &std::path::Path,
    branch: &str,
    base_branch: &str,
    base_commit: &str,
    title: &str,
    id: &str,
    commit_message: Option<String>,
) -> Result<ArchiveGitStep> {
    let main_git = GitIntegration::open(project_root)?;
    let worktree_git = GitIntegration::open(worktree_path)?;

    // 1) 自动提交 worktree 未提交改动。
    if worktree_path.is_dir() && worktree_git.is_dirty()? {
        let message = commit_message
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| format!("session: {title} ({id})"));
        worktree_git.commit_all(&message)?;
    }

    // 2) 预检主工作区：必须在基线分支且干净（不自动 switch / stash）。
    let current = main_git.current_branch()?;
    if current.as_deref() != Some(base_branch) {
        return Err(AppError::Workspace(format!(
            "main workspace is not on base branch '{base_branch}'; switch back before archiving"
        )));
    }
    if main_git.is_dirty()? {
        return Err(AppError::Workspace(
            "main workspace has uncommitted changes; commit or stash them manually before archiving"
                .to_string(),
        ));
    }

    // 3) 判断会话分支是否确有新提交。
    let worktree_head = worktree_git.head()?.unwrap_or_else(|| base_commit.to_string());
    let worktree_changes = if worktree_git.is_repo() {
        worktree_git
            .changed_paths_between(base_commit, &worktree_head)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let main_head = main_git.head()?;
    if worktree_changes.is_empty()
        && worktree_head == base_commit
        && main_head.as_deref() == Some(base_commit)
    {
        return Ok(ArchiveGitStep::NothingToMerge);
    }

    // 4) 合并会话分支回基线分支。
    match main_git.merge_branch(branch)? {
        MergeOutcome::Conflict { paths } => Ok(ArchiveGitStep::Conflict { paths }),
        MergeOutcome::UpToDate { head } => {
            let changed_paths = main_git
                .changed_paths_between(base_commit, &head)
                .unwrap_or_default();
            if changed_paths.is_empty() {
                Ok(ArchiveGitStep::NothingToMerge)
            } else {
                Ok(ArchiveGitStep::Merged {
                    merge_commit: head,
                    changed_paths,
                    fast_forward: false,
                })
            }
        }
        MergeOutcome::MergeCommit { merge_commit } => {
            let changed_paths = main_git.changed_paths_between(base_commit, &merge_commit)?;
            Ok(ArchiveGitStep::Merged {
                merge_commit,
                changed_paths,
                fast_forward: false,
            })
        }
        MergeOutcome::FastForward { merge_commit } => {
            let changed_paths = main_git.changed_paths_between(base_commit, &merge_commit)?;
            Ok(ArchiveGitStep::Merged {
                merge_commit,
                changed_paths,
                fast_forward: true,
            })
        }
    }
}

/// 归档成功后清理 worktree 与分支（同步阶段，同样不跨 await）。
fn cleanup_archive_git(
    project_root: &std::path::Path,
    worktree_path: &std::path::Path,
    branch: &str,
) -> Result<()> {
    let main_git = GitIntegration::open(project_root)?;
    if let Err(error) = main_git.remove_worktree(worktree_path) {
        log::warn!(
            "failed to remove worktree '{}': {}",
            worktree_path.display(),
            error
        );
    }
    main_git.delete_branch(branch)
}

/// 发出 `branch_merged` 事件并通知概况服务记录变更信号。
fn record_branch_merged(
    state: &AppState,
    project_root: &std::path::Path,
    target_branch: &str,
    source_branch: &str,
    base_commit: &str,
    merge_commit: &str,
    changed_paths: &[String],
) {
    let payload = BranchMergedPayload {
        target_branch,
        source_branch,
        base_commit,
        merge_commit,
        changed_paths,
    };
    agent_core::events::emit_serde(
        state.events.as_ref(),
        agent_protocol::events::BRANCH_MERGED,
        None,
        None,
        &payload,
    );
    let short_sha: String = merge_commit.chars().take(7).collect();
    let raw_signal = format!(
        "merged {} into {} ({}): {}",
        source_branch,
        target_branch,
        short_sha,
        changed_paths.join(", ")
    );
    let signal = agent_core::util::truncate_chars(&raw_signal, 500).to_string();
    if let Err(error) = state.overview.on_branch_merged(
        project_root,
        target_branch,
        source_branch,
        Some(signal),
    ) {
        log::warn!("failed to record branch merge in overview: {error}");
    }
}

/// 归档会话：把会话 worktree 的改动合并回基线分支，成功后清理并标记归档。
///
/// 主工作区不在基线分支或有未提交改动时拒绝；合并冲突时回滚主工作区并保留
/// 会话分支与 worktree，返回 [`ArchiveOutcome::Conflict`]。旧会话（无 worktree）
/// 只标记归档。
pub async fn archive_session(
    state: &AppState,
    id: String,
    commit_message: Option<String>,
) -> Result<ArchiveOutcome> {
    let session = {
        let db = state.db.lock().await;
        db.get_session(&id)?
            .ok_or_else(|| AppError::NotFound(format!("Session not found: {id}")))?
    };
    if session.archived {
        return Err(AppError::InvalidInput(
            "session already archived".to_string(),
        ));
    }

    let (Some(worktree_string), Some(branch)) =
        (session.worktree_path.clone(), session.branch.clone())
    else {
        let db = state.db.lock().await;
        db.set_session_archived(&id, true)?;
        return Ok(ArchiveOutcome::Legacy { archived: true });
    };
    let base_branch = session.base_branch.clone().ok_or_else(|| {
        AppError::Workspace("cannot resolve base branch".to_string())
    })?;
    let base_commit = session.base_commit.clone().ok_or_else(|| {
        AppError::Workspace("cannot resolve base commit".to_string())
    })?;
    let project_id = session.project_id.clone().ok_or_else(|| {
        AppError::Workspace("session has no project".to_string())
    })?;
    let project_root = {
        let db = state.db.lock().await;
        let project = db
            .get_project(&project_id)?
            .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
        std::path::PathBuf::from(&project.path)
    };

    let worktree_path = std::path::PathBuf::from(&worktree_string);

    let step = prepare_archive_git(
        &project_root,
        &worktree_path,
        &branch,
        &base_branch,
        &base_commit,
        &session.title,
        &session.id,
        commit_message,
    )?;

    match step {
        ArchiveGitStep::Conflict { paths } => Ok(ArchiveOutcome::Conflict {
            paths,
            message: "合并冲突，已回滚主工作区；会话分支与 worktree 保留，请手动解决后重试"
                .to_string(),
        }),
        ArchiveGitStep::NothingToMerge => {
            cleanup_archive_git(&project_root, &worktree_path, &branch)?;
            let db = state.db.lock().await;
            db.set_session_archived(&id, true)?;
            Ok(ArchiveOutcome::NothingToMerge {
                target_branch: base_branch,
            })
        }
        ArchiveGitStep::Merged {
            merge_commit,
            changed_paths,
            fast_forward,
        } => {
            record_branch_merged(
                state,
                &project_root,
                &base_branch,
                &branch,
                &base_commit,
                &merge_commit,
                &changed_paths,
            );
            cleanup_archive_git(&project_root, &worktree_path, &branch)?;
            let db = state.db.lock().await;
            db.set_session_archived(&id, true)?;
            if fast_forward {
                Ok(ArchiveOutcome::FastForwarded {
                    target_branch: base_branch,
                    base_commit,
                    merge_commit,
                    changed_paths,
                })
            } else {
                Ok(ArchiveOutcome::Merged {
                    target_branch: base_branch,
                    base_commit,
                    merge_commit,
                    changed_paths,
                })
            }
        }
    }
}

/// 归档是终态：不允许取消归档，新工作必须从当前基线分支另开会话。
pub async fn unarchive_session(_state: &AppState, _id: String) -> Result<()> {
    Err(AppError::InvalidInput(
        "archived sessions are read-only; start a new session from the current base branch"
            .to_string(),
    ))
}

/// 只列出已归档会话，供归档视图使用；不含子代理子会话。
pub async fn list_archived_sessions(state: &AppState) -> Result<Vec<DbSession>> {
    let db = state.db.lock().await;
    let all = db.list_sessions()?;
    Ok(all
        .into_iter()
        .filter(|s| s.archived && !is_subagent(s))
        .collect())
}

/// 按 id 读取单个会话；不存在时返回 `Ok(None)`（而不是错误），
/// 便于前端在会话被删除后做幂等处理。
pub async fn get_session(state: &AppState, id: String) -> Result<Option<DbSession>> {
    let db = state.db.lock().await;
    db.get_session(&id)
}

/// 删除 / 放弃会话前需要确认的风险信息。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionDeleteRisk {
    pub dirty_files: Vec<String>,
    pub unmerged_commits: usize,
    pub has_worktree: bool,
}

/// 读取删除会话前需要确认的风险：worktree 未提交改动与未合并提交数。
pub async fn session_delete_risk(state: &AppState, id: &str) -> Result<SessionDeleteRisk> {
    let session = {
        let db = state.db.lock().await;
        db.get_session(id)?
            .ok_or_else(|| AppError::NotFound(format!("Session not found: {id}")))?
    };
    let (dirty_files, unmerged_commits, has_worktree) =
        crate::project::session_worktree_parts(&session)?;
    Ok(SessionDeleteRisk {
        dirty_files,
        unmerged_commits,
        has_worktree,
    })
}

/// 永久删除会话及其消息；存在未提交改动或未合并提交时需要 `force`。
///
/// 删除前清理会话 worktree（失败时退回直接删目录）与分支。
pub async fn delete_session(state: &AppState, id: String, force: bool) -> Result<()> {
    let session = {
        let db = state.db.lock().await;
        db.get_session(&id)?
    };
    let Some(session) = session else {
        return Ok(());
    };

    let (dirty_files, unmerged_commits, _) = crate::project::session_worktree_parts(&session)?;
    if (!dirty_files.is_empty() || unmerged_commits > 0) && !force {
        return Err(AppError::InvalidInput(
            "session has uncommitted changes or unmerged commits; confirmation required"
                .to_string(),
        ));
    }

    if let (Some(worktree), Some(branch), Some(project_id)) = (
        session.worktree_path.as_deref(),
        session.branch.as_deref(),
        session.project_id.as_deref(),
    ) {
        let project_root = {
            let db = state.db.lock().await;
            db.get_project(project_id)?
                .map(|project| std::path::PathBuf::from(project.path))
        };
        if let Some(project_root) = project_root {
            let git = GitIntegration::open(&project_root)?;
            let path = std::path::PathBuf::from(worktree);
            if path.exists() {
                if let Err(error) = git.remove_worktree(&path) {
                    log::warn!(
                        "failed to remove worktree '{}': {}; falling back to directory removal",
                        path.display(),
                        error
                    );
                    if let Err(fs_error) = std::fs::remove_dir_all(&path) {
                        log::warn!(
                            "failed to remove worktree directory '{}': {}",
                            path.display(),
                            fs_error
                        );
                    }
                }
            }
            git.delete_branch(branch)?;
        }
    }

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

/// 计划执行只属于主会话：子代理会话拒绝计划，失败关闭而不是静默降级。
pub(crate) async fn ensure_plan_target_allows_execution(
    state: &AppState,
    session_id: &str,
) -> Result<()> {
    let kind = {
        let db = state.db.lock().await;
        db.get_session(session_id)?.map(|session| session.kind)
    };
    if kind.as_deref() == Some("subagent") {
        return Err(AppError::InvalidInput(
            "subagent sessions cannot execute plans".to_string(),
        ));
    }
    Ok(())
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
        // 子代理会话不产生、也不接受计划：失败关闭，不静默降级。
        ensure_plan_target_allows_execution(state, &session_id).await?;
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
            emit_content(app_handle, &clarify.session_id, clarify.question.clone());
            let row = assistant_row(&clarify.session_id, clarify.question.clone());
            {
                let db = state.db.lock().await;
                db.insert_message(&row)?;
            }
            emit_done(app_handle, &clarify.session_id, clarify.question.clone(), "completed");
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
            emit_content(app_handle, &preview.session_id, summary.clone());
            let row = assistant_row(&preview.session_id, summary.clone());
            {
                let db = state.db.lock().await;
                db.insert_message(&row)?;
            }
            emit_done(app_handle, &preview.session_id, summary.clone(), "completed");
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
    /// 由拆解结果投影出的多意图执行策略（承载本轮全部意图）。
    pub policy: ExecutionPolicy,
    pub path: PathSelection,
    pub tools_enabled: bool,
    pub allowed_tools: Option<Vec<String>>,
    /// 本轮意图绑定的技能已渲染成的提示词附录；`None` 表示无技能。
    pub skill_appendix: Option<String>,
    /// 本轮工作区根目录（文件工具与 shell 的相对路径基准）；`None` 为进程 CWD。
    pub workspace: Option<std::path::PathBuf>,
    pub model_id: String,
    /// 组装好的 fast 路径消息（system/persona/intents/memory/history）。
    pub fast_messages: Vec<Message>,
    /// 原始用户输入，planner 需要它作为目标。
    pub user_content: String,
    /// 本回合的日志 id（由 `prepare_turn` 创建或复用）。
    pub turn_id: String,
    /// 本回合开始时的提示词快照；热加载不影响已开始的回合。
    pub prompt_catalog: Arc<agent_core::prompts::PromptCatalog>,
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
    let plan = {
        let db = state.db.lock().await;
        crate::intent_plan::load_confirmable_plan(&db, session_id, plan_id)?
    };
    let inputs = load_session_inputs(state, session_id).await?;
    let content = planned_turn_content(&inputs, &plan);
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

/// 计划回合没有新的用户输入：用最近一条用户消息作原始目标，并附上已确认步骤。
///
/// 它只影响模型提示、记忆检索、persona 匹配与回合日志标题，不参与意图判定。
fn planned_turn_content(inputs: &TurnInputs, plan: &ExecutionPlan) -> String {
    let goal = inputs
        .messages
        .iter()
        .rev()
        .find(|message| message.role == "user")
        .map(|message| message.content.clone())
        .unwrap_or_else(|| "执行已确认的计划".to_string());
    let mut content = goal;
    content.push_str("\n\n已确认的执行计划：");
    // 已完成或已跳过的步骤不再交给模型，续跑不会重复做已经做完的工作。
    let remaining = plan.steps.iter().filter(|step| {
        matches!(step.status, StepStatus::Pending | StepStatus::Failed) || step.status == StepStatus::Running
    });
    for (index, step) in remaining.enumerate() {
        let detail = match &step.execution {
            ExecStep::AgentTask { instruction, .. } => instruction.as_str(),
            ExecStep::LlmCall { prompt, .. } => prompt.as_str(),
            ExecStep::ToolCall { tool, .. } => tool.as_str(),
            ExecStep::Condition { expression, .. } => expression.as_str(),
            ExecStep::Pipeline { name, .. } => name.as_str(),
        };
        content.push_str(&format!("\n{}. {}：{}", index + 1, step.label, detail));
    }
    content
}

/// 把本轮的意图产物推给前端（`emit == false` 的非流式入口不推）。
/// `session_turn_logs.intent_json` 中的单条任务（每条任务对应一个意图）。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TurnTaskEntry {
    pub intent_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub instruction: String,
    #[serde(default)]
    pub confidence: f32,
    #[serde(default)]
    pub uncertain: bool,
}

/// 解析 `intent_json`：优先新格式 `tasks`，找不到时回落到旧格式 `intents`。
///
/// 旧数据由两端产出过——直接写数组或写含 `intents` 键的对象；非对象/损坏
/// 一律返回空列表，不把历史日志解析失败升级成错误。
pub fn parse_turn_intents(raw: &str) -> Vec<TurnTaskEntry> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(key) = ["tasks", "intents"]
        .into_iter()
        .find(|key| value.get(*key).is_some_and(serde_json::Value::is_array))
    else {
        return Vec::new();
    };
    serde_json::from_value(value.get(key).cloned().unwrap_or_default()).unwrap_or_default()
}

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

    // 子代理回合由 agent 定义与意图简报直接合成单意图，不进入意图路由；
    // 主会话仍按每条消息重新拆解。
    let is_subagent = inputs.session.kind == "subagent";
    let (decomposition, origin, brief_source) = if is_subagent {
        let synthesized = synthesize_subagent_decomposition(state, &inputs.session, content).await?;
        (
            synthesized.decomposition,
            IntentOrigin::Subagent,
            Some(synthesized.brief_source),
        )
    } else {
        let (decomposition, origin) =
            resolve_turn_intents(state, session_id, &inputs, content, plan_id, &turn_id).await?;
        (decomposition, origin, None)
    };

    // 意图只解释当次问题：按 turn_id 落到 turn log，不写会话字段。
    state.turn_logs.set_intent(
        &turn_id,
        serde_json::json!({
            "tasks": decomposition.intents.iter().map(|item| serde_json::json!({
                "intent_id": item.intent.id,
                "name": item.intent.name,
                "instruction": item.instruction,
                "confidence": item.confidence,
                "uncertain": item.uncertain,
            })).collect::<Vec<_>>(),
            "source": if is_subagent {
                serde_json::json!("subagent")
            } else {
                serde_json::json!(decomposition.source)
            },
            "decision_source": decomposition.source,
            "agent_id": inputs.session.agent_id.clone(),
            "brief_source": brief_source,
            "confidence": decomposition.confidence,
            "at": Utc::now().to_rfc3339(),
        })
        .to_string(),
    );

    // 已确认的计划不参与澄清判定：用户已经点过「确认」；子代理也永不澄清。
    if !is_subagent && plan_id.is_none() && per_turn_routing {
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

    // 子代理没有路由过程，不写 understand 拆解条目。
    if !is_subagent {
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
    }

    // 任务意图：只产出待确认计划，本轮不执行（PRD §5.1）；子代理不产出计划。
    if !is_subagent && plan_id.is_none() && per_turn_routing {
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
    // 偏好角色与工具上限都优先在运行时 agent 目录里解析（Markdown 定义）。
    let agent_catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));
    let session_system_prompt =
        resolve_system_prompt(agent_catalog.as_deref(), &prompt_catalog, &inputs.session);
    // 子代理不解析人设：提示词只来自 agent 定义与任务协议。
    let (persona_block, persona_model, persona_name) = if is_subagent {
        (None, None, None)
    } else {
        resolve_persona_context(state, &inputs.session, content, active_persona_id).await
    };
    // 已确认的计划统一走 harness；其余消息按任务形状与本轮拆解出的意图记录路由标签。
    let shape = TaskShape {
        subgoals: policy.intents.len(),
        files: count_file_like_tokens(content),
        roles: distinct_role_count(&policy),
    };
    // 子代理不参与路径选择，固定走 fast。
    let path = if is_subagent {
        PathSelection::Fast
    } else {
        turn_path(&policy, origin, plan_id.is_some(), shape, orchestrate_enabled)
    };
    state.turn_logs.set_path(&turn_id, path_label(path));
    let route_summary = if is_subagent {
        format!(
            "子代理执行（{}）",
            inputs.session.agent_id.as_deref().unwrap_or("unknown")
        )
    } else if plan_id.is_some() {
        "执行已确认计划".to_string()
    } else if path == PathSelection::Orchestrate {
        format!(
            "编排路由（{} 个意图 / {} 个文件 / {} 类角色）",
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
            "source": if is_subagent { "subagent" } else { "routing" },
            "agent_id": inputs.session.agent_id.clone(),
            "brief_source": brief_source,
        })),
    );
    let (model_id, skipped_models) =
        resolve_turn_model(state, &inputs.session, &policy, persona_model.as_deref()).await;
    report_skipped_models(state, &skipped_models);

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

    let workspace = resolve_workspace(state, &inputs.session).await;

    // 意图绑定的技能在回合准备期解析一次：未安装/读取失败只告警跳过，不阻断。
    let skill_appendix = match decomposition.resolved.as_ref() {
        Some(resolved) if !resolved.skills.is_empty() => {
            let project_path = workspace.as_deref().and_then(|path| path.to_str());
            let rendered =
                crate::skills::render_skill_appendix(state, &resolved.skills, project_path).await;
            (!rendered.trim().is_empty()).then_some(rendered)
        }
        _ => None,
    };

    Ok(TurnResolution::Ready(Box::new(PreparedTurn {
        session: inputs.session,
        policy,
        path,
        tools_enabled: tools_enabled.unwrap_or(true),
        allowed_tools,
        skill_appendix,
        workspace,
        model_id,
        fast_messages,
        user_content: content.to_string(),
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

    if session.archived {
        return Err(AppError::InvalidInput(
            "session is archived and read-only".to_string(),
        ));
    }

    // 领域必须在首条消息前选定：首条消息时领域为空直接拒绝。
    // 已有消息的历史会话允许领域为空，保持普通聊天兜底；子代理不参与路由，豁免。
    if session.kind != "subagent"
        && session.intent_domain_id.is_none()
        && db.get_messages(session_id)?.is_empty()
    {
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
    if session.archived {
        return Err(AppError::InvalidInput(
            "session is archived and read-only".to_string(),
        ));
    }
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
    /// 子代理回合：由 agent 定义与简报合成，不经过路由。
    Subagent,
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
    let project_root: Option<std::path::PathBuf> = match session
        .worktree_path
        .as_deref()
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_dir())
    {
        Some(worktree) => Some(worktree),
        None => {
            let db = db.lock().await;
            session
                .project_id
                .as_deref()
                .and_then(|id| db.get_project(id).ok().flatten())
                .map(|project| std::path::PathBuf::from(project.path))
        }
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

/// 子代理回合的合成结果：单意图拆解与简报来源标记。
struct SynthesizedSubagent {
    decomposition: Decomposition,
    /// `brief`（会话保存了简报）或 `prompt_fallback`（回退为当轮内容）。
    brief_source: &'static str,
}

/// 子代理回合的合成拆解：按 agent 定义与意图简报构造单意图，不调用意图路由器。
///
/// 失败关闭：会话没有 `agent_id`、或目录里查不到该 agent 时直接报错，
/// 不静默退回路由——子代理本就不该参与意图路由。
async fn synthesize_subagent_decomposition(
    state: &AppState,
    session: &DbSession,
    content: &str,
) -> Result<SynthesizedSubagent> {
    let catalog = state
        .agents
        .read()
        .map_err(|_| AppError::Execution("agent catalog is unavailable".to_string()))?;
    build_subagent_decomposition(&catalog, session, content)
}

/// 合成子代理回合的单意图拆解；目录由调用方传入，便于测试注入。
fn build_subagent_decomposition(
    catalog: &AgentCatalog,
    session: &DbSession,
    content: &str,
) -> Result<SynthesizedSubagent> {
    let agent_id = session
        .agent_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::Execution("subagent session has no agent_id".to_string()))?;
    let def: AgentDef = catalog
        .get(agent_id)
        .map(|agent| agent.def.clone())
        .ok_or_else(|| AppError::Execution(format!("unknown subagent '{agent_id}'")))?;

    // 简报缺失或损坏时回退为当轮内容，不阻断执行。
    let brief = session
        .subagent_brief
        .as_deref()
        .and_then(|raw| match serde_json::from_str::<SubagentBrief>(raw) {
            Ok(brief) => Some(brief),
            Err(error) => {
                log::warn!(
                    "subagent brief of session '{}' is unreadable: {error}",
                    session.id
                );
                None
            }
        });

    let spec = def.execution.clone().unwrap_or_default();
    let intent_id = spec
        .intent_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("subagent.{agent_id}"));
    let name = spec
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| agent_id.to_string());
    // 工具只收不放：agent 硬边界与执行策略声明取交集。
    let enabled_tools = match (def.tools.clone(), spec.tools.clone()) {
        (Some(def_tools), Some(spec_tools)) => intersect_ceiling(Some(def_tools), &spec_tools),
        (Some(def_tools), None) => Some(def_tools),
        (None, spec_tools) => spec_tools,
    };
    let rounds = spec.max_iterations.or(def.steps);
    let config = IntentConfig {
        system_prompt_appendix: None,
        enabled_tools,
        model_id: def.model.as_ref().map(|model| model.model.clone()),
        max_iterations: None,
        auto_escalate: false,
        workflow: None,
        // 子代理不再二次选角色，也不能再派生子代理。
        preferred_roles: Vec::new(),
        allowed_subagents: Vec::new(),
        budget_cap: rounds,
    };
    let brief_source = match brief.as_ref().map(|brief| brief.goal.trim()) {
        Some(goal) if !goal.is_empty() => "brief",
        _ => "prompt_fallback",
    };
    let decomposition = Decomposition {
        intents: vec![DecomposedIntent {
            intent: IntentResult {
                id: intent_id,
                name,
                description: def.description.clone(),
                domain_id: session.intent_domain_id.clone().unwrap_or_default(),
                domain_name: String::new(),
                config,
                path: PathSelection::Fast,
                confidence: 1.0,
            },
            instruction: compose_subagent_instruction(&spec, &def, brief.as_ref(), content),
            confidence: 1.0,
            uncertain: false,
            probe_evidence: None,
        }],
        confidence: 1.0,
        uncertain: false,
        // 复用 Fallback：新增枚举值会影响事件与序列化兼容。
        source: DecisionSource::Fallback,
        candidates: Vec::new(),
        evidence: DecisionEvidence::default(),
        scope: None,
        scope_status: ScopeStatus::NotRequested,
        resolved: None,
    };
    Ok(SynthesizedSubagent {
        decomposition,
        brief_source,
    })
}

/// 把简报与 agent 执行声明拼成注入意图上下文的可读指令。
fn compose_subagent_instruction(
    spec: &AgentExecutionSpec,
    def: &AgentDef,
    brief: Option<&SubagentBrief>,
    content: &str,
) -> String {
    let mut text = String::new();
    let goal = brief
        .map(|brief| brief.goal.trim())
        .filter(|goal| !goal.is_empty())
        .unwrap_or_else(|| content.trim());
    text.push_str("目标：");
    text.push_str(goal);
    if let Some(brief) = brief {
        let constraints: Vec<&str> = brief
            .constraints
            .iter()
            .map(|constraint| constraint.trim())
            .filter(|constraint| !constraint.is_empty())
            .collect();
        if !constraints.is_empty() {
            text.push_str("\n约束：");
            for constraint in constraints {
                text.push_str("\n- ");
                text.push_str(constraint);
            }
        }
        if let Some(deliverable) = brief
            .deliverable
            .as_deref()
            .map(str::trim)
            .filter(|item| !item.is_empty())
        {
            text.push_str("\n期望产出：");
            text.push_str(deliverable);
        }
    }
    let directive = spec
        .instruction
        .as_deref()
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .unwrap_or_else(|| def.description.trim());
    if !directive.is_empty() {
        text.push_str("\n执行要求：");
        text.push_str(directive);
    }
    text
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

/// 会话系统提示词；子代理优先用 agent 定义，其余回退会话配置与内置默认值。
fn resolve_system_prompt(
    agents: Option<&AgentCatalog>,
    catalog: &agent_core::prompts::PromptCatalog,
    session: &DbSession,
) -> String {
    if session.kind == "subagent" {
        let agent_system = session.agent_id.as_deref().and_then(|agent_id| {
            agents.and_then(|agents| agents.get(agent_id).map(|agent| agent.def.system.clone()))
        });
        if let Some(system) = agent_system.filter(|system| !system.trim().is_empty()) {
            return system;
        }
    }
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
    // 0) 会话已绑定 worktree 且目录存在：工具直接落在独立 worktree。
    if let Some(worktree) = session.worktree_path.as_deref() {
        let path = std::path::PathBuf::from(worktree);
        if path.is_dir() {
            return Some(path);
        }
    }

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

/// 会话配置里的工具勾选列表；`config` 缺失或结构不对时返回 `None`（不限制，
/// 所有工具按运行时规则决定是否确认）。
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
) -> Option<&'a agent_engine::agents_catalog::agent_def::ResolvedAgent> {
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

/// 工具勾选列表：`会话勾选 ∩ 意图勾选 ∩ 偏好角色勾选`，仅决定哪些工具免确认；
/// 未勾选的工具仍可用，执行前需用户确认。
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

    // 子会话按自身 agent 定义收窄：agent 声明的 `tools` 是硬边界，
    // 执行策略的 `execution.tools` 只能在此基础上进一步收紧，不能放宽。
    if session.kind == "subagent" {
        if let Some(agent) = session
            .agent_id
            .as_deref()
            .and_then(|id| catalog.and_then(|catalog| catalog.get(id)))
        {
            let declared = match (
                agent.def.tools.clone(),
                agent
                    .def
                    .execution
                    .as_ref()
                    .and_then(|spec| spec.tools.clone()),
            ) {
                (Some(tools), Some(exec_tools)) => intersect_ceiling(Some(tools), &exec_tools),
                (Some(tools), None) => Some(tools),
                (None, exec_tools) => exec_tools,
            };
            if let Some(tools) = declared {
                return intersect_ceiling(ceiling, &tools);
            }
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

/// 子代理工具循环上限：harness 单段预算与 agent 声明取较小值。
///
/// agent 声明缺失时沿用 harness 预算；声明为 0 时按 1 处理，
/// 避免工具循环立刻空转结束。
fn subagent_turn_budget(
    per_segment_turns: usize,
    policy: &ExecutionPolicy,
    catalog: Option<&AgentCatalog>,
) -> usize {
    match resolve_max_iterations(policy, catalog) {
        Some(cap) => per_segment_turns.min(cap.max(1)),
        None => per_segment_turns,
    }
}

/// 本轮迭代上限：意图预算与偏好角色的轮数上限取较小值。
///
/// 角色只有在新配置显式给出 `preferred_roles` 时参与，旧意图保持原预算；
/// 两侧都没有则沿用全局默认。角色的轮数同样先查 agent 目录的 `steps`。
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

/// 按任务模式装配条目；`plan_dag` 仅在注入执行器时提供。
fn build_task_tool_entries(
    mode: TaskMode,
    turn_state: Arc<agent_engine::tools::task::TaskTurn>,
    runner: Option<Arc<dyn agent_engine::tools::plan_dag::DagRunner>>,
) -> Option<Vec<agent_engine::tools::convert::ToolEntry>> {
    let extras: Vec<_> = crate::task_protocol::allowed_task_tools(mode)
        .iter()
        .filter_map(|name| match *name {
            "todo_write" => Some(agent_engine::tools::convert::into_dynamic(
                agent_engine::tools::todo_write::TodoWrite::new(turn_state.clone()),
            )),
            "plan_dag" => runner.as_ref().map(|runner| {
                agent_engine::tools::convert::into_dynamic(
                    agent_engine::tools::plan_dag::PlanDag::new(turn_state.clone(), runner.clone()),
                )
            }),
            _ => None,
        })
        .collect();
    (!extras.is_empty()).then_some(extras)
}

/// 本回合的任务工具条目：按任务模式注入 `todo_write` / `plan_dag`。
///
/// 同一回合的两种工具共享同一个 `TaskTurn` 以执行首次调用锁定；DAG 执行器
/// 以当前回合上下文快照构造，节点在隔离的静默回合中运行。
fn task_tool_entries(
    state: &AppState,
    turn: &PreparedTurn,
    per_segment_turns: usize,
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
        TaskMode::Auto => agent_engine::tools::task::TaskTurn::new(session_id.clone(), store.clone()),
        pinned => agent_engine::tools::task::TaskTurn::pinned(session_id.clone(), pinned, store.clone()),
    });
    let runner: Option<Arc<dyn agent_engine::tools::plan_dag::DagRunner>> =
        matches!(mode, TaskMode::Auto | TaskMode::Dag).then(|| {
            let max_iterations = per_segment_turns.clamp(1, 100);
            let (_, policy) = subagent_run_config(state, turn);
            let context = crate::dag_runner::RunContext {
                session_id,
                model_id: turn.model_id.clone(),
                workspace: turn.workspace.clone(),
                tools_enabled: turn.tools_enabled,
                tool_ceiling: turn.allowed_tools.clone(),
                policy,
                prompt_catalog: turn.prompt_catalog.clone(),
                agents: state.agents.clone(),
                providers: state.providers.clone(),
                tools: state.tools.clone(),
                max_iterations,
            };
            let executor = Arc::new(crate::dag_runner::HarnessNodeExecutor::new(
                context.clone(),
            ));
            let runner = crate::dag_runner::HarnessDagRunner::new(store, context, executor);
            Arc::new(runner) as Arc<dyn agent_engine::tools::plan_dag::DagRunner>
        });
    build_task_tool_entries(mode, turn_state, runner)
}

/// 读取会话当前待办载荷中未完成的事项；读取或解析失败时返回空列表。
async fn pending_todos(state: &AppState, session_id: &str) -> Vec<String> {
    let db = state.db.lock().await;
    match db.load_session_task_state(session_id) {
        Ok(Some(task_state)) => crate::turn_harness::pending_todo_items(&task_state.payload),
        _ => Vec::new(),
    }
}

/// 按回合配置构造工具循环，并返回实际生效的单段回合上限。
///
/// 流式/非流式与各段共用同一组 builder 参数；实际生效上限供段结束计费使用，
/// 避免子代理被 agent 声明进一步收紧时 harness 仍按请求值记账。
fn build_tool_loop(
    state: &AppState,
    turn: &PreparedTurn,
    per_segment_turns: usize,
) -> (ToolLoop, usize) {
    let (subagent_agents, agent_policy) = subagent_run_config(state, turn);
    // 子代理还要受 agent 声明（execution.max_iterations / steps）约束；主会话不变。
    let per_segment_turns = if turn.session.kind == "subagent" {
        let catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));
        subagent_turn_budget(per_segment_turns, &turn.policy, catalog.as_deref())
    } else {
        per_segment_turns
    };
    // 单段回合上限至少 1，避免预算为 0 时工具循环立刻无效结束。
    let max_turns = per_segment_turns.clamp(1, 100);
    let loop_ = ToolLoop::new(state.providers.clone(), state.tools.clone())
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
        .with_task_extras(task_tool_entries(state, turn, max_turns))
        .with_max_iterations(max_turns);
    (loop_, max_turns)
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
    last_failure: Option<String>,
}

/// 合并流事件对应的段结束原因：`Failed` 为粘性，不会被后续 `TurnLimitReached` 覆盖。
fn merge_stream_end(current: SegmentEnd, incoming: SegmentEnd) -> SegmentEnd {
    match incoming {
        SegmentEnd::Failed(_) => incoming,
        SegmentEnd::HitTurnLimit => match current {
            SegmentEnd::Failed(_) => current,
            _ => incoming,
        },
        SegmentEnd::Completed => current,
    }
}

#[cfg(test)]
mod stream_end_tests {
    use super::*;

    #[test]
    fn failed_end_is_sticky_against_turn_limit() {
        let failed = merge_stream_end(
            SegmentEnd::Completed,
            SegmentEnd::Failed("connection reset".to_string()),
        );
        let after = merge_stream_end(failed, SegmentEnd::HitTurnLimit);
        assert!(matches!(after, SegmentEnd::Failed(msg) if msg == "connection reset"));
    }

    #[test]
    fn turn_limit_then_completed_keeps_turn_limit() {
        let end = merge_stream_end(SegmentEnd::Completed, SegmentEnd::HitTurnLimit);
        let end = merge_stream_end(end, SegmentEnd::Completed);
        assert!(matches!(end, SegmentEnd::HitTurnLimit));
    }
}

/// 用段结果与当前待办构造决策摘要。
fn segment_summary(outcome: &SegmentOutcome, pending: Vec<String>) -> SegmentSummary {
    SegmentSummary {
        end: outcome.end.clone(),
        turns_used: outcome.turns_used,
        text: outcome.text.clone(),
        failed_tools: outcome.failed_tools,
        pending_todos: pending,
        last_failure: outcome.last_failure.clone(),
    }
}

/// 构造流启动失败时的段结果，使错误进入统一的 tracker 决策与终态路径。
fn failed_outcome(error: &AppError) -> SegmentOutcome {
    SegmentOutcome {
        text: String::new(),
        end: SegmentEnd::Failed(error.to_string()),
        turns_used: 1,
        failed_tools: 0,
        last_failure: None,
    }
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
    let mut last_failure: Option<String> = None;
    let mut saw_done = false;
    let mut tool_starts: HashMap<String, (String, std::time::Instant)> = HashMap::new();
    let model_started = std::time::Instant::now();

    if let Some(ui) = app_handle {
        emit_phase(ui, &sess_id, "thinking");
    }

    while let Some(chunk) = stream.recv().await {
        match chunk {
            StreamEvent::Content(text) => {
                full_content.push_str(&text);
                if let Some(ui) = app_handle {
                    emit_content(ui, &sess_id, text);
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
                        &sess_id,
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
                    last_failure = Some(format!(
                        "{} 失败：{}",
                        tool_result.name,
                        clip_text(&tool_result.result, 160)
                    ));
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
                        &sess_id,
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
                    emit_phase(ui, &sess_id, "thinking");
                }
            }
            StreamEvent::Error(message) => {
                log::error!("streaming segment failed: {}", message);
                last_failure = Some(format!("模型流错误：{}", clip_text(&message, 200)));
                end = merge_stream_end(end, SegmentEnd::Failed(message));
            }
            StreamEvent::TurnLimitReached => {
                // 工具循环触达上限：按段结束处理，等待随后的 Done。
                log::warn!("streaming segment reached max turns limit");
                end = merge_stream_end(end, SegmentEnd::HitTurnLimit);
            }
            StreamEvent::Done => {
                saw_done = true;
                break;
            }
        }
    }

    // 通道异常关闭且未收到 Done：不得当作成功收尾。
    if !saw_done {
        log::error!("streaming segment closed without Done event");
        if last_failure.is_none() {
            last_failure = Some("模型流在完成前意外关闭".to_string());
        }
        end = merge_stream_end(
            end,
            SegmentEnd::Failed("stream closed before completion".to_string()),
        );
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
        last_failure,
    }
}

/// 下一段简报的模板类型。
#[derive(Clone, Copy)]
enum BriefingKind {
    Continuation,
    Closure,
    Retry,
}

/// 根据决策与当前进度生成下一段简报（续跑 / 收尾核对 / 瞬时错误重试模板）。
fn next_briefing(
    turn: &PreparedTurn,
    budget: &HarnessBudget,
    tracker: &HarnessTracker,
    summary: &SegmentSummary,
    kind: BriefingKind,
) -> String {
    let template = match kind {
        BriefingKind::Continuation => turn
            .prompt_catalog
            .get(agent_core::prompts::ids::SESSION_CONTINUATION),
        BriefingKind::Closure => turn
            .prompt_catalog
            .get(agent_core::prompts::ids::SESSION_CLOSURE),
        BriefingKind::Retry => turn
            .prompt_catalog
            .get(agent_core::prompts::ids::SESSION_RETRY),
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
        let segment_turns = tracker.next_segment_turns().clamp(1, 100);
        let (agent, effective_turns) = build_tool_loop(state, turn, segment_turns);
        let outcome = match agent
            .run_stream(
                &turn.model_id,
                messages.clone(),
                turn.tools_enabled,
                turn.allowed_tools.clone(),
                turn.skill_appendix.clone(),
            )
            .await
        {
            Ok(stream) => {
                consume_segment_stream(state, Some(app_handle), turn, stream, effective_turns).await
            }
            Err(error) => {
                log::error!("turn harness stream start failed: {}", error);
                failed_outcome(&error)
            }
        };
        let pending = pending_todos(state, &turn.session.id).await;
        let summary = segment_summary(&outcome, pending);
        let decision = tracker.on_segment(&summary, started.elapsed().as_secs());
        match decision {
            HarnessDecision::Continue { .. }
            | HarnessDecision::Closure { .. }
            | HarnessDecision::Retry { .. } => {
                let (kind, label) = match decision {
                    HarnessDecision::Closure { .. } => (BriefingKind::Closure, "收尾核对"),
                    HarnessDecision::Retry { .. } => (BriefingKind::Retry, "重试"),
                    _ => (BriefingKind::Continuation, "续跑"),
                };
                let briefing = next_briefing(turn, &budget, &tracker, &summary, kind);
                let first_line = briefing.lines().next().unwrap_or("").trim().to_string();
                emit_execution_log(
                    app_handle,
                    "info",
                    "planner",
                    format!(
                        "{}{}/{}：{}",
                        label,
                        tracker.segment_no(),
                        budget.max_segments,
                        clip_text(&first_line, 120)
                    ),
                );
                append_briefing(&mut messages, &outcome.text, &briefing);
                emit_phase(app_handle, &turn.session.id, "thinking");
            }
            HarnessDecision::Finish { text, completed } => {
                let (final_text, tail) =
                    compose_finish_content(&outcome.text, &text, completed);
                // 流式已输出本段正文；未完成收尾只补发提示，避免重复正文。
                if !tail.is_empty() {
                    emit_content(app_handle, &turn.session.id, tail);
                }
                emit_done(
                    app_handle,
                    &turn.session.id,
                    final_text.clone(),
                    if completed { "completed" } else { "incomplete" },
                );
                return Ok(final_text);
            }
            HarnessDecision::Abort { error } => {
                log::error!("turn harness aborted: {}", error);
                emit_done(app_handle, &turn.session.id, String::new(), "failed");
                return Err(AppError::Provider(error));
            }
        }
    }
}

/// 统一回合执行器的非流式路径：复用事件收集与段决策，但不推实时事件。
async fn execute_harness_non_streaming(state: &AppState, turn: &PreparedTurn) -> Result<String> {
    let budget = harness_budget(state).await;
    let mut tracker = HarnessTracker::new(turn.user_content.clone(), budget);
    let started = std::time::Instant::now();
    let mut messages = turn.fast_messages.clone();

    loop {
        let segment_turns = tracker.next_segment_turns().clamp(1, 100);
        let (agent, effective_turns) = build_tool_loop(state, turn, segment_turns);
        let outcome = match agent
            .run_stream(
                &turn.model_id,
                messages.clone(),
                turn.tools_enabled,
                turn.allowed_tools.clone(),
                turn.skill_appendix.clone(),
            )
            .await
        {
            Ok(stream) => {
                consume_segment_stream(state, None, turn, stream, effective_turns).await
            }
            Err(error) => {
                log::error!("turn harness stream start failed: {}", error);
                failed_outcome(&error)
            }
        };
        let pending = pending_todos(state, &turn.session.id).await;
        let summary = segment_summary(&outcome, pending);
        let decision = tracker.on_segment(&summary, started.elapsed().as_secs());
        match decision {
            HarnessDecision::Continue { .. }
            | HarnessDecision::Closure { .. }
            | HarnessDecision::Retry { .. } => {
                let kind = match decision {
                    HarnessDecision::Closure { .. } => BriefingKind::Closure,
                    HarnessDecision::Retry { .. } => BriefingKind::Retry,
                    _ => BriefingKind::Continuation,
                };
                let briefing = next_briefing(turn, &budget, &tracker, &summary, kind);
                append_briefing(&mut messages, &outcome.text, &briefing);
            }
            HarnessDecision::Finish { text, completed } => {
                let (final_text, _) =
                    compose_finish_content(&outcome.text, &text, completed);
                return Ok(final_text);
            }
            HarnessDecision::Abort { error } => {
                log::error!("turn harness aborted: {}", error);
                return Err(AppError::Provider(error));
            }
        }
    }
}


/// 合并本段正文与收尾提示，返回（最终内容，需额外补发给流的尾部）。
///
/// 未完成收尾保留模型最后一段输出，只把提示追加在末尾；流式路径正文已发过，
/// 尾部只返回提示部分，避免整段重复。正常完成时收尾文本就是最终回答。
fn compose_finish_content(
    segment_text: &str,
    finish_text: &str,
    completed: bool,
) -> (String, String) {
    let notice = finish_text.trim();
    let body = segment_text.trim_end();
    if notice.is_empty() {
        return (segment_text.to_string(), String::new());
    }
    if completed {
        let tail = if finish_text != segment_text {
            finish_text.to_string()
        } else {
            String::new()
        };
        return (finish_text.to_string(), tail);
    }
    let final_text = if body.is_empty() {
        finish_text.to_string()
    } else {
        format!("{body}\n\n{finish_text}")
    };
    (final_text, finish_text.to_string())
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
fn emit_phase(app_handle: &Ui, session_id: &str, phase: &str) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content: String::new(),
            done: false,
            tool_calls: None,
            phase: Some(phase.to_string()),
            session_id: Some(session_id.to_string()),
        },
    );
}

/// 发送一个增量文本 chunk，不改变当前阶段。
fn emit_content(app_handle: &Ui, session_id: &str, text: String) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content: text,
            done: false,
            tool_calls: None,
            phase: None,
            session_id: Some(session_id.to_string()),
        },
    );
}

/// 发送一次工具调用状态变化，`phase` 为 `None` 时保持前端当前阶段。
fn emit_tool_status(
    app_handle: &Ui,
    session_id: &str,
    tool_call: ToolCallEvent,
    phase: Option<&str>,
) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content: String::new(),
            done: false,
            tool_calls: Some(vec![tool_call]),
            phase: phase.map(str::to_string),
            session_id: Some(session_id.to_string()),
        },
    );
}

/// 发送结束 chunk；`phase` 取 `completed` 或 `failed`。
fn emit_done(app_handle: &Ui, session_id: &str, content: String, phase: &str) {
    app_handle.emit(
        "stream_chunk",
        StreamChunk {
            content,
            done: true,
            tool_calls: None,
            phase: Some(phase.to_string()),
            session_id: Some(session_id.to_string()),
        },
    );
}


/// 以统一回合执行器顺序执行一个已确认的会话计划。
///
/// 计划在确认前已落库为 `pending`；这里只接受 `pending` 计划（`cancelled`
/// 或已在执行的计划会被拒绝），因此「确认前无副作用」由状态机保证。
pub(crate) async fn execute_planned_turn(
    state: &AppState,
    app_handle: &Ui,
    turn: &PreparedTurn,
    plan_id: &str,
) -> Result<String> {
    let total_steps = {
        let db = state.db.lock().await;
        crate::intent_plan::load_confirmable_plan(&db, &turn.session.id, plan_id)?
            .steps
            .len()
    };
    log_turn(
        state,
        Some(&turn.turn_id),
        "confirm",
        "info",
        "确认计划",
        format!("用户确认，开始执行 {total_steps} 步"),
        Some(serde_json::json!({ "plan_id": plan_id })),
    );
    emit_execution_log(
        app_handle,
        "info",
        "planner",
        format!("计划已确认，开始执行: {total_steps} 步"),
    );
    execute_harness_streaming(state, app_handle, turn).await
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

    #[test]
    fn compose_finish_content_keeps_segment_text_and_only_emits_notice() {
        let notice = "本次执行已达到步数上限，任务尚未完成。可回复「继续」接着处理。";
        let (final_text, tail) =
            compose_finish_content("最后一段正文", notice, false);
        assert_eq!(final_text, format!("最后一段正文\n\n{notice}"));
        assert_eq!(tail, notice);

        let (final_text, tail) =
            compose_finish_content("", notice, false);
        assert_eq!(final_text, notice);
        assert_eq!(tail, notice);

        let (final_text, tail) =
            compose_finish_content("最终回答", "最终回答", true);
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
        use agent_engine::agents_catalog::agent_def::{AgentDef, AgentMode, AgentSource};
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
            execution: None,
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
        use agent_engine::agents_catalog::agent_def::{AgentDef, AgentMode, AgentSource};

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
            execution: None,
        }]);

        let policy = policy_with(None, &[]);
        assert_eq!(
            resolve_allowed_tools(&state, &session, &policy, Some(&catalog)),
            Some(vec!["read".to_string()]),
            "子会话只能使用 agent 定义里声明的工具"
        );
    }

    /// 子代理测试用 agent 定义；id 固定 `reviewer`。
    fn reviewer_def(
        model: Option<agent_engine::agents_catalog::agent_def::ModelSpec>,
        execution: Option<AgentExecutionSpec>,
        system: &str,
        tools: Option<Vec<String>>,
    ) -> AgentDef {
        use agent_engine::agents_catalog::agent_def::{AgentMode, AgentSource};

        AgentDef {
            id: "reviewer".to_string(),
            description: "审阅代码".to_string(),
            mode: AgentMode::Subagent,
            model,
            system: system.to_string(),
            tools,
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Project(std::path::PathBuf::from("agents/reviewer.md")),
            disabled: false,
            execution,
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
    fn subagent_turn_synthesizes_single_intent_from_brief_and_definition() {
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(
            Some(agent_engine::agents_catalog::agent_def::ModelSpec {
                provider: "test".to_string(),
                model: "reviewer-model".to_string(),
                variant: None,
            }),
            Some(AgentExecutionSpec {
                intent_id: Some("subagent.review".to_string()),
                name: Some("代码审阅".to_string()),
                instruction: Some("只看 diff".to_string()),
                tools: Some(vec!["read".to_string(), "grep".to_string()]),
                max_iterations: Some(6),
            }),
            "你是审阅者",
            Some(vec![
                "read".to_string(),
                "grep".to_string(),
                "shell".to_string(),
            ]),
        )]);
        let brief = serde_json::to_string(&SubagentBrief {
            goal: "审阅 session.rs".to_string(),
            constraints: vec!["只看错误处理".to_string()],
            deliverable: Some("按文件列出问题".to_string()),
            source_intent_id: Some("test.intent".to_string()),
        })
        .expect("brief json");
        let session = subagent_session_with_brief("reviewer", Some(&brief));

        let synthesized = build_subagent_decomposition(&catalog, &session, "顺手看看")
            .expect("synthesis");

        assert_eq!(synthesized.brief_source, "brief");
        let decomposition = synthesized.decomposition;
        assert_eq!(decomposition.intents.len(), 1, "子代理只有一个合成意图");
        assert_eq!(decomposition.source, DecisionSource::Fallback);
        let item = &decomposition.intents[0];
        assert_eq!(item.intent.id, "subagent.review");
        assert_eq!(item.intent.name, "代码审阅");
        assert_eq!(item.intent.domain_id, "test.domain");
        assert_eq!(item.intent.path, PathSelection::Fast);
        assert_eq!(
            item.intent.config.model_id.as_deref(),
            Some("reviewer-model")
        );
        assert_eq!(item.intent.config.budget_cap, Some(6));
        assert_eq!(
            item.intent.config.enabled_tools,
            Some(vec!["read".to_string(), "grep".to_string()]),
            "执行声明的工具只能收窄 agent 定义的工具边界"
        );
        assert!(item.intent.config.preferred_roles.is_empty(), "子代理不再选角色");
        assert!(
            item.intent.config.allowed_subagents.is_empty(),
            "子代理不能再派生子代理"
        );
        for needle in ["审阅 session.rs", "只看错误处理", "按文件列出问题", "只看 diff"] {
            assert!(
                item.instruction.contains(needle),
                "instruction 缺少「{needle}」: {}",
                item.instruction
            );
        }
    }

    #[test]
    fn subagent_turn_without_brief_falls_back_to_turn_content() {
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(None, None, "", None)]);
        let session = subagent_session_with_brief("reviewer", None);

        let synthesized =
            build_subagent_decomposition(&catalog, &session, "解释这段栈").expect("synthesis");

        assert_eq!(synthesized.brief_source, "prompt_fallback");
        let item = &synthesized.decomposition.intents[0];
        assert_eq!(item.intent.id, "subagent.reviewer", "缺省意图 id 用 agent id");
        assert!(item.instruction.contains("解释这段栈"));
    }

    #[test]
    fn subagent_turn_fails_closed_without_known_agent() {
        let catalog = AgentCatalog::from_defs(Vec::new());
        let session = subagent_session_with_brief("ghost", None);

        assert!(build_subagent_decomposition(&catalog, &session, "x").is_err());
        let missing_agent = subagent_session_with_brief("", None);
        assert!(
            build_subagent_decomposition(&catalog, &missing_agent, "x").is_err(),
            "没有 agent_id 的子会话不能退回意图路由"
        );
    }

    #[test]
    fn subagent_tools_intersect_execution_spec() {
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
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(
            None,
            Some(AgentExecutionSpec {
                tools: Some(vec!["Read".to_string()]),
                ..Default::default()
            }),
            "",
            Some(vec![
                "read".to_string(),
                "grep".to_string(),
                "shell".to_string(),
            ]),
        )]);
        let session = subagent_session_with_brief("reviewer", None);

        assert_eq!(
            resolve_allowed_tools(
                &state,
                &session,
                &policy_with(None, &[]),
                Some(&catalog)
            ),
            Some(vec!["read".to_string()]),
            "execution.tools 只在 agent 声明边界内收窄"
        );
    }

    #[test]
    fn subagent_turn_budget_takes_min_of_harness_and_agent_cap() {
        assert_eq!(subagent_turn_budget(10, &policy_with(Some(3), &[]), None), 3);
        assert_eq!(subagent_turn_budget(2, &policy_with(Some(9), &[]), None), 2);
        assert_eq!(subagent_turn_budget(10, &policy_with(None, &[]), None), 10);
        assert_eq!(
            subagent_turn_budget(10, &policy_with(Some(0), &[]), None),
            1,
            "预算 0 按 1 处理，避免工具循环空转"
        );
    }

    #[test]
    fn subagent_system_prompt_prefers_agent_definition() {
        let prompts = agent_core::prompts::builtin_catalog();
        let catalog = AgentCatalog::from_defs(vec![reviewer_def(None, None, "你是审阅者", None)]);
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

    /// 子代理不产生也不接受计划：计划执行必须失败关闭。
    #[tokio::test]
    async fn subagent_session_cannot_execute_plans() {
        use crate::state::{AppState, Paths};

        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::new(
            std::sync::Arc::new(agent_core::events::RecordingSink::default()),
            Paths {
                data_dir: dir.path().join("data"),
                config_dir: dir.path().join("config"),
                resource_dir: dir.path().join("resource"),
            },
        )
        .expect("state");
        let project_id = git_project_id(&state, &dir.path().join("repo")).await;
        let parent = create_session(
            &state,
            "t".into(),
            "test-model".into(),
            String::new(),
            None,
            None,
            Some(project_id),
        )
        .await
        .expect("parent session");
        let child = {
            let db = state.db.lock().await;
            db.create_subagent_session(&parent.id, "reviewer", "sub", "test-model", "test", None)
                .expect("child session")
        };

        assert!(ensure_plan_target_allows_execution(&state, &parent.id)
            .await
            .is_ok());
        let error = ensure_plan_target_allows_execution(&state, &child.id)
            .await
            .expect_err("子会话必须拒绝计划");
        assert!(matches!(error, AppError::InvalidInput(_)));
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
            subagent_brief: None,
            base_branch: None,
            base_commit: None,
            branch: None,
            worktree_path: None,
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

    /// 构造带独立目录的测试状态；返回值中的 `TempDir` 必须保活。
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
            policy: ExecutionPolicy {
                intents: Vec::new(),
                path: PathSelection::Fast,
            },
            path: PathSelection::Fast,
            tools_enabled: true,
            allowed_tools: None,
            skill_appendix: None,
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
    impl agent_engine::tools::plan_dag::DagRunner for NeverDagRunner {
        async fn run(
            &self,
            _session_id: &str,
            _request: agent_engine::tools::plan_dag::DagRequest,
        ) -> std::result::Result<String, String> {
            Err("runner should not be invoked".to_string())
        }
    }

    #[tokio::test]
    async fn task_tool_entries_auto_injects_both_tools() {
        let (_dir, state) = task_test_state();
        let turn = task_test_turn(&state, "auto");
        let entries = task_tool_entries(&state, &turn, 10).expect("auto 应注入任务工具");
        let names: Vec<String> = entries.iter().map(|entry| entry.name()).collect();
        assert_eq!(
            names,
            vec!["todo_write".to_string(), "plan_dag".to_string()]
        );
    }

    #[tokio::test]
    async fn task_tool_entries_pinned_injects_single_tool() {
        let (_dir, state) = task_test_state();

        let todo_turn = task_test_turn(&state, "todo");
        let todo_entries =
            task_tool_entries(&state, &todo_turn, 10).expect("todo 应注入 todo_write");
        let todo_names: Vec<String> = todo_entries.iter().map(|entry| entry.name()).collect();
        assert_eq!(todo_names, vec!["todo_write".to_string()]);

        let dag_turn = task_test_turn(&state, "dag");
        let dag_entries = task_tool_entries(&state, &dag_turn, 10).expect("dag 应注入 plan_dag");
        let dag_names: Vec<String> = dag_entries.iter().map(|entry| entry.name()).collect();
        assert_eq!(dag_names, vec!["plan_dag".to_string()]);
    }

    #[tokio::test]
    async fn task_tool_entries_disabled_for_subagent_or_tools_off() {
        let (_dir, state) = task_test_state();

        let mut subagent = task_test_turn(&state, "auto");
        subagent.session.kind = "subagent".to_string();
        assert!(task_tool_entries(&state, &subagent, 10).is_none());

        let mut tools_off = task_test_turn(&state, "auto");
        tools_off.tools_enabled = false;
        assert!(task_tool_entries(&state, &tools_off, 10).is_none());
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
        let turn_state =
            Arc::new(agent_engine::tools::task::TaskTurn::new("session-1", store.clone()));
        let runner: Arc<dyn agent_engine::tools::plan_dag::DagRunner> = Arc::new(NeverDagRunner);
        let entries = build_task_tool_entries(TaskMode::Auto, turn_state, Some(runner))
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
