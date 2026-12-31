use std::sync::Arc;

use agent_api::state::{AppState, Paths};
use agent_core::events::RecordingSink;

mod support;

fn test_state(dir: &std::path::Path) -> Arc<AppState> {
    let paths = Paths {
        data_dir: dir.join("data"),
        config_dir: dir.join("config"),
        resource_dir: dir.join("resource"),
    };
    AppState::new_shared(Arc::new(RecordingSink::default()), paths).expect("AppState")
}

async fn create_test_session(
    state: &AppState,
    dir: &std::path::Path,
) -> agent_core::db::models::Session {
    let project_id = support::git_project_id(state, &dir.join("repo")).await;
    agent_api::session::create_session(
        state,
        "lifecycle".into(),
        "test-model".into(),
        "test".into(),
        None,
        None,
        Some(project_id),
        None,
    )
    .await
    .expect("session")
}

#[tokio::test]
async fn unarchive_session_restores_writing_capability() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let session = create_test_session(&state, dir.path()).await;

    {
        let db = state.db.lock().await;
        db.set_session_archived(&session.id, true).expect("archive");
    }
    let archived = agent_api::session::list_archived_sessions(&state)
        .await
        .expect("list archived");
    assert!(archived.iter().any(|item| item.id == session.id));

    agent_api::session::unarchive_session(&state, session.id.clone())
        .await
        .expect("unarchive");

    let restored = agent_api::session::get_session(&state, session.id.clone())
        .await
        .expect("get session")
        .expect("session exists");
    assert!(!restored.archived);

    let archived = agent_api::session::list_archived_sessions(&state)
        .await
        .expect("list archived");
    assert!(archived.iter().all(|item| item.id != session.id));

    let send_result = agent_api::session::send_message_stream(
        &state,
        session.id.clone(),
        "after restore".into(),
        Some(false),
        None,
        None,
    )
    .await;
    if let Err(error) = send_result {
        assert!(
            !error.to_string().contains("archived"),
            "restored session must not be rejected as archived: {error}"
        );
    }

    let db = state.db.lock().await;
    let messages = db.get_messages(&session.id).expect("messages");
    assert!(messages
        .iter()
        .any(|message| message.content == "after restore"));
}

#[tokio::test]
async fn unarchive_unknown_session_returns_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());

    let error = agent_api::session::unarchive_session(&state, "missing-id".into())
        .await
        .expect_err("unknown session");
    assert_eq!(error.code(), 1003);
}

#[tokio::test]
async fn unarchive_active_session_returns_invalid_input() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let session = create_test_session(&state, dir.path()).await;

    let error = agent_api::session::unarchive_session(&state, session.id.clone())
        .await
        .expect_err("session not archived");
    assert_eq!(error.code(), -32602);
}
