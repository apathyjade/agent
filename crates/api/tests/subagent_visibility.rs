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

#[tokio::test]
async fn main_lists_and_project_sessions_hide_subagent_sessions() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = test_state(dir.path());

    support::init_git_repo(&dir.path().join("ws"));
    let project = agent_api::project::create_project(
        &state,
        "P".to_string(),
        dir.path().join("ws").to_string_lossy().to_string(),
    )
    .await
    .expect("project");

    let parent = agent_api::session::create_session(
        &state,
        "父会话".to_string(),
        "model-a".to_string(),
        "provider-a".to_string(),
        None,
        None,
        Some(project.id.clone()),
        None,
    )
    .await
    .expect("parent session");

    let child = {
        let db = state.db.lock().await;
        db.create_subagent_session(
            &parent.id,
            "explorer",
            "子会话",
            "model-a",
            "provider-a",
            None,
        )
        .expect("child session")
    };

    let all = agent_api::session::list_sessions(&state, Some(true), None)
        .await
        .expect("list sessions");
    assert!(all.iter().any(|s| s.id == parent.id), "父会话应保留");
    assert!(
        all.iter().all(|s| s.kind != "subagent"),
        "主列表不得包含子代理会话"
    );

    let by_project =
        agent_api::session::list_sessions(&state, Some(true), Some(project.id.clone()))
            .await
            .expect("list by project");
    assert!(by_project.iter().any(|s| s.id == parent.id));
    assert!(
        by_project.iter().all(|s| s.id != child.id),
        "按项目过滤也不得包含子会话"
    );

    agent_api::session::archive_session(&state, child.id.clone(), None)
        .await
        .expect("archive child");
    let archived = agent_api::session::list_archived_sessions(&state)
        .await
        .expect("archived sessions");
    assert!(
        archived.iter().all(|s| s.id != child.id),
        "归档列表也不得包含子会话"
    );

    let project_sessions = agent_api::project::get_project_sessions(&state, project.id.clone())
        .await
        .expect("project sessions");
    assert!(project_sessions.iter().any(|s| s.id == parent.id));
    assert!(
        project_sessions.iter().all(|s| s.id != child.id),
        "项目会话列表不得包含子会话"
    );
}

#[tokio::test]
async fn list_child_sessions_returns_only_children_of_parent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = test_state(dir.path());

    let project_id = support::git_project_id(&state, &dir.path().join("repo")).await;
    let parent_a = agent_api::session::create_session(
        &state,
        "A".to_string(),
        "m".to_string(),
        "p".to_string(),
        None,
        None,
        Some(project_id.clone()),
        None,
    )
    .await
    .expect("parent A");
    let parent_b = agent_api::session::create_session(
        &state,
        "B".to_string(),
        "m".to_string(),
        "p".to_string(),
        None,
        None,
        Some(project_id),
        None,
    )
    .await
    .expect("parent B");

    let (a1, a2, b1) = {
        let db = state.db.lock().await;
        let a1 = db
            .create_subagent_session(&parent_a.id, "explorer", "A1", "m", "p", None)
            .expect("A1");
        let a2 = db
            .create_subagent_session(&parent_a.id, "reviewer", "A2", "m", "p", None)
            .expect("A2");
        let b1 = db
            .create_subagent_session(&parent_b.id, "explorer", "B1", "m", "p", None)
            .expect("B1");
        (a1, a2, b1)
    };

    let children = agent_api::session::list_child_sessions(&state, parent_a.id.clone())
        .await
        .expect("children of A");
    assert_eq!(children.len(), 2);
    assert!(children.iter().all(|c| !c.running));
    let ids: Vec<&str> = children.iter().map(|c| c.session.id.as_str()).collect();
    assert!(ids.contains(&a1.id.as_str()));
    assert!(ids.contains(&a2.id.as_str()));
    assert!(!ids.contains(&b1.id.as_str()));

    let none = agent_api::session::list_child_sessions(&state, "missing".to_string())
        .await
        .expect("missing parent");
    assert!(none.is_empty(), "不存在的父会话返回空数组");
}

#[tokio::test]
async fn subagent_detail_inherits_parent_git_and_mcp_effective_values() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = test_state(dir.path());
    let project_id = support::git_project_id(&state, &dir.path().join("repo")).await;
    let parent = agent_api::session::create_session(
        &state,
        "parent".to_string(),
        "m".to_string(),
        "p".to_string(),
        None,
        None,
        Some(project_id),
        None,
    )
    .await
    .expect("parent");
    {
        let db = state.db.lock().await;
        db.update_session_linked_mcp_servers(&parent.id, &["github".to_string()])
            .expect("mcp binding");
    }
    let child = {
        let db = state.db.lock().await;
        db.create_subagent_session(&parent.id, "explorer", "child", "m", "p", None)
            .expect("child")
    };

    let parent_detail = agent_api::session::get_session(&state, parent.id.clone())
        .await
        .expect("get parent")
        .expect("parent exists");
    let child_detail = agent_api::session::get_session(&state, child.id.clone())
        .await
        .expect("get child")
        .expect("child exists");
    assert_eq!(child_detail.branch, parent_detail.branch);
    assert_eq!(child_detail.base_branch, parent_detail.base_branch);
    assert_eq!(child_detail.base_commit, parent_detail.base_commit);
    assert_eq!(child_detail.worktree_path, parent_detail.worktree_path);
    assert_eq!(
        child_detail.linked_mcp_servers,
        vec!["github".to_string()]
    );
    assert!(child_detail.parent_session_id.is_some());
    assert_eq!(child_detail.agent_id.as_deref(), Some("explorer"));

    let children = agent_api::session::list_child_sessions(&state, parent.id.clone())
        .await
        .expect("children");
    let summary = serde_json::to_value(&children[0]).expect("serialize child summary");
    assert!(summary.get("config").is_none());
    assert!(summary.get("linked_mcp_servers").is_none());
    assert_eq!(summary["running"], false);
}
