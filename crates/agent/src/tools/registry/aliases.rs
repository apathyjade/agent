//! 工具别名映射、名称解析与 ToolResolver 钩子。

use std::collections::HashMap;

use agent_core::error::{AppError, Result};
use agent_core::tool_names;

use crate::tools::convert::ToolEntry;

use super::ToolRegistry;

/// 工具别名表：把常见替代写法映射到已注册的工具名。
pub(super) fn tool_aliases() -> HashMap<&'static str, &'static str> {
    let mut m = HashMap::new();
    // 文件类：旧名字拆到 rig-tools 的具体工具上。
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
    // 执行类：旧 code_executor 统一落到 shell。
    m.insert("execute", tool_names::SHELL);
    m.insert("run", tool_names::SHELL);
    m.insert("bash", tool_names::SHELL);
    m.insert("sh", tool_names::SHELL);
    m.insert("python", tool_names::SHELL);
    m.insert("code_executor", tool_names::SHELL);
    m
}

/// 工具按需解析钩子（例如 MCP 按需连接）。
///
/// 注册表本身不发起连接：解析必须在**未持有注册表锁**时进行，否则连接流程
/// 里的工具注册会与调用方互锁。因此调用方先查注册表、放开锁，再调用本钩子。
#[async_trait::async_trait]
pub trait ToolResolver: Send + Sync {
    /// 尝试让 `name` 变得可用；返回 `true` 表示可以重新尝试调用。
    async fn resolve(&self, name: &str) -> bool;
}

impl ToolRegistry {
    /// 按名称查找工具。
    ///
    /// 依次尝试：精确匹配 → 别名 → 忽略大小写；都失败时返回错误。
    pub fn get(&self, name: &str) -> Result<ToolEntry> {
        // 先做精确匹配。
        if let Some(tool) = self.tools.get(name) {
            return Ok(tool.clone());
        }
        // 再查别名。
        if let Some(alias) = self.aliases.get(name) {
            if let Some(tool) = self.tools.get(alias) {
                return Ok(tool.clone());
            }
        }
        // 最后忽略大小写兜底。
        let lower = name.to_lowercase();
        for (key, tool) in &self.tools {
            if key.to_lowercase() == lower {
                return Ok(tool.clone());
            }
        }
        Err(AppError::Tool(format!("Tool '{}' not found", name)))
    }

    /// 解析别名后的规范注册名。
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
    /// 判断 `name` 是否落在给定白名单内。
    ///
    /// 两侧都先做别名归一（`read_file` → `read`），因此白名单可以沿用旧名。
    /// 未注册的名字一律视为「不在范围内」。
    pub fn allowed_in_scope(&self, name: &str, allowed: &[String]) -> bool {
        let Some(canonical) = self.canonical_name(name) else {
            return false;
        };
        allowed
            .iter()
            .any(|item| self.canonical_name(item).as_deref() == Some(canonical.as_str()))
    }

    /// 勾选判断：已注册名字走别名归一，未注册的临时工具按原名比较。
    pub(super) fn matches_selection(&self, name: &str, selection: &[String]) -> bool {
        match self.canonical_name(name) {
            Some(canonical) => selection
                .iter()
                .any(|item| self.canonical_name(item).as_deref() == Some(canonical.as_str())),
            None => selection.iter().any(|item| item == name),
        }
    }
}
