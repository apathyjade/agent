//! 回合入口：消息收发、取消与流式回合体。

use super::*;

/// 取消会话当前正在运行的回合，并等待其收尾（超时兜底写取消终态）。
pub async fn cancel_session(state: &AppState, session_id: &str) -> Result<()> {
    if let Some(active) = state.turn_logs.turn_for_session(session_id) {
        state.turn_logs.cancel_session(session_id);
        for _ in 0..50 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            if state.turn_logs.turn_for_session(session_id).as_deref() != Some(active.as_str()) {
                return Ok(());
            }
        }
        log_turn(
            state,
            Some(&active),
            "notice",
            "warn",
            "回合已取消",
            "取消超时，强制结束回合",
            None,
        );
        state
            .turn_logs
            .finish(&state.db, &active, "cancelled", "cancelled")
            .await;
        return Ok(());
    }
    state.turn_logs.cancel_session(session_id);
    Ok(())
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
    // 原子准入必须先于首个 await，避免并发发送同时看到空闲。
    let turn_id = match state.turn_logs.reserve(&session_id, None, &content, false) {
        Ok(id) => id,
        Err(_) => {
            settle_stale_turn(state, &session_id).await;
            state
                .turn_logs
                .reserve(&session_id, None, &content, false)
                .map_err(|active| {
                    AppError::Busy(format!(
                        "这个会话还有一条消息正在处理（回合 {active}）。请等它结束，或重启应用后再试。"
                    ))
                })?
        }
    };
    let guard = TurnGuard::new(state.turn_logs.clone(), state.db.clone(), turn_id.clone());
    let prepared = prepare_turn(
        state,
        &session_id,
        &content,
        tools_enabled,
        active_persona_id,
        Some(&turn_id),
        // 非流式入口（脚本）只落库，不推实时日志事件。
        false,
    )
    .await;
    // 路由/落库失败也要收尾，否则残留回合会让会话永久 busy。
    let turn = match prepared {
        Ok(turn) => turn,
        Err(error) => {
            guard.finish("failed", "unknown").await;
            return Err(error);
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
            guard.finish("completed", TURN_PATH_FAST).await;
        }
        Err(e) => {
            let cancelled = state.turn_logs.is_cancel_requested(&session_id);
            log_turn(
                state,
                Some(&turn.turn_id),
                "notice",
                if cancelled { "warn" } else { "error" },
                if cancelled {
                    "回合取消"
                } else {
                    "回合失败"
                },
                e.to_string(),
                Some(serde_json::json!({ "error": e.to_string() })),
            );
            if cancelled {
                guard.finish("cancelled", "cancelled").await;
            } else {
                guard.finish("failed", TURN_PATH_FAST).await;
            }
        }
    }

    let assistant_msg = result?;

    spawn_lifecycle_hooks(state, &session_id, &turn.session.model_id);

    Ok(assistant_msg)
}

/// 发送一条消息，把回复与执行过程通过 `stream_chunk` / `execution_log` /
/// `plan_progress` 事件增量推给前端。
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
    turn_id: Option<String>,
) -> Result<String> {
    // 拆解（decompose_message）与随后的普通聊天是同一逻辑回合，前端复用
    // 同一个 `turn_id`；原子准入在同一把锁内检查并占位，先于首个 await。
    let turn_id = match state
        .turn_logs
        .reserve(&session_id, turn_id.as_deref(), &content, true)
    {
        Ok(id) => id,
        Err(_) => {
            settle_stale_turn(state, &session_id).await;
            state
                .turn_logs
                .reserve(&session_id, turn_id.as_deref(), &content, true)
                .map_err(|active| {
                    AppError::Busy(format!(
                        "这个会话还有一条消息正在处理（回合 {active}）。请等它结束，或重启应用后再试。"
                    ))
                })?
        }
    };
    let guard = TurnGuard::new(state.turn_logs.clone(), state.db.clone(), turn_id.clone());
    let ui = Ui::from_state(state);

    let result = run_stream_turn(
        state,
        &ui,
        session_id.clone(),
        content,
        tools_enabled,
        active_persona_id,
        &turn_id,
    )
    .await;

    match result {
        Ok((full_content, path)) => {
            guard.finish("completed", &path).await;
            Ok(full_content)
        }
        Err(e) => {
            let cancelled = state.turn_logs.is_cancel_requested(&session_id);
            log_turn(
                state,
                Some(&turn_id),
                "notice",
                if cancelled { "warn" } else { "error" },
                if cancelled {
                    "回合取消"
                } else {
                    "回合失败"
                },
                e.to_string(),
                Some(serde_json::json!({ "error": e.to_string() })),
            );
            if cancelled {
                guard.finish("cancelled", "cancelled").await;
            } else {
                guard.finish("failed", "unknown").await;
            }
            Err(e)
        }
    }
}

/// [`send_message_stream`] 的实际回合体：成功后返回回答与路径标签。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_stream_turn(
    state: &AppState,
    app_handle: &Ui,
    session_id: String,
    content: String,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    turn_id: &str,
) -> Result<(String, String)> {
    // 路由完成时才 emit；不要在工作开始前就先播报
    // 一个「分类中」的阶段。

    // 两个入口共用同一个解析器：流式与非流式的路由、配方、模型与上下文
    // 不可能出现差异。
    let turn = prepare_turn(
        state,
        &session_id,
        &content,
        tools_enabled,
        active_persona_id,
        Some(turn_id),
        true,
    )
    .await?;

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

    let full_content = execute_harness_streaming(state, app_handle, &turn).await?;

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

    let path = TURN_PATH_FAST.to_string();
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
