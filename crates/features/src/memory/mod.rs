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
