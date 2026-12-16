//! 并行提交子代理任务：两个任务必须落到各自的子会话，并同时挂在父会话下。

use std::sync::Arc;

use agent_api::state::{AppState, Paths};
use agent_core::events::RecordingSink;
use agent_engine::tools::subagent::{SubagentRequest, SubagentRunner};

mod support;

#[tokio::test]
async fn concurrent_subagent_requests_get_distinct_child_sessions() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = Paths {
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
        resource_dir: dir.path().join("resource"),
    };
    let state = AppState::new_shared(Arc::new(RecordingSink::default()), paths).expect("AppState");
    let project_id = support::git_project_id(&state, &dir.path().join("repo")).await;
    let parent = agent_api::session::create_session(
        &state,
        "父会话".to_string(),
        "model-a".to_string(),
        "provider-a".to_string(),
        None,
        None,
        Some(project_id),
    )
    .await
    .expect("create parent session");

    let request = |agent: &str| SubagentRequest {
        parent_session_id: parent.id.clone(),
        agent_id: agent.to_string(),
        prompt: "并行执行的任务".to_string(),
        task_id: None,
        brief: None,
    };

    // 同时提交：两次 `run` 都立刻返回，后台任务各自跑在自己的子会话里。
    let (first, second) = tokio::join!(
        state.background.run(request("explorer")),
        state.background.run(request("reviewer")),
    );
    let first = first.expect("first spawn");
    let second = second.expect("second spawn");

    assert_ne!(first.task_id, second.task_id, "任务 id 必须互不相同");
    assert_ne!(first.session_id, second.session_id, "子会话必须各自独立");

    let children = state
        .db
        .lock()
        .await
        .child_sessions(&parent.id)
        .expect("query child sessions");
    assert_eq!(children.len(), 2, "两个子会话都必须挂在父会话下");
    assert!(
        children.iter().all(|child| child.kind == "subagent"),
        "子会话的 kind 必须是 subagent"
    );
}
