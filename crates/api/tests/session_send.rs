//! 同一会话并发发送必须被 busy 守卫挡住。
//!
//! 用确定性的方式制造「进行中的回合」，不依赖线程竞态。

use std::sync::Arc;

use agent_api::state::{AppState, Paths};
use agent_core::events::RecordingSink;

mod support;

/// 建一个带 Git 仓库项目的测试会话。
async fn create_test_session(
    state: &AppState,
    dir: &std::path::Path,
) -> agent_core::db::models::Session {
    let project_id = support::git_project_id(state, &dir.join("repo")).await;
    agent_api::session::create_session(
        state,
        "t".into(),
        "test-model".into(),
        String::new(),
        None,
        None,
        Some(project_id),
    )
    .await
    .expect("session")
}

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

    let session = create_test_session(&state, dir.path()).await;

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

/// 拆解与随后的普通聊天属于同一逻辑回合：前端会沿用同一个 `turn_id`，
/// 后端不能把它误判成并发发送而拒绝。
#[tokio::test]
async fn send_stream_reuses_turn_of_same_request() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let session = create_test_session(&state, dir.path()).await;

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
