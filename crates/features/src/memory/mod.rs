//! 记忆与 MCP 桥。
//!
//! 内置 provider 是工作区/全局目录下的薄 Markdown 文件（`memory/MEMORY.md`），
//! 也可按配置桥接到某个 MCP 服务器上的召回/写入工具。

pub mod config;
mod file;
mod mcp;
mod provider;
mod service;

pub use config::{
    ContentShape, McpMemoryConfig, McpRecallConfig, McpRememberConfig, MemoryConfig,
    MemoryProviderKind,
};
pub use file::*;
pub use mcp::McpMemoryProvider;
pub use provider::MemoryProvider;
pub use service::MemoryService;

/// 把召回文本包进 `<remembered_context>` 标签。
pub fn wrap_context_prompt(text: &str) -> String {
    format!("<remembered_context>\n{text}\n</remembered_context>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_context_prompt_wraps_text() {
        let wrapped = wrap_context_prompt("hello");
        assert_eq!(
            wrapped,
            "<remembered_context>\nhello\n</remembered_context>"
        );
    }
}
