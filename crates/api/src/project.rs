//! 项目（工作区）的纯 Rust 实现。
//!
//! 项目只是一条「名字 + 路径」记录，用于把会话分组、给 planner 提供工作
//! 目录。运行时绑定属于另一套机制，见 `project_env`。

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};
use uuid::Uuid;

use agent_core::db::models::{Project, Session as DbSession};
use agent_core::error::{AppError, Result};
use agent_features::workspace::git::{
    BranchInfo, CommitInfo, GitFileChange, GitIntegration, GitStatusInfo,
};
use agent_features::workspace::tree::{
    self, ProjectFileContent, ProjectFileMatch, ProjectFilePair, ProjectTreeNode,
};

use crate::state::AppState;

/// 列出全部项目。
pub async fn list_projects(state: &AppState) -> Result<Vec<Project>> {
    let db = state.db.lock().await;
    db.list_projects()
}

/// 新建项目。`path` 不做存在性校验，允许先登记后创建目录。
pub async fn create_project(state: &AppState, name: String, path: String) -> Result<Project> {
    let now = Utc::now().to_rfc3339();
    let project = Project {
        id: Uuid::new_v4().to_string(),
        name,
        path,
        created_at: now.clone(),
        updated_at: now,
    };

    let db = state.db.lock().await;
    db.create_project(&project)?;

    Ok(project)
}

/// 项目目录文件：名字、相对路径、是否目录、大小。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFileInfo {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

/// 列出项目目录文件（深度 3，最多 200 条，目录排在前）。
pub async fn list_project_files(
    state: &AppState,
    project_id: String,
) -> Result<Vec<ProjectFileInfo>> {
    let db = state.db.lock().await;
    let project = db
        .get_project(&project_id)?
        .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;

    let root = std::path::PathBuf::from(&project.path);
    let mut out: Vec<ProjectFileInfo> = Vec::new();
    let mut queue: Vec<(std::path::PathBuf, u32)> = vec![(root, 0)];
    while let Some((dir, depth)) = queue.pop() {
        if out.len() >= 200 {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if out.len() >= 200 {
                break;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" {
                continue;
            }
            let is_dir = entry.metadata().map(|m| m.is_dir()).unwrap_or(false);
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(ProjectFileInfo {
                name: name.clone(),
                path: entry.path().to_string_lossy().to_string(),
                is_dir,
                size,
            });
            if is_dir && depth < 3 {
                queue.push((entry.path(), depth + 1));
            }
        }
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

/// 删除项目。
///
/// 属于该项目的会话不会被删除，只会把 `project_id` 置空（解除关联）。
pub async fn delete_project(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    // 先解除会话关联：把该项目的会话 `project_id` 置为 NULL。
    db.set_sessions_project_null(&id)?;
    db.delete_project(&id)
}

/// 列出某项目下的全部会话（含已归档），不含子代理子会话。
pub async fn get_project_sessions(state: &AppState, project_id: String) -> Result<Vec<DbSession>> {
    let db = state.db.lock().await;
    Ok(db
        .get_sessions_by_project(&project_id)?
        .into_iter()
        .filter(|s| s.kind != "subagent")
        .collect())
}

/// 校验前端传入的相对路径，禁止 `..` 越界。
fn validate_relative_path(path: &str) -> Result<()> {
    if Path::new(path)
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(AppError::InvalidInput(format!(
            "Path must not contain '..': {path}"
        )));
    }
    Ok(())
}

/// 读取项目路径并打开 git 集成。
async fn open_project_git(state: &AppState, project_id: &str) -> Result<GitIntegration> {
    let db = state.db.lock().await;
    let project = db
        .get_project(project_id)?
        .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
    drop(db);
    GitIntegration::open(Path::new(&project.path))
}

/// 列出项目相对 HEAD 有改动的文件；非 git 仓库返回空列表。
pub async fn get_project_changes(
    state: &AppState,
    project_id: String,
) -> Result<Vec<GitFileChange>> {
    let git = open_project_git(state, &project_id).await?;
    git.changes()
}

/// 输出项目单个文件相对 HEAD 的 diff；非 git 仓库返回占位文本。
pub async fn get_project_diff(
    state: &AppState,
    project_id: String,
    path: String,
) -> Result<String> {
    validate_relative_path(&path)?;
    let git = open_project_git(state, &project_id).await?;
    git.diff_vs_head(Some(&path))
}

/// 读取项目记录并返回项目根目录（与 `get_project_changes` 一致）。
async fn project_root(state: &AppState, project_id: &str) -> Result<std::path::PathBuf> {
    let db = state.db.lock().await;
    let project = db
        .get_project(project_id)?
        .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
    Ok(std::path::PathBuf::from(&project.path))
}

/// 项目文件树（只读）。
pub async fn get_project_tree(
    state: &AppState,
    project_id: String,
    max_depth: Option<u32>,
) -> Result<Vec<ProjectTreeNode>> {
    let root = project_root(state, &project_id).await?;
    tree::build_tree(&root, max_depth)
}

/// 按子串搜索项目文件（只读）。
pub async fn search_project_files(
    state: &AppState,
    project_id: String,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ProjectFileMatch>> {
    let root = project_root(state, &project_id).await?;
    tree::search_files(&root, &query, limit)
}

/// 读取项目内单个文件的内容（只读，256KB 截断）。
pub async fn read_project_file(
    state: &AppState,
    project_id: String,
    path: String,
) -> Result<ProjectFileContent> {
    validate_project_relative_path(&path)?;
    let root = project_root(state, &project_id).await?;
    tree::read_file(&root, &path)
}

/// 读取项目单文件相对 HEAD 的旧/新全文对（只读），供前端 diff 组件使用。
pub async fn get_project_file_pair(
    state: &AppState,
    project_id: String,
    path: String,
) -> Result<ProjectFilePair> {
    validate_project_relative_path(&path)?;
    let root = project_root(state, &project_id).await?;
    tree::read_file_pair(&root, &path)
}

/// 会话当前 Git 状态（分支绑定、基线、worktree 改动与归档标记）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionGitStatus {
    pub branch: Option<String>,
    pub base_branch: Option<String>,
    pub base_commit: Option<String>,
    pub worktree_path: Option<String>,
    pub dirty_files: Vec<String>,
    pub unmerged_commits: usize,
    pub archived: bool,
}

/// 查询项目 Git 概览；未初始化仓库返回 `initialized = false`。
pub async fn project_git_status(state: &AppState, project_id: &str) -> Result<GitStatusInfo> {
    let git = open_project_git(state, project_id).await?;
    if !git.is_repo() {
        return Ok(GitStatusInfo::default());
    }
    git.status_summary()
}

/// 初始化项目 Git 仓库并提交现有文件；已初始化时幂等返回当前状态。
pub async fn init_project_git(state: &AppState, project_id: &str) -> Result<GitStatusInfo> {
    let root = project_root(state, project_id).await?;
    GitIntegration::init_repo(&root, "chore: initial commit")?;
    project_git_status(state, project_id).await
}

/// 列出项目本地与远端分支。
pub async fn project_git_branches(
    state: &AppState,
    project_id: &str,
) -> Result<Vec<BranchInfo>> {
    let git = open_project_git(state, project_id).await?;
    git.list_branches()
}

/// 读取项目最近若干条提交记录。
pub async fn project_git_log(
    state: &AppState,
    project_id: &str,
    limit: Option<usize>,
) -> Result<Vec<CommitInfo>> {
    let git = open_project_git(state, project_id).await?;
    git.log(limit.unwrap_or(50))
}

/// 提交项目工作区全部改动；空提交信息直接拒绝。
pub async fn project_git_commit(
    state: &AppState,
    project_id: &str,
    message: String,
) -> Result<Option<String>> {
    if message.trim().is_empty() {
        return Err(AppError::InvalidInput(
            "commit message must not be empty".to_string(),
        ));
    }
    let git = open_project_git(state, project_id).await?;
    git.commit_all(&message)
}

/// 在项目仓库创建分支。
pub async fn project_git_create_branch(
    state: &AppState,
    project_id: &str,
    name: String,
) -> Result<()> {
    let git = open_project_git(state, project_id).await?;
    git.create_branch(&name)
}

/// 切换项目工作区分支；工作区有未提交改动且目标分支不同时拒绝（不自动 stash）。
pub async fn project_git_switch_branch(
    state: &AppState,
    project_id: &str,
    name: String,
) -> Result<()> {
    let git = open_project_git(state, project_id).await?;
    if git.is_dirty()? && git.current_branch()?.as_deref() != Some(name.as_str()) {
        return Err(AppError::Workspace(
            "working tree has uncommitted changes; commit or stash them manually first"
                .to_string(),
        ));
    }
    git.switch_branch(&name)
}

/// 删除项目仓库分支。
pub async fn project_git_delete_branch(
    state: &AppState,
    project_id: &str,
    name: String,
) -> Result<()> {
    let git = open_project_git(state, project_id).await?;
    git.delete_branch(&name)
}

/// 仅快进拉取远端更新。
pub async fn project_git_pull(state: &AppState, project_id: &str) -> Result<String> {
    let git = open_project_git(state, project_id).await?;
    git.pull()
}

/// 推送当前分支；只应由用户显式点击触发，API 不做自动调用。
pub async fn project_git_push(state: &AppState, project_id: &str) -> Result<String> {
    let git = open_project_git(state, project_id).await?;
    git.push()
}

/// 统计 worktree 相对基线新增的提交数；无法解析时按 0 计。
fn count_unmerged_commits(worktree: &Path, base_commit: &str) -> usize {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["rev-list", "--count", &format!("{base_commit}..HEAD")])
        .output();
    match output {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<usize>()
            .unwrap_or(0),
        _ => 0,
    }
}

/// 读取会话 worktree 的脏文件列表、未合并提交数以及是否存在 worktree 目录。
///
/// 无 worktree 字段或目录不存在时返回空列表、0 与 `false`。
pub(crate) fn session_worktree_parts(
    session: &DbSession,
) -> Result<(Vec<String>, usize, bool)> {
    let Some(worktree) = session.worktree_path.as_deref() else {
        return Ok((Vec::new(), 0, false));
    };
    let path = Path::new(worktree);
    if !path.is_dir() {
        return Ok((Vec::new(), 0, false));
    }
    let git = GitIntegration::open(path)?;
    let dirty_files = git.dirty_files()?;
    let unmerged_commits = match session.base_commit.as_deref() {
        Some(base) if !base.is_empty() => count_unmerged_commits(path, base),
        _ => 0,
    };
    Ok((dirty_files, unmerged_commits, true))
}

/// 读取会话的 Git 状态：分支绑定、worktree 未提交改动与未合并提交数。
pub async fn session_git_status(state: &AppState, session_id: &str) -> Result<SessionGitStatus> {
    let session = {
        let db = state.db.lock().await;
        db.get_session(session_id)?
            .ok_or_else(|| AppError::NotFound(format!("Session not found: {session_id}")))?
    };
    let (dirty_files, unmerged_commits, _) = session_worktree_parts(&session)?;
    Ok(SessionGitStatus {
        branch: session.branch.clone(),
        base_branch: session.base_branch.clone(),
        base_commit: session.base_commit.clone(),
        worktree_path: session.worktree_path.clone(),
        dirty_files,
        unmerged_commits,
        archived: session.archived,
    })
}

/// 校验项目内文件相对路径：拒绝绝对路径与 `..` 段。
fn validate_project_relative_path(path: &str) -> Result<()> {
    let has_root = Path::new(path)
        .components()
        .any(|c| matches!(c, Component::RootDir | Component::Prefix(_)));
    if Path::new(path).is_absolute() || has_root {
        return Err(AppError::InvalidInput(format!(
            "Path must be relative: {path}"
        )));
    }
    validate_relative_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_relative_path_accepts_normal_path() {
        assert!(validate_relative_path("src/main.rs").is_ok());
        assert!(validate_relative_path("docs/../README.md").is_err());
    }

    #[test]
    fn test_validate_relative_path_rejects_parent_dir() {
        assert!(validate_relative_path("../secret").is_err());
        assert!(validate_relative_path("a/../../b").is_err());
        assert!(validate_relative_path("..").is_err());
    }

    #[test]
    fn test_validate_project_relative_path_rejects_absolute() {
        assert!(validate_project_relative_path("src/main.rs").is_ok());
        assert!(validate_project_relative_path("/etc/passwd").is_err());
        assert!(validate_project_relative_path("C:/Windows/win.ini").is_err());
        assert!(validate_project_relative_path("../escape").is_err());
    }

    #[test]
    fn test_read_project_file_stays_inside_root() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("inside.txt"), "ok").unwrap();
        let out = agent_features::workspace::tree::read_file(dir.path(), "inside.txt").unwrap();
        assert_eq!(out.content, "ok");
        assert!(!out.binary);
        assert!(!out.truncated);
        // 越界路径必须被拒绝。
        assert!(agent_features::workspace::tree::read_file(dir.path(), "../outside.txt").is_err());
    }
}
