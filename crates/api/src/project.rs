use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};
use uuid::Uuid;

use agent_core::db::models::{Project, Session as DbSession};
use agent_core::error::{AppError, Result};
use agent_features::workspace::git::{
    AnchorBranchList, BranchInfo, CommitInfo, GitFileChange, GitIntegration, GitStatusInfo,
};
use agent_features::workspace::tree::{
    self, ProjectFileContent, ProjectFileMatch, ProjectFilePair, ProjectTreeNode,
};

use crate::state::AppState;

pub async fn list_projects(state: &AppState) -> Result<Vec<Project>> {
    let db = state.db.lock().await;
    db.list_projects()
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFileInfo {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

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

pub async fn delete_project(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.delete_project(&id)
}

pub async fn get_project_sessions(
    state: &AppState,
    project_id: String,
) -> Result<Vec<crate::session::SessionSummary>> {
    let db = state.db.lock().await;
    Ok(db
        .get_sessions_by_project(&project_id)?
        .iter()
        .filter(|s| s.kind != "subagent")
        .map(crate::session::SessionSummary::from)
        .collect())
}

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

async fn open_project_git(state: &AppState, project_id: &str) -> Result<GitIntegration> {
    let db = state.db.lock().await;
    let project = db
        .get_project(project_id)?
        .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
    drop(db);
    GitIntegration::open(Path::new(&project.path))
}

pub async fn get_project_changes(
    state: &AppState,
    project_id: String,
) -> Result<Vec<GitFileChange>> {
    let git = open_project_git(state, &project_id).await?;
    git.changes()
}

pub async fn get_project_diff(
    state: &AppState,
    project_id: String,
    path: String,
) -> Result<String> {
    validate_relative_path(&path)?;
    let git = open_project_git(state, &project_id).await?;
    git.diff_vs_head(Some(&path))
}

async fn project_root(state: &AppState, project_id: &str) -> Result<std::path::PathBuf> {
    let db = state.db.lock().await;
    let project = db
        .get_project(project_id)?
        .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
    Ok(std::path::PathBuf::from(&project.path))
}

pub async fn get_project_tree(
    state: &AppState,
    project_id: String,
    max_depth: Option<u32>,
) -> Result<Vec<ProjectTreeNode>> {
    let root = project_root(state, &project_id).await?;
    tree::build_tree(&root, max_depth)
}

pub async fn search_project_files(
    state: &AppState,
    project_id: String,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ProjectFileMatch>> {
    let root = project_root(state, &project_id).await?;
    tree::search_files(&root, &query, limit)
}

pub async fn read_project_file(
    state: &AppState,
    project_id: String,
    path: String,
) -> Result<ProjectFileContent> {
    validate_project_relative_path(&path)?;
    let root = project_root(state, &project_id).await?;
    tree::read_file(&root, &path)
}

pub async fn get_project_file_pair(
    state: &AppState,
    project_id: String,
    path: String,
) -> Result<ProjectFilePair> {
    validate_project_relative_path(&path)?;
    let root = project_root(state, &project_id).await?;
    tree::read_file_pair(&root, &path)
}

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

pub async fn project_git_status(state: &AppState, project_id: &str) -> Result<GitStatusInfo> {
    let git = open_project_git(state, project_id).await?;
    if !git.is_repo() {
        return Ok(GitStatusInfo::default());
    }
    git.status_summary()
}

pub async fn init_project_git(state: &AppState, project_id: &str) -> Result<GitStatusInfo> {
    let root = project_root(state, project_id).await?;
    GitIntegration::init_repo(&root, "chore: initial commit")?;
    project_git_status(state, project_id).await
}

pub async fn project_git_branches(state: &AppState, project_id: &str) -> Result<Vec<BranchInfo>> {
    let git = open_project_git(state, project_id).await?;
    git.list_branches()
}

pub async fn project_git_log(
    state: &AppState,
    project_id: &str,
    limit: Option<usize>,
) -> Result<Vec<CommitInfo>> {
    let git = open_project_git(state, project_id).await?;
    git.log(limit.unwrap_or(50))
}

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

pub async fn project_git_create_branch(
    state: &AppState,
    project_id: &str,
    name: String,
) -> Result<()> {
    let git = open_project_git(state, project_id).await?;
    git.create_branch(&name)
}

pub async fn project_git_switch_branch(
    state: &AppState,
    project_id: &str,
    name: String,
) -> Result<()> {
    let git = open_project_git(state, project_id).await?;
    if git.is_dirty()? && git.current_branch()?.as_deref() != Some(name.as_str()) {
        return Err(AppError::Workspace(
            "working tree has uncommitted changes; commit or stash them manually first".to_string(),
        ));
    }
    git.switch_branch(&name)
}

pub async fn project_git_delete_branch(
    state: &AppState,
    project_id: &str,
    name: String,
) -> Result<()> {
    let git = open_project_git(state, project_id).await?;
    git.delete_branch(&name)
}

pub async fn project_git_pull(state: &AppState, project_id: &str) -> Result<String> {
    let git = open_project_git(state, project_id).await?;
    git.pull()
}

pub async fn project_git_push(state: &AppState, project_id: &str) -> Result<String> {
    let git = open_project_git(state, project_id).await?;
    git.push()
}

pub async fn project_git_anchor_branches(
    state: &AppState,
    project_id: &str,
) -> Result<AnchorBranchList> {
    let git = open_project_git(state, project_id).await?;
    git.list_anchor_branches()
}

pub async fn project_git_fetch(state: &AppState, project_id: &str) -> Result<String> {
    let git = open_project_git(state, project_id).await?;
    git.fetch_all_prune()
}

pub async fn project_git_create_branch_from_remote(
    state: &AppState,
    project_id: &str,
    remote: String,
    branch: String,
) -> Result<()> {
    let git = open_project_git(state, project_id).await?;
    git.create_branch_from_remote(&remote, &branch)
}

pub async fn project_git_fast_forward(
    state: &AppState,
    project_id: &str,
    local_branch: String,
) -> Result<String> {
    let git = open_project_git(state, project_id).await?;
    git.fast_forward_branch(&local_branch)
}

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

pub(crate) fn worktree_parts(
    worktree_path: Option<&str>,
    base_commit: Option<&str>,
) -> Result<(Vec<String>, usize, bool)> {
    let Some(worktree) = worktree_path else {
        return Ok((Vec::new(), 0, false));
    };
    let path = Path::new(worktree);
    if !path.is_dir() {
        return Ok((Vec::new(), 0, false));
    }
    let git = GitIntegration::open(path)?;
    let dirty_files = git.dirty_files()?;
    let unmerged_commits = match base_commit {
        Some(base) if !base.is_empty() => count_unmerged_commits(path, base),
        _ => 0,
    };
    Ok((dirty_files, unmerged_commits, true))
}

pub(crate) fn session_worktree_parts(session: &DbSession) -> Result<(Vec<String>, usize, bool)> {
    worktree_parts(
        session.worktree_path.as_deref(),
        session.base_commit.as_deref(),
    )
}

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
        assert!(agent_features::workspace::tree::read_file(dir.path(), "../outside.txt").is_err());
    }
}
