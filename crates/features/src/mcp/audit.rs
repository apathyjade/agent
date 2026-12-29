use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpAuditEntry {
    pub server_id: String,
    pub server_name: String,
    pub tool_name: String,
    pub arguments_snapshot: Option<String>,
    pub result_summary: Option<String>,
    pub duration_ms: i64,
    pub success: bool,
    pub error_message: Option<String>,
    pub confirmation_mode: Option<String>,
    pub user_confirmed: bool,
    pub conversation_id: Option<String>,
    pub agent_iteration: Option<i64>,
}

pub type McpAuditSender = mpsc::UnboundedSender<McpAuditEntry>;
