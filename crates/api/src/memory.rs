//! 记忆域的纯 Rust 实现。
//!
//! 记忆是工作区/全局目录下的薄 Markdown 文件（`memory/MEMORY.md`），
//! 也可通过配置选择通用 MCP 桥 provider。`desktop` 与 `agent-server`
//! 都只做参数转发，不复制这里的逻辑。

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

/// 每轮记忆召回的硬超时（秒）；超时按「无记忆」降级，不阻塞回合。
pub(crate) const MEMORY_RECALL_TIMEOUT_SECS: u64 = 10;

/// 让 `remember` 工具经当前共享配置调用 [`MemoryService`] 的适配器。
pub struct StateMemoryWriter {
    /// 共享应用配置；每次写入时现取 `memory` 段，改配置立即生效。
    pub config: Arc<Mutex<crate::config::AppConfig>>,
    /// 共享记忆服务。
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

/// 记忆文件的作用域。
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryFileScope {
    /// 当前工作区级记忆文件。
    Project,
    /// 全局记忆文件。
    Global,
}

/// 读写记忆文件时返回的视图。
#[derive(Clone, Debug, Serialize)]
pub struct MemoryFilesView {
    /// 全局记忆文件路径。
    pub global_path: String,
    /// 全局记忆文件内容；不存在时为空串。
    pub global_content: String,
    /// 工作区记忆文件路径；无法解析工作区时为 `None`。
    pub project_path: Option<String>,
    /// 工作区记忆文件内容；无工作区时为 `None`。
    pub project_content: Option<String>,
}

/// 一次性把旧 SQLite `memories` 表导出到全局记忆文件。
///
/// 幂等：setting `legacy_memory_exported` 为 `"1"` 时直接跳过（返回 `false`）；
/// 首次运行无论有没有旧数据都会写入标记，避免重复检查。返回是否实际导出了内容。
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

/// 读取当前记忆配置。
pub async fn get_memory_config(state: &AppState) -> MemoryConfig {
    let guard = state.config.lock().await;
    guard.memory.clone()
}

/// 更新并持久化记忆配置。
///
/// 先校验新配置，再替换内存中的值并保存；保存失败时回滚旧值并返回错误。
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

/// 解析记忆文件使用的额外工作区路径。
///
/// 参数指向存在的目录时直接采用；否则回退到全局 `default_workspace`（若存在目录）；
/// 都没有则返回 `None`。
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

/// 读取全局与（可选）工作区记忆文件。
pub async fn read_memory_files(
    state: &AppState,
    workspace: Option<String>,
) -> Result<MemoryFilesView> {
    let global_path = memory_file_path(state.memory_service.global_config_dir());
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

/// 覆盖写指定作用域的记忆文件，返回实际写入路径。
///
/// `project` 作用域必须先解析出工作区，否则返回 `InvalidInput`。
pub async fn write_memory_file_for_scope(
    state: &AppState,
    scope: MemoryFileScope,
    workspace: Option<String>,
    content: String,
) -> Result<String> {
    let path = match scope {
        MemoryFileScope::Global => memory_file_path(state.memory_service.global_config_dir()),
        MemoryFileScope::Project => {
            let workspace = resolve_memory_workspace(state, workspace)
                .await
                .ok_or_else(|| {
                    AppError::InvalidInput("project memory requires a workspace directory".to_string())
                })?;
            memory_file_path(&workspace)
        }
    };
    write_memory_file(&path, &content)?;
    Ok(path.to_string_lossy().into_owned())
}

/// 新建一条记忆，返回落库后的完整记录（含生成的 id 与时间戳）。
///
/// 切换期过渡函数；Task 8 删除旧链路时移除。
pub async fn create_memory(
    state: &AppState,
    params: agent_features::memory::CreateMemoryParams,
) -> Result<agent_features::memory::MemoryInfo> {
    state.memory.create(params).await
}

/// 列出全部记忆（不分页），供管理界面展示。
pub async fn list_memories(state: &AppState) -> Result<Vec<agent_features::memory::MemoryInfo>> {
    state.memory.list().await
}

/// 按 id 读取单条记忆；不存在时返回 `NotFound`。
pub async fn get_memory(
    state: &AppState,
    id: String,
) -> Result<agent_features::memory::MemoryInfo> {
    state.memory.get(&id).await
}

/// 检索记忆。
pub async fn search_memories(
    state: &AppState,
    query: String,
    memory_type: Option<String>,
    scope: Option<String>,
) -> Result<Vec<agent_features::memory::MemoryInfo>> {
    state
        .memory
        .search(&query, memory_type.as_deref(), scope.as_deref())
        .await
}

/// 更新记忆的指定字段；未提供的字段保持原值。
pub async fn update_memory(
    state: &AppState,
    id: String,
    params: agent_features::memory::UpdateMemoryParams,
) -> Result<agent_features::memory::MemoryInfo> {
    state.memory.update(&id, params).await
}

/// 删除一条记忆；同时清理它与会话、人设的关联。
pub async fn delete_memory(state: &AppState, id: String) -> Result<()> {
    state.memory.delete(&id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_legacy_memories_is_idempotent() {
        let db = Database::new_test().expect("in-memory db");
        db.insert_legacy_memory_for_test("old fact").expect("insert");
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
