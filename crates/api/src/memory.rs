//! 记忆域的纯 Rust 实现。
//!
//! 记忆是工作区/全局目录下的薄 Markdown 文件（`memory/MEMORY.md`），
//! 也可通过配置选择通用 MCP 桥 provider。`desktop` 与 `agent-server`
//! 都只做参数转发，不复制这里的逻辑。

use std::path::Path;
use std::sync::Arc;

use tokio::sync::Mutex;

use agent_core::db::repository::Database;
use agent_core::error::Result;
use agent_engine::tools::remember::MemoryWriter;
use agent_features::memory::{append_memory_entry, memory_file_path, MemoryService};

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

/// 新建一条记忆，返回落库后的完整记录（含生成的 id 与时间戳）。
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
///
/// `memory_type` 与 `scope` 都是可选过滤器：`None` 表示不按该维度过滤。
/// 有关键词时走混合检索，无关键词时按重要度/时间返回。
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
    use agent_features::memory::read_memory_file;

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
