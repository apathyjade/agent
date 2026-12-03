//! 同一会话并发发送必须被 busy 守卫挡住。
//!
//! 用确定性的方式制造「进行中的回合」，不依赖线程竞态。

use std::sync::Arc;

use agent_api::state::{AppState, Paths};
use agent_core::events::RecordingSink;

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
