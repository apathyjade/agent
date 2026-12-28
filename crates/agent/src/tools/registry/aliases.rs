use std::collections::HashMap;

use agent_core::error::{AppError, Result};
use agent_core::tool_names;

use crate::tools::convert::ToolEntry;

use super::ToolRegistry;

pub(super) fn tool_aliases() -> HashMap<&'static str, &'static str> {
    let mut m = HashMap::new();
    m.insert("read_file", tool_names::READ);
    m.insert("read_text", tool_names::READ);
    m.insert("write_file", tool_names::WRITE);
    m.insert("edit_file", tool_names::EDIT);
    m.insert("read_directory", tool_names::LIST);
    m.insert("list_files", tool_names::LIST);
    m.insert("list_dir", tool_names::LIST);
    m.insert("delete_file", tool_names::DELETE);
    m.insert("move_file", tool_names::MOVE);
    m.insert("rename", tool_names::MOVE);
    m.insert("grep", tool_names::SEARCH);
    m.insert("rg", tool_names::SEARCH);
    m.insert("execute", tool_names::SHELL);
    m.insert("run", tool_names::SHELL);
    m.insert("bash", tool_names::SHELL);
    m.insert("sh", tool_names::SHELL);
    m.insert("python", tool_names::SHELL);
    m.insert("code_executor", tool_names::SHELL);
    m
}

#[async_trait::async_trait]
pub trait ToolResolver: Send + Sync {
    async fn resolve(&self, name: &str) -> bool;
}

impl ToolRegistry {
    pub fn get(&self, name: &str) -> Result<ToolEntry> {
        if let Some(tool) = self.tools.get(name) {
            return Ok(tool.clone());
        }
        if let Some(alias) = self.aliases.get(name) {
            if let Some(tool) = self.tools.get(alias) {
                return Ok(tool.clone());
            }
        }
        let lower = name.to_lowercase();
        for (key, tool) in &self.tools {
            if key.to_lowercase() == lower {
                return Ok(tool.clone());
            }
        }
        Err(AppError::Tool(format!("Tool '{}' not found", name)))
    }

    pub fn canonical_name(&self, name: &str) -> Option<String> {
        if self.tools.contains_key(name) {
            return Some(name.to_string());
        }
        if let Some(target) = self.aliases.get(name) {
            if self.tools.contains_key(target) {
                return Some(target.clone());
            }
        }
        let lower = name.to_lowercase();
        self.tools
            .keys()
            .find(|key| key.to_lowercase() == lower)
            .cloned()
    }
}

impl ToolRegistry {
    pub fn allowed_in_scope(&self, name: &str, allowed: &[String]) -> bool {
        let Some(canonical) = self.canonical_name(name) else {
            return false;
        };
        allowed
            .iter()
            .any(|item| self.canonical_name(item).as_deref() == Some(canonical.as_str()))
    }

    pub(super) fn matches_selection(&self, name: &str, selection: &[String]) -> bool {
        match self.canonical_name(name) {
            Some(canonical) => selection
                .iter()
                .any(|item| self.canonical_name(item).as_deref() == Some(canonical.as_str())),
            None => selection.iter().any(|item| item == name),
        }
    }
}
