//! 统一 harness 回合循环、段收尾与流式事件适配。

use super::*;

/// 一段执行的汇总结果，供段循环构造 [`SegmentSummary`]。
pub(crate) struct SegmentOutcome {
    text: String,
    end: SegmentEnd,
    turns_used: usize,
    failed_tools: usize,
    last_failure: Option<String>,
}

/// 合并流事件对应的段结束原因：`Failed` 为粘性，不会被后续 `TurnLimitReached` 覆盖。
pub(crate) fn merge_stream_end(current: SegmentEnd, incoming: SegmentEnd) -> SegmentEnd {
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

#[cfg(test)]
mod turn_counter_tests {
    use super::*;

    #[test]
    fn parallel_tool_calls_in_one_reply_count_as_one_turn() {
        let mut counter = SegmentTurnCounter::default();
        counter.on_content();
        counter.on_tool_call();
        counter.on_tool_call();
        counter.on_tool_result();
        counter.on_tool_result();
        assert_eq!(counter.turns(), 1);
    }

    #[test]
    fn next_reply_after_tool_result_starts_new_turn() {
        let mut counter = SegmentTurnCounter::default();
        counter.on_tool_call();
        counter.on_tool_result();
        counter.on_content();
        counter.on_content();
        counter.on_tool_call();
        counter.on_tool_result();
        counter.on_content();
        assert_eq!(counter.turns(), 3);
    }

    #[test]
    fn empty_segment_counts_at_least_one_turn() {
        let counter = SegmentTurnCounter::default();
        assert_eq!(counter.turns(), 1);
    }
}

/// 用段结果与当前待办构造决策摘要。
pub(crate) fn segment_summary(outcome: &SegmentOutcome, pending: Vec<String>) -> SegmentSummary {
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
pub(crate) fn failed_outcome(error: &AppError) -> SegmentOutcome {
    SegmentOutcome {
        text: String::new(),
        end: SegmentEnd::Failed(error.to_string()),
        turns_used: 1,
        failed_tools: 0,
        last_failure: None,
    }
}

/// 段内模型回合计数：一条模型回复（含同轮多个并行工具调用）只计 1 回合。
#[derive(Debug, Default)]
pub(crate) struct SegmentTurnCounter {
    turns: usize,
    in_round: bool,
}

impl SegmentTurnCounter {
    /// 文本增量属于当前回合；若上一回合已结束则开始新回合。
    fn on_content(&mut self) {
        self.begin_if_idle();
    }

    /// 工具调用属于当前回合（同一回复里的多个调用不重复计回合）。
    fn on_tool_call(&mut self) {
        self.begin_if_idle();
    }

    /// 工具结果返回意味着本轮助手回复结束，下一条文本/工具调用进入下一回合。
    fn on_tool_result(&mut self) {
        self.in_round = false;
    }

    fn begin_if_idle(&mut self) {
        if !self.in_round {
            self.turns += 1;
            self.in_round = true;
        }
    }

    /// 可计费回合数：至少 1，避免无模型输出的异常段零计费。
    fn turns(&self) -> usize {
        self.turns.max(1)
    }
}

/// 消费一段流式事件：落库工具调用/结果并写日志；`app_handle` 为 `None` 时
/// 不向前端推任何实时事件（非流式路径复用同一套持久化逻辑）。
pub(crate) async fn consume_segment_stream(
    state: &AppState,
    app_handle: Option<&Ui>,
    turn: &PreparedTurn,
    mut stream: tokio::sync::mpsc::Receiver<StreamEvent>,
    per_segment_turns: usize,
) -> SegmentOutcome {
    let sess_id = turn.session.id.clone();
    let mut full_content = String::new();
    let mut turn_counter = SegmentTurnCounter::default();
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
                turn_counter.on_content();
                if let Some(ui) = app_handle {
                    emit_content(ui, &sess_id, text);
                }
            }
            StreamEvent::ToolCall(tool_call) => {
                turn_counter.on_tool_call();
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
                turn_counter.on_tool_result();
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
        _ => turn_counter.turns(),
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
pub(crate) enum BriefingKind {
    Continuation,
    Closure,
    Retry,
}

/// 根据决策与当前进度生成下一段简报（续跑 / 收尾核对 / 瞬时错误重试模板）。
pub(crate) fn next_briefing(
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
pub(crate) fn append_briefing(messages: &mut Vec<Message>, last_text: &str, briefing: &str) {
    if !last_text.trim().is_empty() {
        messages.push(Message::assistant(last_text.to_string()));
    }
    *messages = next_segment_messages(messages, briefing);
}

/// 统一回合执行核心：流式与非流式共用段循环与收尾决策。
///
/// `ui` 为 `Some` 时推送实时事件，为 `None` 时只返回最终回答。
async fn run_harness(state: &AppState, ui: Option<&Ui>, turn: &PreparedTurn) -> Result<String> {
    let budget = harness_budget(state).await;
    let mut tracker = HarnessTracker::new(turn.user_content.clone(), budget);
    let started = std::time::Instant::now();

    if ui.is_some() {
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
    }

    let mut messages = turn.fast_messages.clone();

    loop {
        if state.turn_logs.is_cancel_requested(&turn.session.id) {
            if let Some(app_handle) = ui {
                emit_done(app_handle, &turn.session.id, String::new(), "cancelled");
            }
            return Err(AppError::Provider("turn cancelled".to_string()));
        }
        let segment_turns = tracker.next_segment_turns().clamp(1, 100);
        let (agent, effective_turns) =
            build_tool_loop(state, turn, segment_turns, budget.total_turns);
        let outcome = match agent
            .run_stream(
                &turn.model_id,
                messages.clone(),
                turn.tools_enabled,
                turn.allowed_tools.clone(),
                None,
            )
            .await
        {
            Ok(stream) => consume_segment_stream(state, ui, turn, stream, effective_turns).await,
            Err(error) => {
                log::error!("turn harness stream start failed: {}", error);
                failed_outcome(&error)
            }
        };
        if state.turn_logs.is_cancel_requested(&turn.session.id) {
            if let Some(app_handle) = ui {
                emit_done(app_handle, &turn.session.id, String::new(), "cancelled");
            }
            return Err(AppError::Provider("turn cancelled".to_string()));
        }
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
                if let Some(app_handle) = ui {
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
                    emit_phase(app_handle, &turn.session.id, "thinking");
                }
                append_briefing(&mut messages, &outcome.text, &briefing);
            }
            HarnessDecision::Finish { text, completed } => {
                let (final_text, tail) = compose_finish_content(&outcome.text, &text, completed);
                if let Some(app_handle) = ui {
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
                }
                return Ok(final_text);
            }
            HarnessDecision::Abort { error } => {
                log::error!("turn harness aborted: {}", error);
                if let Some(app_handle) = ui {
                    emit_done(app_handle, &turn.session.id, String::new(), "failed");
                }
                return Err(AppError::Provider(error));
            }
        }
    }
}

/// 统一回合执行器的流式路径：按段循环运行工具循环并推送实时事件。
pub(crate) async fn execute_harness_streaming(
    state: &AppState,
    app_handle: &Ui,
    turn: &PreparedTurn,
) -> Result<String> {
    run_harness(state, Some(app_handle), turn).await
}

/// 统一回合执行器的非流式路径：复用同一核心但不推实时事件。
pub(crate) async fn execute_harness_non_streaming(
    state: &AppState,
    turn: &PreparedTurn,
) -> Result<String> {
    run_harness(state, None, turn).await
}

/// 合并本段正文与收尾提示，返回（最终内容，需额外补发给流的尾部）。
///
/// 未完成收尾保留模型最后一段输出，只把提示追加在末尾；流式路径正文已发过，
/// 尾部只返回提示部分，避免整段重复。正常完成时收尾文本就是最终回答。
pub(crate) fn compose_finish_content(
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
pub(crate) fn tool_status(is_error: bool) -> &'static str {
    if is_error {
        "failed"
    } else {
        "completed"
    }
}

///
/// 先于工具结果落库，历史顺序才能保持
/// `assistant(call)` → `tool(result)` → `assistant(final)`。
pub(crate) async fn persist_tool_call(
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
pub(crate) async fn persist_tool_result(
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
pub(crate) fn emit_phase(app_handle: &Ui, session_id: &str, phase: &str) {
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
pub(crate) fn emit_content(app_handle: &Ui, session_id: &str, text: String) {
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
pub(crate) fn emit_tool_status(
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
pub(crate) fn emit_done(app_handle: &Ui, session_id: &str, content: String, phase: &str) {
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

// ── 零散共享辅助 ──────────────────────────────────────────────────────────

/// 从人设解析结果中取出人设本体；未命中时返回 `None`。
pub(crate) fn persona_info(resolution: &PersonaResolution) -> Option<&PersonaInfo> {
    match resolution {
        PersonaResolution::Manual(persona)
        | PersonaResolution::Auto(persona)
        | PersonaResolution::Default(persona) => Some(persona),
        PersonaResolution::None => None,
    }
}

/// 人设提示词块：`你的当前角色：<emoji> <title>` 加人设正文。
pub(crate) fn persona_block(resolution: &PersonaResolution) -> Option<String> {
    persona_info(resolution).map(|persona| {
        format!(
            "你的当前角色：{} {}\n{}",
            persona.emoji, persona.title, persona.system_prompt
        )
    })
}

/// 人设自带的模型名；空串视为未指定。
pub(crate) fn persona_model_name(resolution: &PersonaResolution) -> Option<String> {
    persona_info(resolution)
        .map(|persona| persona.model_name.trim().to_string())
        .filter(|model| !model.is_empty())
}

/// 通过 `execution_log` 事件把一条执行日志推给前端。
pub(crate) fn emit_execution_log(app_handle: &Ui, level: &str, step: &str, message: String) {
    let entry = ExecutionLogEntry::new(level, step, message);
    app_handle.emit("execution_log", entry);
}
