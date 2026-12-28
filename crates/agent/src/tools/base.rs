use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    pub parameters: Value,
    pub enabled: bool,
    pub read_only: bool,
    pub destructive: bool,
    pub open_world: bool,
    pub source: String,
    pub category: String,
    pub default_enabled: bool,
}

pub fn category_of(name: &str) -> &'static str {
    match name {
        "read" | "write" | "edit" | "search" | "list" | "delete" | "move" => "file",
        "shell" | "shell_output" | "shell_kill" => "exec",
        "toolchain_status" => "exec",
        "fetch" => "net",
        "now" => "time",
        "project_overview" => "other",
        _ if name.contains("__") => "mcp",
        _ => "other",
    }
}
