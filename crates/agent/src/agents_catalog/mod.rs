//! agent 目录与角色元数据：定义、角色配置与产出 schema。
//!
//! 这里只保留被角色目录、人设与提示词引用的配置元数据，不包含旧执行实现。

pub mod agent_def;
pub mod output;
pub mod profile;

use serde::{Deserialize, Serialize};

/// 角色可承接的 worker 类型，用于角色配置与目录展示。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum WorkerKind {
    Thinker,
    CodeExplorer,
    CodeEditor,
    Shell,
    Web,
    Memory,
    McpBridge,
}

impl WorkerKind {
    /// 返回用于日志与持久化的稳定字符串标识。
    pub fn as_str(&self) -> &'static str {
        match self {
            WorkerKind::Thinker => "thinker",
            WorkerKind::CodeExplorer => "code_explorer",
            WorkerKind::CodeEditor => "code_editor",
            WorkerKind::Shell => "shell",
            WorkerKind::Web => "web",
            WorkerKind::Memory => "memory",
            WorkerKind::McpBridge => "mcp_bridge",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_worker_kind_as_str() {
        assert_eq!(WorkerKind::Thinker.as_str(), "thinker");
        assert_eq!(WorkerKind::CodeExplorer.as_str(), "code_explorer");
        assert_eq!(WorkerKind::CodeEditor.as_str(), "code_editor");
        assert_eq!(WorkerKind::Shell.as_str(), "shell");
        assert_eq!(WorkerKind::Web.as_str(), "web");
        assert_eq!(WorkerKind::Memory.as_str(), "memory");
        assert_eq!(WorkerKind::McpBridge.as_str(), "mcp_bridge");
    }
}
