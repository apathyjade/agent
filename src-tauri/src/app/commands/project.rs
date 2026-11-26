//! 项目（工作区）IPC 命令。
//!
//! 项目只是一条「名字 + 路径」记录，用于把会话分组、给 planner 提供工作
//! 目录。运行时绑定属于另一套机制，见 `project_env.rs`。

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};
use tauri::State;
use uuid::Uuid;

use crate::core::db::models::{Project, Session as DbSession};
use crate::core::error::{AppError, Result};
use crate::app::state::AppState;
use crate::features::workspace::git::{GitFileChange, GitIntegration};
use crate::features::workspace::tree::{
    self, ProjectFileContent, ProjectFileMatch, ProjectFilePair, ProjectTreeNode,
};

/// 列出全部项目。
#[tauri::command]
pub async fn list_projects(state: State<'_, AppState>) -> Result<Vec<Project>> {
    let db = state.db.lock().await;
    db.list_projects()
}

/// 新建项目。`path` 不做存在性校验，允许先登记后创建目录。
#[tauri::command]
pub async fn create_project(
    state: State<'_, AppState>,
    name: String,
    path: String,
) -> Result<Project> {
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
#[tauri::command]
pub async fn list_project_files(
    state: State<'_, AppState>,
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
#[tauri::command]
pub async fn delete_project(state: State<'_, AppState>, id: String) -> Result<()> {
    let db = state.db.lock().await;
    // 先解除会话关联：把该项目的会话 `project_id` 置为 NULL。
    db.set_sessions_project_null(&id)?;
    db.delete_project(&id)
}

/// 列出某项目下的全部会话（含已归档）。
#[tauri::command]
pub async fn get_project_sessions(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<DbSession>> {
    let db = state.db.lock().await;
    db.get_sessions_by_project(&project_id)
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
async fn open_project_git(state: &State<'_, AppState>, project_id: &str) -> Result<GitIntegration> {
    let db = state.db.lock().await;
    let project = db
        .get_project(project_id)?
        .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
    drop(db);
    GitIntegration::open(Path::new(&project.path))
}

/// 列出项目相对 HEAD 有改动的文件；非 git 仓库返回空列表。
#[tauri::command]
pub async fn get_project_changes(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<GitFileChange>> {
    let git = open_project_git(&state, &project_id).await?;
    git.changes()
}

/// 输出项目单个文件相对 HEAD 的 diff；非 git 仓库返回占位文本。
#[tauri::command]
pub async fn get_project_diff(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<String> {
    validate_relative_path(&path)?;
    let git = open_project_git(&state, &project_id).await?;
    git.diff_vs_head(Some(&path))
}

/// 读取项目记录并返回项目根目录（与 `get_project_changes` 一致）。
async fn project_root(state: &State<'_, AppState>, project_id: &str) -> Result<std::path::PathBuf> {
    let db = state.db.lock().await;
    let project = db
        .get_project(project_id)?
        .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))?;
    Ok(std::path::PathBuf::from(&project.path))
}

/// 项目文件树（只读）。
#[tauri::command]
pub async fn get_project_tree(
    state: State<'_, AppState>,
    project_id: String,
    max_depth: Option<u32>,
) -> Result<Vec<ProjectTreeNode>> {
    let root = project_root(&state, &project_id).await?;
    tree::build_tree(&root, max_depth)
}

/// 按子串搜索项目文件（只读）。
#[tauri::command]
pub async fn search_project_files(
    state: State<'_, AppState>,
    project_id: String,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ProjectFileMatch>> {
    let root = project_root(&state, &project_id).await?;
    tree::search_files(&root, &query, limit)
}

/// 读取项目内单个文件的内容（只读，256KB 截断）。
#[tauri::command]
pub async fn read_project_file(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<ProjectFileContent> {
    validate_project_relative_path(&path)?;
    let root = project_root(&state, &project_id).await?;
    tree::read_file(&root, &path)
}

/// 读取项目单文件相对 HEAD 的旧/新全文对（只读），供前端 diff 组件使用。
#[tauri::command]
pub async fn get_project_file_pair(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<ProjectFilePair> {
    validate_project_relative_path(&path)?;
    let root = project_root(&state, &project_id).await?;
    tree::read_file_pair(&root, &path)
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
        let out = crate::features::workspace::tree::read_file(dir.path(), "inside.txt").unwrap();
        assert_eq!(out.content, "ok");
        assert!(!out.binary);
        assert!(!out.truncated);
        // 越界路径必须被拒绝。
        assert!(crate::features::workspace::tree::read_file(dir.path(), "../outside.txt").is_err());
    }
}
