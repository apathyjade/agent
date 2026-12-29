use serde::{Deserialize, Serialize};

pub const SHELL_PROCESS_CHANGED: &str = "shell_process_changed";

pub const BRANCH_MERGED: &str = "branch_merged";

pub const STREAM_CHUNK: &str = "stream_chunk";

pub const TOOL_APPROVAL_REQUEST: &str = "tool_approval_request";

pub const CLARIFICATION_REQUEST: &str = "clarification_request";

pub const SESSION_LOG: &str = "session_log";

pub const SESSION_LOG_DONE: &str = "session_log_done";

pub const SUBAGENT_REPORT: &str = "subagent_report";

pub const EXECUTION_LOG: &str = "execution_log";

pub const LLM_TRACE: &str = "llm_trace";

pub const TASK_STATE_UPDATED: &str = "task_state_updated";

pub const TASK_MODE_CHOSEN: &str = "task_mode_chosen";

pub const DEBUG_MESSAGES: &str = "debug_messages";

pub const PROMPT_CATALOG_UPDATED: &str = "prompt_catalog_updated";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionLogEntry {
    pub timestamp: String,
    pub level: String,
    pub step: String,
    pub message: String,
    #[serde(default)]
    pub detail: Option<String>,
}

impl ExecutionLogEntry {
    pub fn new(level: &str, step: &str, message: String) -> Self {
        Self {
            timestamp: chrono::Utc::now().to_rfc3339(),
            level: level.to_string(),
            step: step.to_string(),
            message,
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: String) -> Self {
        self.detail = Some(detail);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_log_entry_round_trips() {
        let entry = ExecutionLogEntry {
            timestamp: "2026-12-03T00:00:00Z".into(),
            level: "info".into(),
            step: "execution".into(),
            message: "调用工具".into(),
            detail: Some("参数快照".into()),
        };
        let json = serde_json::to_string(&entry).unwrap();
        let back: ExecutionLogEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back.level, entry.level);
        assert_eq!(back.detail, entry.detail);
    }
}
