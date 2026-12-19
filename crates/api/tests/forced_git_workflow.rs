//! 强制 Git 工作流（任务 3–7）：会话强制绑定项目并建立独立 worktree，
//! 归档时合并回基线分支，删除时按风险强制确认。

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
    unarchive_session, ArchiveOutcome,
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

/// 执行 git CLI 命令并返回 stdout（测试夹具，失败直接 panic）。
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

/// 初始化带首次提交的 main 仓库（配置仓库局部身份）。
fn init_repo(dir: &Path) {
    std::fs::create_dir_all(dir).expect("create repo dir");
    git(dir, &["init", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    std::fs::write(dir.join("README.md"), "init\n").expect("write readme");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "init"]);
}

/// 建一个带 git 初始化的项目，返回项目 id 与仓库根目录。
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
    )
    .await
    .expect("create session")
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

// ── 任务 4：创建会话强制绑定项目 ────────────────────────────────────────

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

// ── 任务 5：项目 Git 接口与会话 Git 状态 ───────────────────────────────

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

    // 先 git init + 配置局部身份（未提交），模拟用户已配置 git 的环境。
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

    // 幂等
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

    // 脏工作区禁止切换分支（不自动 stash）。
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

// ── 任务 6：归档并合并 ─────────────────────────────────────────────────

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

    // 主分支前进、文件出现、工作区干净。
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
    // worktree 提交信息保留在历史中。
    assert!(git(&repo, &["log", "--format=%s"]).contains("feat: add feature"));

    // worktree 与分支清理干净，会话归档。
    assert!(!worktree.exists(), "worktree 应被移除");
    let branches = git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]);
    assert!(branches.is_empty(), "会话分支应被删除: {branches}");
    assert!(session_archived(&env.state, &session.id).await);

    // 发出 branch_merged 事件。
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
async fn archive_session_rejects_when_main_not_on_base_branch() {
    let env = test_env();
    let (project_id, repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;
    let worktree = worktree_dir(&session);
    std::fs::write(worktree.join("a.txt"), "a\n").expect("write a");

    git(&repo, &["checkout", "-b", "other"]);
    let err = archive_session(&env.state, session.id.clone(), None)
        .await
        .expect_err("主工作区不在基线分支必须报错");
    assert!(err.to_string().contains("not on base branch"), "err={err}");
    assert!(!session_archived(&env.state, &session.id).await);
    assert!(worktree.is_dir());
    assert!(!git(&repo, &["branch", "--list", &format!("ai/{}", session.id)]).is_empty());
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

    // 主分支同文件提交冲突改动。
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

    // 主工作区已回滚且干净、停在原分支。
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
async fn archived_session_is_read_only_and_unarchive_always_fails() {
    let env = test_env();
    let (project_id, _repo) = project_with_repo(&env, "repo").await;
    let session = new_session(&env.state, &project_id, "会话").await;
    archive_session(&env.state, session.id.clone(), None)
        .await
        .expect("archive");

    let err = unarchive_session(&env.state, session.id.clone())
        .await
        .expect_err("归档是终态");
    assert!(err.to_string().contains("read-only"), "err={err}");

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

// ── 任务 7：删除 / 放弃强确认守卫 ─────────────────────────────────────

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
