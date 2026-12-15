//! 计划执行控制的纯 Rust 实现。
//!
//! 负责「执行一个已生成的计划」以及暂停 / 恢复 / 取消 / 查询状态。
//! 执行句柄存在 `AppState::active_executions` 里（session_id → handle），
//! 因此同一会话同一时刻只能有一个受控执行。
//!
//! 事件出口统一走 [`crate::ui::Ui`]，由它把 `plan_progress` 推给当前后端
//! （Tauri 或 daemon 的事件泵）。

use tokio::sync::mpsc;

use agent_core::error::{AppError, Result};
use agent_engine::orchestrator::runtime::ExecutionRuntime;

use crate::state::AppState;
use crate::ui::Ui;

pub use agent_engine::orchestrator::plan_types::{
    ExecutionHandle, ExecutionPlan, PlanProgressEvent,
};

/// 在后台执行一份计划 JSON，立即返回。
///
/// `plan_json` 是前端确认过的 `ExecutionPlan` 序列化结果；解析失败直接
/// 返回 `Err`。执行进度通过 `plan_progress` 事件推送，执行句柄会注册到
/// `active_executions[session_id]`，供后续 pause/resume/cancel 使用。
pub async fn execute_plan(
    state: &AppState,
    session_id: String,
    plan_json: String,
    turn_id: Option<String>,
) -> Result<()> {
    let plan: ExecutionPlan = serde_json::from_str(&plan_json)
        .map_err(|e| AppError::InvalidInput(format!("Invalid plan JSON: {}", e)))?;

    // 回合日志：自主执行由后端开启回合（前端未提供 id 时生成），
    // 结束后无论成败都落一条完整记录。
    let question = plan
        .steps
        .first()
        .map(|step| step.label.clone())
        .unwrap_or_else(|| "执行计划".to_string());
    let turn_id = state
        .turn_logs
        .begin(&session_id, turn_id.as_deref(), &question, true);
    state.turn_logs.set_path(&turn_id, "autonomous");
    state.turn_logs.bind_plan(&turn_id, &plan.id);
    let step_labels: Vec<String> = plan.steps.iter().map(|step| step.label.clone()).collect();
    state.turn_logs.push(
        &turn_id,
        "confirm",
        "info",
        "开始执行计划",
        &format!("共 {} 步", plan.steps.len()),
        Some(serde_json::json!({ "plan_id": plan.id, "steps": step_labels })),
    );

    let handle = ExecutionHandle::new(session_id.clone(), plan.id.clone());

    let runtime = ExecutionRuntime::new(
        state.providers.clone(),
        state.tools.clone(),
        state.db.clone(),
    )
    .with_agent_catalog(state.agents.read().ok().map(|guard| std::sync::Arc::clone(&guard)))
    .with_prompts(state.prompts.clone())
    .with_session_id(Some(session_id.clone()))
    .with_resolver(state.tool_resolver.clone())
    .with_usage_sink(state.usage_sink())
    .with_trace(Some(agent_core::llm_trace::TraceCtx {
        sink: state.llm_traces.clone(),
        turn_id: turn_id.clone(),
        session_id: session_id.clone(),
        stage: "execute".to_string(),
    }));

    let (event_tx, mut event_rx) = mpsc::channel::<PlanProgressEvent>(32);

    // 执行放到后台任务，命令本身立即返回。
    let plan_id = plan.id.clone();
    let sid = session_id.clone();
    let cf = handle.cancel_flag.clone();
    let pf = handle.pause_flag.clone();
    let ui = Ui::from_state(state);
    let app_handle = ui.clone();
    let turn_logs = state.turn_logs.clone();
    let db = state.db.clone();

    tokio::spawn(async move {
        match runtime.execute(plan, event_tx, cf, pf).await {
            Ok(()) => {
                log::info!("Plan {} completed successfully", plan_id);
                turn_logs.push(
                    &turn_id,
                    "review",
                    "info",
                    "计划执行完成",
                    "全部步骤执行结束",
                    Some(serde_json::json!({ "plan_id": plan_id })),
                );
                turn_logs
                    .finish(&db, &turn_id, "completed", "autonomous")
                    .await;
            }
            Err(e) => {
                log::error!("Plan {} failed: {}", plan_id, e);
                app_handle.emit(
                    "plan_progress",
                    PlanProgressEvent::new(plan_id.clone(), sid.clone(), "plan_failed", 0, 0)
                        .with_error(e.to_string()),
                );
                turn_logs.push(
                    &turn_id,
                    "notice",
                    "error",
                    "计划执行失败",
                    &e.to_string(),
                    Some(serde_json::json!({ "plan_id": plan_id })),
                );
                turn_logs
                    .finish(&db, &turn_id, "failed", "autonomous")
                    .await;
            }
        }
    });

    // 把 runtime 的进度事件原样转发给前端。
    let app_handle_clone = ui.clone();
    tokio::spawn(async move {
        while let Some(event) = event_rx.recv().await {
            app_handle_clone.emit("plan_progress", event);
        }
    });

    // 注册执行句柄。
    {
        let mut executions = state.active_executions.lock().await;
        executions.insert(session_id, handle);
    }

    Ok(())
}

/// 暂停该会话正在执行的计划。
///
/// 只置暂停标志，执行器会在下一个步骤边界停下；没有活跃执行时返回 `Err`。
pub async fn pause_execution(state: &AppState, session_id: String) -> Result<()> {
    let executions = state.active_executions.lock().await;
    if let Some(exec) = executions.get(&session_id) {
        exec.pause();
        Ok(())
    } else {
        Err(AppError::Execution(
            "No active execution for this session".to_string(),
        ))
    }
}

/// 恢复被暂停的计划；没有活跃执行时返回 `Err`。
pub async fn resume_execution(state: &AppState, session_id: String) -> Result<()> {
    let executions = state.active_executions.lock().await;
    if let Some(exec) = executions.get(&session_id) {
        exec.resume();
        Ok(())
    } else {
        Err(AppError::Execution(
            "No active execution for this session".to_string(),
        ))
    }
}

/// 取消计划并从 `active_executions` 中移除句柄。
///
/// 取消后该会话不再能 pause/resume，需要重新发起执行。
pub async fn cancel_execution(state: &AppState, session_id: String) -> Result<()> {
    // 先释放 executions 锁再 await 写库，避免与 finish 抢锁。
    let cancelled = {
        let mut executions = state.active_executions.lock().await;
        match executions.remove(&session_id) {
            Some(exec) => {
                exec.cancel();
                true
            }
            None => false,
        }
    };

    if !cancelled {
        return Err(AppError::Execution(
            "No active execution for this session".to_string(),
        ));
    }

    if let Some(turn_id) = state.turn_logs.turn_for_session(&session_id) {
        state.turn_logs.push(
            &turn_id,
            "notice",
            "warn",
            "执行已取消",
            "用户取消了自主执行",
            None,
        );
        state
            .turn_logs
            .finish(&state.db, &turn_id, "cancelled", "autonomous")
            .await;
    }

    Ok(())
}

/// 读取会话持久化的执行状态 JSON（`{"type":"idle"}` 等）；会话不存在时返回 `Ok(None)`。
pub async fn get_execution_status(state: &AppState, session_id: String) -> Result<Option<String>> {
    let db = state.db.lock().await;
    let sess = db.get_session(&session_id)?;
    Ok(sess.map(|s| s.execution_status))
}

/// 读取计划详情：`{ "plan": ExecutionPlan, "step_records": [...] }`。
///
/// 计划不存在时返回 `Ok(None)`；`step_records` 是该计划每一步的落库记录
/// （状态、结果），与 `plan` 的静态定义配合展示。
pub async fn get_plan_detail(
    state: &AppState,
    plan_id: String,
) -> Result<Option<serde_json::Value>> {
    let db = state.db.lock().await;

    let plan_record = db.get_execution_plan(&plan_id)?;

    let plan_record = match plan_record {
        Some(p) => p,
        None => return Ok(None),
    };

    let plan: ExecutionPlan = serde_json::from_str(&plan_record.plan_json)
        .map_err(|e| AppError::InvalidInput(format!("Failed to parse plan: {}", e)))?;

    let steps = db.get_plan_steps(&plan_id)?;

    Ok(Some(serde_json::json!({
        "plan": plan,
        "step_records": steps,
    })))
}
