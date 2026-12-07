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
    }
}

/// 拆解与随后的普通聊天属于同一逻辑回合：前端会沿用同一个 `turn_id`，
/// 后端不能把它误判成并发发送而拒绝。
#[tokio::test]
async fn send_stream_reuses_turn_of_same_request() {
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

    let turn_id = state
        .turn_logs
        .begin(&session.id, Some("turn-1"), "hi", true);

    // 未配置 provider，执行本身可能失败（或把失败写进回答后返回 Ok）；
    // 这里只关心它没有被 busy 守卫拒绝。
    let result = agent_api::session::send_message_stream(
        &state,
        session.id.clone(),
        "hi".into(),
        Some(false),
        None,
        None,
        Some(turn_id.clone()),
    )
    .await;
    if let Err(error) = result {
        assert_ne!(error.code(), 1001, "同一 turn_id 不应触发 busy");
    }

    state
        .turn_logs
        .finish(&state.db, &turn_id, "failed", "test")
        .await;
}

/// 确认计划时，拆解回合仍挂在会话上；execute_plan 必须复用它而不是报 busy。
#[tokio::test]
async fn execute_plan_reuses_decompose_turn() {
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
    }

    // 模拟 decompose_message 留下的、带有 plan_id 的待确认回合。
    let turn_id = state
        .turn_logs
        .begin(&session.id, Some("turn-1"), "hi", true);
    state.turn_logs.bind_plan(&turn_id, &plan.id);

    let result = agent_api::intent_plan::execute_plan(&state, &session.id, &plan.id).await;
    if let Err(error) = result {
        assert_ne!(error.code(), 1001, "确认自己计划的回合不应触发 busy");
    }

    assert!(
        state.turn_logs.turn_for_session(&session.id).is_none(),
        "执行结束后不应残留活跃回合"
    );

    state
        .turn_logs
        .finish(&state.db, &turn_id, "failed", "test")
        .await;
}

/// 发送即落库：拆解在返回前就把用户消息写入数据库，且同一回合重复拆解不重复落。
#[tokio::test]
async fn decompose_persists_user_message_once() {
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

    // 跳过「首条消息前必须选领域」的检查：先放一条历史消息。
    {
        let db = state.db.lock().await;
        db.insert_message(&agent_core::db::models::Message {
            id: "history-1".to_string(),
            session_id: session.id.clone(),
            role: "assistant".to_string(),
            content: "历史".to_string(),
            tool_calls: None,
            tool_call_id: None,
            tool_name: None,
            tokens: None,
            created_at: "2026-12-06T00:00:00Z".to_string(),
        })
        .expect("history");
    }

    let first = agent_api::intent_plan::decompose_message(
        &state,
        session.id.clone(),
        "新消息".into(),
        Some("turn-persist".into()),
        None,
    )
    .await
    .expect("decompose");
    assert_eq!(first.user_message.role, "user");
    assert_eq!(first.user_message.content, "新消息");

    // 同一 turn 重复拆解（重新规划）：复用同一条消息。
    let again = agent_api::intent_plan::decompose_message(
        &state,
        session.id.clone(),
        "新消息".into(),
        Some("turn-persist".into()),
        None,
    )
    .await
    .expect("decompose again");
    assert_eq!(again.user_message.id, first.user_message.id);

    let db = state.db.lock().await;
    let messages = db.get_messages(&session.id).expect("messages");
    let user_count = messages.iter().filter(|m| m.role == "user").count();
    assert_eq!(user_count, 1, "同一回合只应落一条用户消息");
}

/// 拆解失败不能留下活跃回合，否则这个会话之后每次发送都会被 busy 挡住。
#[tokio::test]
async fn decompose_error_does_not_leave_turn_busy() {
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
    // 明确清空领域：新会话可能继承默认领域，这里模拟「未选领域就发送」。
    agent_api::intent::set_session_intent_domain(&state, session.id.clone(), None)
        .await
        .expect("clear domain");

    // 新会话没有领域、也没有历史消息：拆解会在落库前被拒绝。
    agent_api::intent_plan::decompose_message(
        &state,
        session.id.clone(),
        "hi".into(),
        Some("turn-fail".into()),
        None,
    )
    .await
    .expect_err("缺少领域时必须拒绝");

    assert!(
        state.turn_logs.turn_for_session(&session.id).is_none(),
        "失败的拆解不应留下活跃回合"
    );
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
