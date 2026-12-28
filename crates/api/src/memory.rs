use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use agent_core::db::repository::Database;
use agent_core::error::{AppError, Result};
use agent_engine::tools::remember::MemoryWriter;
use agent_features::memory::{
    append_memory_entry, memory_file_path, read_memory_file, write_memory_file, MemoryConfig,
    MemoryService,
};

use crate::state::AppState;

pub(crate) const MEMORY_RECALL_TIMEOUT_SECS: u64 = 10;

pub struct StateMemoryWriter {
    pub config: Arc<Mutex<crate::config::AppConfig>>,
    pub memory: MemoryService,
}

#[async_trait::async_trait]
impl MemoryWriter for StateMemoryWriter {
    async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()> {
        let cfg = {
            let guard = self.config.lock().await;
            guard.memory.clone()
        };
        self.memory.remember(&cfg, content, workspace).await
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryFileScope {
    Project,
    Global,
}

#[derive(Clone, Debug, Serialize)]
pub struct MemoryFilesView {
    pub global_path: String,
    pub global_content: String,
    pub project_path: Option<String>,
    pub project_content: Option<String>,
}

pub fn export_legacy_memories(db: &Database, global_config_dir: &Path) -> Result<bool> {
    if db.get_setting("legacy_memory_exported")?.as_deref() == Some("1") {
        return Ok(false);
    }
    let contents = db.legacy_memory_contents()?;
    let path = memory_file_path(global_config_dir);
    for content in &contents {
        append_memory_entry(&path, content)?;
    }
    db.set_setting("legacy_memory_exported", "1")?;
    Ok(!contents.is_empty())
}

pub async fn get_memory_config(state: &AppState) -> MemoryConfig {
    let guard = state.config.lock().await;
    guard.memory.clone()
}

pub async fn update_memory_config(state: &AppState, config: MemoryConfig) -> Result<MemoryConfig> {
    config.validate()?;
    let mut guard = state.config.lock().await;
    let previous = std::mem::replace(&mut guard.memory, config);
    if let Err(error) = guard.save() {
        guard.memory = previous;
        return Err(error);
    }
    Ok(guard.memory.clone())
}

pub async fn resolve_memory_workspace(
    state: &AppState,
    workspace: Option<String>,
) -> Option<PathBuf> {
    if let Some(path) = workspace {
        let candidate = PathBuf::from(path);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    let setting = {
        let db = state.db.lock().await;
        db.get_setting("default_workspace").ok().flatten()
    };
    setting
        .map(PathBuf::from)
        .filter(|candidate| candidate.is_dir())
}

pub async fn read_memory_files(
    state: &AppState,
    workspace: Option<String>,
) -> Result<MemoryFilesView> {
    let global_path = memory_file_path(state.memory.global_config_dir());
    let global_content = read_memory_file(&global_path)?;
    let workspace = resolve_memory_workspace(state, workspace).await;
    let (project_path, project_content) = match workspace {
        Some(ws) => {
            let path = memory_file_path(&ws);
            let content = read_memory_file(&path)?;
            (Some(path.to_string_lossy().into_owned()), Some(content))
        }
        None => (None, None),
    };
    Ok(MemoryFilesView {
        global_path: global_path.to_string_lossy().into_owned(),
        global_content,
        project_path,
        project_content,
    })
}

pub async fn write_memory_file_for_scope(
    state: &AppState,
    scope: MemoryFileScope,
    workspace: Option<String>,
    content: String,
) -> Result<String> {
    let path = match scope {
        MemoryFileScope::Global => memory_file_path(state.memory.global_config_dir()),
        MemoryFileScope::Project => {
            let workspace = resolve_memory_workspace(state, workspace)
                .await
                .ok_or_else(|| {
                    AppError::InvalidInput(
                        "project memory requires a workspace directory".to_string(),
                    )
                })?;
            memory_file_path(&workspace)
        }
    };
    write_memory_file(&path, &content)?;
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_legacy_memories_is_idempotent() {
        let db = Database::new_test().expect("in-memory db");
        db.insert_legacy_memory_for_test("old fact")
            .expect("insert");
        let dir = tempfile::tempdir().expect("tempdir");

        assert!(export_legacy_memories(&db, dir.path()).expect("first export"));
        let path = memory_file_path(dir.path());
        let first = read_memory_file(&path).expect("read memory file");
        assert!(first.contains("- old fact"), "首次导出应写入条目: {first}");

        assert!(!export_legacy_memories(&db, dir.path()).expect("second export"));
        let second = read_memory_file(&path).expect("read memory file");
        assert_eq!(first, second, "第二次导出不得重复写入");
        assert_eq!(
            db.get_setting("legacy_memory_exported")
                .expect("read setting")
                .as_deref(),
            Some("1")
        );
    }
}
