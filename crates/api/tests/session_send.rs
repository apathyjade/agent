//! 同一会话并发发送必须被 busy 守卫挡住；已确认计划的执行入口拒绝非 pending 计划。
//!
//! 用确定性的方式制造「进行中的回合」，不依赖线程竞态。

use std::sync::Arc;

use agent_api::state::{AppState, Paths};
use agent_core::events::RecordingSink;
use agent_engine::orchestrator::plan_types::{
    ExecStep, ExecutionPlan, PlanSource, PlanStatus, PlanStep, StepStatus,
};

/// 在隔离目录里装配一个真实 [`AppState`]（建库、迁移、写种子）。
fn test_state(dir: &std::path::Path) -> AppState {
    let paths = Paths {
        data_dir: dir.join("data"),
        config_dir: dir.join("config"),
        resource_dir: dir.join("resource"),
    };
    AppState::new(Arc::new(RecordingSink::default()), paths).expect("AppState should build")
}

#[tokio::test]
async fn send_on_busy_session_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());

    let session = agent_api::session::create_session(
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

    // 直接登记一个进行中的回合，模拟上一轮尚未结束。
    let turn_id = state
        .turn_logs
        .begin(&session.id, Some("turn-1"), "hi", true);
    assert_eq!(
        state.turn_logs.turn_for_session(&session.id).as_deref(),
        Some(turn_id.as_str())
    );

    let error = agent_api::session::send_message_stream(
        &state,
        session.id.clone(),
        "again".into(),
        Some(false),
        None,
        None,
        Some("turn-2".into()),
    )
    .await
    .expect_err("second send must be rejected");

    assert_eq!(error.code(), 1001);

    state
        .turn_logs
        .finish(&state.db, &turn_id, "failed", "test")
        .await;
}

/// 一条待确认的计划：步骤必须能映射回意图（`decomposition_from_plan` 只认
/// `AgentTask`），否则执行前的意图上下文重建会报「计划不可读」。
///
/// 工具列表为空，即使真的走到模型也不会产生文件副作用。
fn pending_plan(session_id: &str) -> ExecutionPlan {
    ExecutionPlan {
        id: "plan-test".to_string(),
        session_id: session_id.to_string(),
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
                system_prompt_appendix: None,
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
    }
}

#[tokio::test]
async fn execute_plan_rejects_non_pending_plan() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let session = agent_api::session::create_session(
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
    let plan = pending_plan(&session.id);
    {
        let db = state.db.lock().await;
        agent_api::intent_plan::persist_pending_plan(&db, &plan).expect("persist");
        db.update_execution_plan_status(&plan.id, "completed", None)
            .expect("complete");
    }

    agent_api::intent_plan::execute_plan(&state, &session.id, &plan.id)
        .await
        .expect_err("非 pending 计划必须被拒绝");
}
