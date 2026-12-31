use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use agent_api::project::{
    init_project_git, project_git_branches, project_git_commit, project_git_create_branch,
    project_git_delete_branch, project_git_log, project_git_status, project_git_switch_branch,
    session_git_status,
};
use agent_api::session::{
    archive_session, create_session, delete_session, send_message, session_delete_risk,
    ArchiveOutcome,
};
use agent_api::state::{AppState, Paths};
use agent_core::db::models::Session as DbSession;
use agent_core::error::AppError;
use agent_core::events::RecordingSink;
use agent_features::workspace::git::GitIntegration;

struct TestEnv {
    _dir: tempfile::TempDir,
    state: AppState,
    sink: Arc<RecordingSink>,
    root: PathBuf,
}

fn test_env() -> TestEnv {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_path_buf();
    let sink = Arc::new(RecordingSink::default());
    let state = AppState::new(
        sink.clone(),
        Paths {
            data_dir: root.join("data"),
            config_dir: root.join("config"),
            resource_dir: root.join("resource"),
        },
    )
    .expect("AppState should build");
    TestEnv {
        _dir: dir,
        state,
        sink,
        root,
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {:?} failed: stdout={} stderr={}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn init_repo(dir: &Path) {
    std::fs::create_dir_all(dir).expect("create repo dir");
    git(dir, &["init", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    std::fs::write(dir.join("README.md"), "init\n").expect("write readme");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "init"]);
}

async fn project_with_repo(env: &TestEnv, name: &str) -> (String, PathBuf) {
    let repo = env.root.join(name);
    init_repo(&repo);
    let project = agent_api::project::create_project(
        &env.state,
        name.to_string(),
        repo.to_string_lossy().into_owned(),
    )
    .await
    .expect("create project");
    (project.id, repo)
}

async fn new_session(state: &AppState, project_id: &str, title: &str) -> DbSession {
    create_session(
        state,
        title.to_string(),
        "test-model".to_string(),
        "test".to_string(),
        None,
        None,
        Some(project_id.to_string()),
        None,
    )
    .await
    .expect("create session")
}

async fn new_anchor_session(
    state: &AppState,
    project_id: &str,
    title: &str,
    anchor: &str,
) -> DbSession {
    create_session(
        state,
        title.to_string(),
        "test-model".to_string(),
        "test".to_string(),
        None,
        None,
        Some(project_id.to_string()),
        Some(anchor.to_string()),
    )
    .await
    .expect("create anchor session")
}

fn temp_archive_entries(env: &TestEnv) -> usize {
    let dir = env.root.join("data").join("archive-worktrees");
    match std::fs::read_dir(dir) {
        Ok(entries) => entries.count(),
        Err(_) => 0,
    }
}

fn worktree_dir(session: &DbSession) -> PathBuf {
    PathBuf::from(session.worktree_path.as_deref().expect("worktree_path"))
}

async fn session_archived(state: &AppState, id: &str) -> bool {
    let db = state.db.lock().await;
    db.get_session(id)
        .expect("get session")
        .expect("session exists")
        .archived
}

#[tokio::test]
async fn create_session_requires_project_binding() {
    let env = test_env();
    let err = create_session(
        &env.state,
        "t".into(),
        "test-model".into(),
        "test".into(),
        None,
        None,
        None,
        None,
    )
    .await
    .expect_err("缺少 project_id 必须被拒绝");
    assert!(matches!(err, AppError::InvalidInput(_)), "err={err}");
    assert!(err.to_string().contains("session must bind a project"));

    let stored = agent_api::session::list_sessions(&env.state, Some(true), None)
        .await
        .expect("list");
    assert!(stored.is_empty(), "失败时不得落库任何会话");
}

#[tokio::test]
async fn create_session_rejects_non_git_project() {
    let env = test_env();
    let plain = env.root.join("plain");
    std::fs::create_dir_all(&plain).expect("plain dir");
    let project = agent_api::project::create_project(
        &env.state,
        "plain".into(),
        plain.to_string_lossy().into_owned(),
    )
    .await
    .expect("project");

    let err = create_session(
        &env.state,
        "t".into(),
        "test-model".into(),
        "test".into(),
        None,
        None,
        Some(project.id.clone()),
        None,
    )
    .await
    .expect_err("非 git 项目必须被拒绝");
    assert!(matches!(err, AppError::Workspace(_)), "err={err}");
    assert!(
        err.to_string()
            .contains("project git not initialized; run project.git_init first"),
        "err={err}"
    );
    let stored = agent_api::session::list_sessions(&env.state, Some(true), None)
        .await
        .expect("list");
    assert!(stored.is_empty(), "失败时不得落库任何会话");
}

#[tokio::test]
async fn create_session_creates_branch_and_worktree() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let main_head = git(&repo, &["rev-parse", "HEAD"]);

    let session = new_session(&env.state, &project_id, "会话").await;

    assert_eq!(
        session.branch.as_deref(),
        Some(format!("ai/{}", session.id).as_str())
    );
    assert_eq!(session.base_branch.as_deref(), Some("main"));
    assert_eq!(session.base_commit.as_deref(), Some(main_head.as_str()));
    let worktree = worktree_dir(&session);
    assert!(
        worktree.is_dir(),
        "worktree 目录应存在: {}",
        worktree.display()
    );
    assert_eq!(
        git(&worktree, &["rev-parse", "--abbrev-ref", "HEAD"]),
        format!("ai/{}", session.id)
    );
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), main_head);
}

#[tokio::test]
async fn subagent_session_inherits_branch_and_worktree() {
    let env = test_env();
    let (project_id, _repo) = project_with_repo(&env, "repo").await;
    let parent = new_session(&env.state, &project_id, "父会话").await;

    let child = {
        let db = env.state.db.lock().await;
        db.create_subagent_session(&parent.id, "reviewer", "子会话", "test-model", "test", None)
            .expect("create subagent session")
    };

    assert_eq!(child.branch, parent.branch);
    assert_eq!(child.worktree_path, parent.worktree_path);
    assert_eq!(child.base_branch, parent.base_branch);
    assert_eq!(child.base_commit, parent.base_commit);
}

#[tokio::test]
async fn project_git_status_and_init_roundtrip() {
    let env = test_env();
    let plain = env.root.join("fresh");
    std::fs::create_dir_all(&plain).expect("fresh dir");
    std::fs::write(plain.join("keep.txt"), "keep\n").expect("write keep");
    let project = agent_api::project::create_project(
        &env.state,
        "fresh".into(),
        plain.to_string_lossy().into_owned(),
    )
    .await
    .expect("project");

    let before = project_git_status(&env.state, &project.id)
        .await
        .expect("status");
    assert!(!before.initialized);

    git(&plain, &["init", "-b", "main"]);
    git(&plain, &["config", "user.name", "Test"]);
    git(&plain, &["config", "user.email", "test@example.com"]);

    let after = init_project_git(&env.state, &project.id)
        .await
        .expect("init project git");
    assert!(after.initialized);
    assert_eq!(after.branch.as_deref(), Some("main"));
    assert!(after.head.is_some());
    assert_eq!(
        std::fs::read_to_string(plain.join("keep.txt")).expect("keep.txt"),
        "keep\n",
        "已有文件必须保留"
    );

    let again = init_project_git(&env.state, &project.id)
        .await
        .expect("init again");
    assert_eq!(again.head, after.head);
}

#[tokio::test]
async fn project_git_commit_and_branches() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;

    let branches = project_git_branches(&env.state, &project_id)
        .await
        .expect("branches");
    assert!(branches.iter().any(|b| b.name == "main" && b.is_current));

    std::fs::write(repo.join("a.txt"), "a\n").expect("write a");
    let sha = project_git_commit(&env.state, &project_id, "feat: a".into())
        .await
        .expect("commit");
    assert!(sha.is_some());
    let status = project_git_status(&env.state, &project_id)
        .await
        .expect("status");
    assert_eq!(status.dirty_count, 0);

    let err = project_git_commit(&env.state, &project_id, "  ".into())
        .await
        .expect_err("空消息必须报错");
    assert!(matches!(err, AppError::InvalidInput(_)), "err={err}");

    let log = project_git_log(&env.state, &project_id, Some(5))
        .await
        .expect("log");
    assert!(log.iter().any(|c| c.message.contains("feat: a")));

    project_git_create_branch(&env.state, &project_id, "dev".into())
        .await
        .expect("create branch");
    project_git_switch_branch(&env.state, &project_id, "dev".into())
        .await
        .expect("switch branch");

    std::fs::write(repo.join("dirty.txt"), "dirty\n").expect("write dirty");
    let err = project_git_switch_branch(&env.state, &project_id, "main".into())
        .await
        .expect_err("dirty 切换应被拒绝");
    assert!(err.to_string().contains("uncommitted changes"), "err={err}");
    assert!(repo.join("dirty.txt").exists(), "不得自动 stash 或丢弃改动");
    std::fs::remove_file(repo.join("dirty.txt")).expect("remove dirty");

    project_git_switch_branch(&env.state, &project_id, "main".into())
        .await
        .expect("switch back");
    project_git_delete_branch(&env.state, &project_id, "dev".into())
        .await
        .expect("delete branch");
    let branches = project_git_branches(&env.state, &project_id)
        .await
        .expect("branches");
    assert!(!branches.iter().any(|b| b.name == "dev"));
}

#[tokio::test]
async fn session_git_status_reports_worktree_changes() {
    let env = test_env();
    let (project_id, _repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;

    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("w.txt"), "work\n").expect("write worktree file");

    let status = session_git_status(&env.state, &session.id)
        .await
        .expect("session git status");
    assert_eq!(status.branch, session.branch);
    assert_eq!(status.base_branch.as_deref(), Some("main"));
    assert_eq!(status.base_commit, session.base_commit);
    assert!(status.dirty_files.iter().any(|p| p.contains("w.txt")));
    assert_eq!(status.unmerged_commits, 0);
    assert!(!status.archived);

    GitIntegration::open(&worktree)
        .expect("open worktree")
        .commit_all("work")
        .expect("commit worktree");
    let status = session_git_status(&env.state, &session.id)
        .await
        .expect("status after commit");
    assert!(status.dirty_files.is_empty());
    assert_eq!(status.unmerged_commits, 1);
}

#[tokio::test]
async fn archive_session_merges_worktree_and_emits_event() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "功能").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("feature.txt"), "hello\n").expect("write feature");

    let outcome = archive_session(
        &env.state,
        session.id.clone(),
        Some("feat: add feature".into()),
    )
    .await
    .expect("archive");
    match &outcome {
        ArchiveOutcome::Merged {
            target_branch,
            merge_commit,
            changed_paths,
            ..
        }
        | ArchiveOutcome::FastForwarded {
            target_branch,
            merge_commit,
            changed_paths,
            ..
        } => {
            assert_eq!(target_branch, "main");
            assert!(!merge_commit.is_empty());
            assert!(
                changed_paths.iter().any(|p| p == "feature.txt"),
                "paths={changed_paths:?}"
            );
        }
        other => panic!("期望 Merged/FastForwarded，实际 {other:?}"),
    }

    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(
        std::fs::read_to_string(repo.join("feature.txt"))
            .expect("feature.txt")
            .trim(),
        "hello",
        "合并后的文件内容应出现在主工作区"
    );
    let status = GitIntegration::open(&repo)
        .expect("open main")
        .status_summary()
        .expect("status");
    assert_eq!(status.dirty_count, 0);
    assert!(git(&repo, &["log", "--format=%s"]).contains("feat: add feature"));

    assert!(!worktree.exists(), "worktree 应被移除");
    let branches = git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]);
    assert!(branches.is_empty(), "会话分支应被删除: {branches}");
    assert!(session_archived(&env.state, &session.id).await);

    let events = env.sink.events();
    let merged = events
        .iter()
        .find(|event| event.0 == agent_protocol::events::BRANCH_MERGED)
        .expect("应发出 branch_merged 事件");
    assert_eq!(merged.1, None, "事件无会话归属");
    assert_eq!(merged.3["target_branch"], serde_json::json!("main"));
    assert_eq!(
        merged.3["source_branch"],
        serde_json::json!(format!("ai/{}", session.id))
    );
    assert_eq!(
        merged.3["base_commit"],
        serde_json::json!(session.base_commit.clone())
    );
    assert!(merged.3["merge_commit"]
        .as_str()
        .is_some_and(|s| !s.is_empty()));
    assert!(merged.3["changed_paths"]
        .as_array()
        .is_some_and(|items| items.iter().any(|v| v == "feature.txt")));
}

#[tokio::test]
async fn archive_session_without_changes_is_nothing_to_merge() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let head_before = git(&repo, &["rev-parse", "HEAD"]);
    let session = new_session(&env.state, &project_id, "空会话").await;
    let worktree = worktree_dir(&session);

    let outcome = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("archive");
    assert!(
        matches!(outcome, ArchiveOutcome::NothingToMerge { .. }),
        "{outcome:?}"
    );
    assert!(session_archived(&env.state, &session.id).await);
    assert!(!worktree.exists());
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD"]),
        head_before,
        "不得产生新提交"
    );
    assert!(git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
}

#[tokio::test]
async fn archive_session_merges_into_anchor_when_main_on_other_branch() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("a.txt"), "a\n").expect("write a");

    git(&repo, &["checkout", "-b", "other"]);
    std::fs::write(repo.join("other-dirty.txt"), "keep\n").expect("dirty other");
    let outcome = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("archive into anchor");
    match &outcome {
        ArchiveOutcome::Merged { target_branch, .. }
        | ArchiveOutcome::FastForwarded { target_branch, .. } => {
            assert_eq!(target_branch, "main");
        }
        other => panic!("expected merged, got {other:?}"),
    }
    assert!(session_archived(&env.state, &session.id).await);
    assert!(!worktree.is_dir());
    assert!(git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "other");
    assert_eq!(
        std::fs::read_to_string(repo.join("other-dirty.txt")).expect("dirty file"),
        "keep\n"
    );
    assert_eq!(git(&repo, &["show", "main:a.txt"]), "a");
    assert!(!repo.join("a.txt").exists());
    assert_eq!(temp_archive_entries(&env), 0);
}

#[tokio::test]
async fn archive_session_with_explicit_anchor_merges_into_anchor() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    git(&repo, &["branch", "develop"]);
    let session = new_anchor_session(&env.state, &project_id, "锚点", "develop").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("feature.txt"), "feature\n").expect("write feature");
    std::fs::write(repo.join("main-dirty.txt"), "keep\n").expect("dirty main");
    let main_head = git(&repo, &["rev-parse", "refs/heads/main"]);

    let outcome = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("archive");
    match &outcome {
        ArchiveOutcome::Merged { target_branch, .. }
        | ArchiveOutcome::FastForwarded { target_branch, .. } => {
            assert_eq!(target_branch, "develop");
        }
        other => panic!("expected merged, got {other:?}"),
    }
    assert!(session_archived(&env.state, &session.id).await);
    assert!(!worktree.is_dir());
    assert_eq!(git(&repo, &["rev-parse", "refs/heads/main"]), main_head);
    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git(&repo, &["show", "develop:feature.txt"]), "feature");
    assert_eq!(
        std::fs::read_to_string(repo.join("main-dirty.txt")).expect("dirty"),
        "keep\n"
    );
    assert_eq!(temp_archive_entries(&env), 0);
    let events = env.sink.events();
    let merged = events
        .iter()
        .find(|event| event.0 == agent_protocol::events::BRANCH_MERGED)
        .expect("branch_merged event");
    assert_eq!(merged.3["target_branch"], serde_json::json!("develop"));
}

#[tokio::test]
async fn archive_session_anchor_deleted_fails_without_side_effects() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    git(&repo, &["branch", "develop"]);
    let session = new_anchor_session(&env.state, &project_id, "锚点", "develop").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("a.txt"), "a\n").expect("write a");
    git(&repo, &["branch", "-D", "develop"]);

    let err = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect_err("missing anchor");
    assert!(err.to_string().contains("does not exist"), "err={err}");
    assert!(!session_archived(&env.state, &session.id).await);
    assert!(worktree.is_dir());
    assert!(!git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
    assert_eq!(temp_archive_entries(&env), 0);
}

#[tokio::test]
async fn archive_session_anchor_checked_out_elsewhere_fails_without_side_effects() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    git(&repo, &["branch", "develop"]);
    let session = new_anchor_session(&env.state, &project_id, "锚点", "develop").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("a.txt"), "a\n").expect("write a");
    let other_wt = env.root.join("develop-wt");
    git(
        &repo,
        &[
            "worktree",
            "add",
            other_wt.to_string_lossy().as_ref(),
            "develop",
        ],
    );

    let err = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect_err("anchor checked out elsewhere");
    assert!(err.to_string().contains("checked out"), "err={err}");
    assert!(!session_archived(&env.state, &session.id).await);
    assert!(worktree.is_dir());
    assert!(other_wt.is_dir());
    assert!(!git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
    assert_eq!(temp_archive_entries(&env), 0);
}

#[tokio::test]
async fn archive_session_anchor_advanced_without_session_changes_is_nothing_to_merge() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    git(&repo, &["branch", "develop"]);
    let session = new_anchor_session(&env.state, &project_id, "锚点", "develop").await;
    let worktree = worktree_dir(&session);
    git(&repo, &["checkout", "develop"]);
    std::fs::write(repo.join("anchor.txt"), "anchor\n").expect("write anchor");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-m", "advance anchor"]);
    let develop_tip = git(&repo, &["rev-parse", "refs/heads/develop"]);
    git(&repo, &["checkout", "main"]);

    let outcome = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("archive");
    assert!(
        matches!(outcome, ArchiveOutcome::NothingToMerge { ref target_branch } if target_branch == "develop"),
        "{outcome:?}"
    );
    assert!(session_archived(&env.state, &session.id).await);
    assert!(!worktree.is_dir());
    assert_eq!(
        git(&repo, &["rev-parse", "refs/heads/develop"]),
        develop_tip
    );
    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(temp_archive_entries(&env), 0);
}

#[tokio::test]
async fn archive_session_anchor_conflict_cleans_temp_worktree() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    git(&repo, &["branch", "develop"]);
    let session = new_anchor_session(&env.state, &project_id, "锚点", "develop").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("README.md"), "session change\n").expect("write session");
    git(&repo, &["checkout", "develop"]);
    std::fs::write(repo.join("README.md"), "develop change\n").expect("write develop");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-m", "develop change"]);
    let develop_tip = git(&repo, &["rev-parse", "refs/heads/develop"]);
    git(&repo, &["checkout", "main"]);

    let outcome = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("conflict is an outcome");
    match outcome {
        ArchiveOutcome::Conflict { paths, message } => {
            assert!(paths.iter().any(|p| p == "README.md"), "paths={paths:?}");
            assert!(message.contains("develop"), "message={message}");
        }
        other => panic!("expected conflict, got {other:?}"),
    }
    assert!(!session_archived(&env.state, &session.id).await);
    assert!(worktree.is_dir());
    assert!(!git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
    assert_eq!(
        git(&repo, &["rev-parse", "refs/heads/develop"]),
        develop_tip
    );
    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(temp_archive_entries(&env), 0);
}

#[tokio::test]
async fn archive_session_rejects_dirty_main_without_stashing() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;

    std::fs::write(repo.join("README.md"), "dirty main\n").expect("dirty main");
    let err = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect_err("主工作区 dirty 必须报错");
    assert!(err.to_string().contains("uncommitted changes"), "err={err}");
    assert_eq!(
        std::fs::read_to_string(repo.join("README.md")).expect("readme"),
        "dirty main\n",
        "不得自动 stash 或回滚主工作区改动"
    );
    assert!(!session_archived(&env.state, &session.id).await);
    assert!(worktree_dir(&session).is_dir());
}

#[tokio::test]
async fn archive_session_conflict_keeps_worktree_and_session() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "冲突").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("README.md"), "branch change\n").expect("write branch");

    std::fs::write(repo.join("README.md"), "main change\n").expect("write main");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-m", "main change"]);

    let outcome = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("conflict 不是错误");
    match outcome {
        ArchiveOutcome::Conflict { paths, .. } => {
            assert!(paths.iter().any(|p| p == "README.md"), "paths={paths:?}");
        }
        other => panic!("期望 Conflict，实际 {other:?}"),
    }

    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    let status = GitIntegration::open(&repo)
        .expect("open main")
        .status_summary()
        .expect("status");
    assert_eq!(status.dirty_count, 0);
    assert!(!session_archived(&env.state, &session.id).await);
    assert!(worktree.is_dir(), "冲突时 worktree 必须保留");
    assert!(!git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
}

#[tokio::test]
async fn archived_session_is_read_only() {
    let env = test_env();
    let (project_id, _repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;
    archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("archive");

    let err = send_message(&env.state, session.id.clone(), "hi".into(), None, None)
        .await
        .expect_err("已归档会话只读");
    assert!(
        err.to_string()
            .contains("session is archived and read-only"),
        "err={err}"
    );
}

#[tokio::test]
async fn archive_legacy_session_marks_archived_only() {
    let env = test_env();
    let (project_id, _repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "旧会话").await;
    {
        let db = env.state.db.lock().await;
        db.set_session_git_binding(&session.id, None, None, None, None)
            .expect("clear binding");
    }

    let outcome = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("archive legacy");
    assert!(
        matches!(outcome, ArchiveOutcome::Legacy { archived: true }),
        "{outcome:?}"
    );
    assert!(session_archived(&env.state, &session.id).await);
}

#[tokio::test]
async fn delete_session_guards_uncommitted_worktree_changes() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("dirty.txt"), "dirty\n").expect("write dirty");

    let risk = session_delete_risk(&env.state, &session.id)
        .await
        .expect("risk");
    assert!(risk.has_worktree);
    assert!(risk.dirty_files.iter().any(|p| p.contains("dirty.txt")));
    assert_eq!(risk.unmerged_commits, 0);

    let err = delete_session(&env.state, session.id.clone(), false)
        .await
        .expect_err("有未提交改动且未确认必须拒绝");
    assert!(matches!(err, AppError::InvalidInput(_)), "err={err}");
    assert!(
        err.to_string().contains("confirmation required"),
        "err={err}"
    );
    assert!(worktree.is_dir(), "拒绝时不得删除 worktree");
    assert!(!git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
    assert!(!session_archived(&env.state, &session.id).await);
    {
        let db = env.state.db.lock().await;
        assert!(
            db.get_session(&session.id).expect("get").is_some(),
            "会话仍存在"
        );
    }

    delete_session(&env.state, session.id.clone(), true)
        .await
        .expect("force delete");
    assert!(!worktree.exists(), "worktree 应被删除");
    assert!(git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
    {
        let db = env.state.db.lock().await;
        assert!(db.get_session(&session.id).expect("get").is_none());
    }
}

#[tokio::test]
async fn delete_session_guards_unmerged_commits() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("work.txt"), "work\n").expect("write work");
    GitIntegration::open(&worktree)
        .expect("open worktree")
        .commit_all("work")
        .expect("commit worktree");

    let risk = session_delete_risk(&env.state, &session.id)
        .await
        .expect("risk");
    assert!(risk.dirty_files.is_empty());
    assert_eq!(risk.unmerged_commits, 1);

    let err = delete_session(&env.state, session.id.clone(), false)
        .await
        .expect_err("有未合并提交未确认必须拒绝");
    assert!(
        err.to_string().contains("confirmation required"),
        "err={err}"
    );
    assert!(worktree.is_dir());
    assert!(!git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());

    delete_session(&env.state, session.id.clone(), true)
        .await
        .expect("force delete");
    assert!(!worktree.exists());
    assert!(git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
}

#[tokio::test]
async fn delete_session_clean_session_needs_no_confirmation() {
    let env = test_env();
    let (project_id, _repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "干净会话").await;
    let worktree = worktree_dir(&session);

    let risk = session_delete_risk(&env.state, &session.id)
        .await
        .expect("risk");
    assert!(risk.has_worktree);
    assert!(risk.dirty_files.is_empty());
    assert_eq!(risk.unmerged_commits, 0);

    delete_session(&env.state, session.id.clone(), false)
        .await
        .expect("clean delete");
    assert!(!worktree.exists());
    {
        let db = env.state.db.lock().await;
        assert!(db.get_session(&session.id).expect("get").is_none());
    }
}

#[tokio::test]
async fn create_session_with_anchor_uses_anchor_branch_tip() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let main_tip = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "-b", "develop"]);
    std::fs::write(repo.join("develop.txt"), "develop\n").expect("write develop");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-m", "develop work"]);
    let develop_tip = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "main"]);

    let session = create_session(
        &env.state,
        "锚点会话".into(),
        "test-model".into(),
        "test".into(),
        None,
        None,
        Some(project_id.clone()),
        Some("develop".into()),
    )
    .await
    .expect("create with anchor");
    assert_eq!(session.base_branch.as_deref(), Some("develop"));
    assert_eq!(session.base_commit.as_deref(), Some(develop_tip.as_str()));
    let worktree = worktree_dir(&session);
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), develop_tip);
    assert!(worktree.join("develop.txt").is_file());
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), main_tip);
    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");

    let child = {
        let db = env.state.db.lock().await;
        db.create_subagent_session(
            &session.id,
            "explorer",
            "子会话",
            "test-model",
            "test",
            None,
        )
        .expect("child")
    };
    assert_eq!(child.base_branch.as_deref(), Some("develop"));
    assert_eq!(child.base_commit.as_deref(), Some(develop_tip.as_str()));
}

#[tokio::test]
async fn create_session_rejects_invalid_anchor_without_leftovers() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let main_tip = git(&repo, &["rev-parse", "HEAD"]);

    let err = create_session(
        &env.state,
        "坏锚点".into(),
        "test-model".into(),
        "test".into(),
        None,
        None,
        Some(project_id.clone()),
        Some("missing".into()),
    )
    .await
    .expect_err("missing anchor");
    assert!(err.to_string().contains("does not exist"), "err={err}");

    let err = create_session(
        &env.state,
        "坏锚点".into(),
        "test-model".into(),
        "test".into(),
        None,
        None,
        Some(project_id.clone()),
        Some("ai/other".into()),
    )
    .await
    .expect_err("ai anchor");
    assert!(err.to_string().contains("ai/"), "err={err}");

    let sessions = agent_api::session::list_sessions(&env.state, Some(true), None)
        .await
        .expect("list");
    assert!(sessions.is_empty());
    let branches = git(&repo, &["branch", "--list", "ai/*"]);
    assert!(branches.is_empty(), "branches={branches}");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), main_tip);
    let worktrees = env.root.join("data").join("worktrees");
    assert!(!worktrees.exists() || std::fs::read_dir(worktrees).unwrap().next().is_none());
}

#[tokio::test]
async fn child_archive_leaves_parent_worktree_and_branch_intact() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let parent = new_session(&env.state, &project_id, "parent").await;
    let worktree = worktree_dir(&parent);
    let branch = parent.branch.clone().expect("branch");
    let main_head = git(&repo, &["rev-parse", "HEAD"]);
    std::fs::write(worktree.join("feature.txt"), "hello\n").expect("write feature");
    let child = {
        let db = env.state.db.lock().await;
        db.create_subagent_session(&parent.id, "explorer", "child", "test-model", "test", None)
            .expect("child")
    };

    let outcome = archive_session(&env.state, child.id.clone(), None)
        .await
        .expect("archive child");
    assert!(
        matches!(outcome, ArchiveOutcome::Legacy { archived: true }),
        "{outcome:?}"
    );
    assert!(session_archived(&env.state, &child.id).await);
    assert!(worktree.is_dir(), "parent worktree must remain");
    assert!(
        worktree.join("feature.txt").is_file(),
        "parent worktree changes must remain"
    );
    assert!(
        !git(&repo, &["branch", "--list", &branch]).is_empty(),
        "parent branch must remain"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD"]),
        main_head,
        "child archive must not merge parent worktree into main"
    );
    assert!(
        env.sink.events().is_empty(),
        "child archive must not emit branch_merged"
    );
    let parent_after = {
        let db = env.state.db.lock().await;
        db.get_session(&parent.id)
            .expect("get parent")
            .expect("parent exists")
    };
    assert_eq!(parent_after.branch.as_deref(), Some(branch.as_str()));
    assert_eq!(
        parent_after.worktree_path.as_deref(),
        Some(worktree.to_str().expect("utf8 worktree"))
    );
}

#[tokio::test]
async fn child_delete_risk_and_delete_leave_parent_worktree_and_branch_intact() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let parent = new_session(&env.state, &project_id, "parent").await;
    let worktree = worktree_dir(&parent);
    let branch = parent.branch.clone().expect("branch");
    std::fs::write(worktree.join("dirty.txt"), "dirty\n").expect("write dirty");
    let child = {
        let db = env.state.db.lock().await;
        db.create_subagent_session(&parent.id, "explorer", "child", "test-model", "test", None)
            .expect("child")
    };

    let risk = session_delete_risk(&env.state, &child.id)
        .await
        .expect("risk");
    assert!(!risk.has_worktree, "child must not expose parent worktree");
    assert!(
        risk.dirty_files.is_empty(),
        "child must not expose parent dirty files: {:?}",
        risk.dirty_files
    );
    assert_eq!(risk.unmerged_commits, 0);

    delete_session(&env.state, child.id.clone(), false)
        .await
        .expect("delete child without force");
    assert!(worktree.is_dir(), "parent worktree must remain");
    assert!(
        worktree.join("dirty.txt").is_file(),
        "parent dirty file must remain"
    );
    assert!(
        !git(&repo, &["branch", "--list", &branch]).is_empty(),
        "parent branch must remain"
    );
    let parent_after = {
        let db = env.state.db.lock().await;
        db.get_session(&parent.id)
            .expect("get parent")
            .expect("parent exists")
    };
    assert_eq!(parent_after.branch.as_deref(), Some(branch.as_str()));
    assert_eq!(
        parent_after.worktree_path.as_deref(),
        Some(worktree.to_str().expect("utf8 worktree"))
    );
    {
        let db = env.state.db.lock().await;
        assert!(db.get_session(&child.id).expect("get child").is_none());
    }
}
