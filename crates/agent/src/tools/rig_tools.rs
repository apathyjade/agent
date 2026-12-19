//! 官方 `rig-tools` 编码工具接入。
//!
//! 读写、编辑、搜索、列目录、删除、移动由 `rig-tools` 提供；`shell` 由本项目的
//! 跨平台实现（`crate::tools::shell`）接管。它们自带 `annotations` 与按
//! 参数计算的 `footprint`，因此审批与并行冲突判定可以原样复用。
//!
//! 默认行为：相对路径从进程工作目录解析，绝对路径不受限制；写入仍受审批闸门
//! 保护。会话有工作区时，[`workspace_entry`] 把这些工具绑定到该目录。

use std::path::Path;

use rig_tools::{Delete, Edit, List, Move, Read, Search, Write};

use crate::tools::convert::{into_dynamic, ToolEntry};
use crate::tools::shell::Shell;

/// 构造全部 rig-tools 工具条目。
pub fn tool_entries() -> Vec<ToolEntry> {
    vec![
        into_dynamic(Read::default()),
        into_dynamic(Write::default()),
        into_dynamic(Edit::default()),
        into_dynamic(Search::default()),
        into_dynamic(List::default()),
        into_dynamic(Delete::default()),
        into_dynamic(Move::default()),
    ]
}

/// 构造绑定到工作区 `base` 的内置工具条目；非内置文件类工具返回 `None`。
///
/// 相对路径以 `base` 为基准，绝对路径仍不受限制（`confine` 保持关闭）。
pub fn workspace_entry(name: &str, base: &Path) -> Option<ToolEntry> {
    let base = Some(base.to_path_buf());
    Some(match name {
        "read" => into_dynamic(Read {
            base,
            ..Read::default()
        }),
        "write" => into_dynamic(Write {
            base,
            ..Write::default()
        }),
        "edit" => into_dynamic(Edit {
            base,
            ..Edit::default()
        }),
        "search" => into_dynamic(Search {
            base,
            ..Search::default()
        }),
        "list" => into_dynamic(List {
            base,
            ..List::default()
        }),
        "delete" => into_dynamic(Delete {
            base,
            ..Delete::default()
        }),
        "move" => into_dynamic(Move {
            base,
            ..Move::default()
        }),
        "shell" => into_dynamic(Shell {
            base,
            ..Default::default()
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn bound_write_resolves_relative_paths_under_workspace() {
        let dir = std::env::temp_dir().join(format!("ws-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("创建临时工作区");

        let entry = workspace_entry("write", &dir).expect("write 应可绑定");
        entry
            .tool
            .run(json!({ "path": "note.md", "content": "hi" }))
            .await
            .expect("相对路径写入应成功");

        assert!(dir.join("note.md").exists(), "文件应落在工作区内");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
