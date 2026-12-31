use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaRecord {
    pub id: String,
    pub name: String,
    pub title: String,
    pub emoji: String,
    pub description: String,
    pub system_prompt: String,
    pub temperature: f64,
    pub response_style: String,
    pub model_provider: String,
    pub model_name: String,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaProjectBinding {
    pub project_path: String,
    pub auto_select: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_tools: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub model_id: String,
    #[serde(default)]
    pub provider: String,
    pub system_prompt: Option<String>,
    pub persona_id: Option<String>,
    #[serde(default)]
    pub config: SessionConfig,
    pub title_source: String,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub parent_session_id: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default = "default_session_kind")]
    pub kind: String,
    #[serde(default = "default_task_mode")]
    pub task_mode: String,
    #[serde(default)]
    pub subagent_brief: Option<String>,
    #[serde(default)]
    pub base_branch: Option<String>,
    #[serde(default)]
    pub base_commit: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub worktree_path: Option<String>,
    #[serde(default)]
    pub linked_mcp_servers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionGitBinding {
    pub base_branch: String,
    pub base_commit: String,
    pub branch: String,
    pub worktree_path: String,
}

pub fn normalize_mcp_servers(servers: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for server in servers {
        let name = server.trim();
        if name.is_empty() {
            continue;
        }
        if !normalized.iter().any(|existing| existing == name) {
            normalized.push(name.to_string());
        }
    }
    normalized
}

fn default_session_kind() -> String {
    "primary".to_string()
}

pub fn default_task_mode() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionTaskState {
    pub session_id: String,
    pub mode: String,
    pub payload: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub session_id: String,
    pub message_start_id: String,
    pub message_end_id: String,
    pub summary: String,
    pub key_points: Option<String>,
    pub original_token_count: i32,
    pub summary_token_count: i32,
    pub model_used: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub tool_calls: Option<String>,
    pub tool_call_id: Option<String>,
    #[serde(default)]
    pub tool_name: Option<String>,
    pub tokens: Option<i32>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemPrompt {
    pub id: String,
    pub name: String,
    pub content: String,
    pub is_default: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundProjectModel {
    pub id: String,
    pub path: String,
    pub name: String,
    pub auto_sync: bool,
    pub last_scan: Option<String>,
    pub requirements: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeVersionCache {
    pub runtime_type: String,
    pub version: String,
    pub display_name: String,
    pub url: String,
    pub lts: Option<String>,
    pub is_stable: bool,
    pub release_date: Option<String>,
    pub file_size: Option<i64>,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRunRecord {
    pub id: String,
    pub workflow_name: String,
    pub status: String,
    pub step_results: Option<String>,
    pub step_progress: Option<String>,
    pub error: Option<String>,
    pub trigger_type: String,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnLogEntry {
    pub seq: u32,
    pub at: String,
    pub stage: String,
    pub level: String,
    pub title: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnLogSummary {
    pub turn_id: String,
    pub status: String,
    pub path: String,
    pub question: String,
    pub model_id: Option<String>,
    pub persona_name: Option<String>,
    pub started_at: String,
    pub total_ms: Option<u64>,
    pub entry_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnLogRecord {
    pub turn_id: String,
    pub session_id: String,
    pub status: String,
    pub path: String,
    pub question: String,
    pub model_id: Option<String>,
    pub persona_name: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub total_ms: Option<u64>,
    pub entry_count: i64,
    pub entries: Vec<TurnLogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTraceRecord {
    pub id: String,
    pub turn_id: String,
    pub session_id: String,
    pub seq: i64,
    pub stage: String,
    pub round: Option<i64>,
    pub model_id: Option<String>,
    pub started_at: String,
    pub elapsed_ms: Option<i64>,
    pub request_tokens: Option<i64>,
    pub response_tokens: Option<i64>,
    pub request_json: String,
    pub response_json: String,
    pub is_truncated: bool,
    pub is_error: bool,
    pub error: Option<String>,
}

impl LlmTraceRecord {
    pub fn to_summary(&self) -> LlmTraceSummary {
        LlmTraceSummary {
            id: self.id.clone(),
            turn_id: self.turn_id.clone(),
            session_id: self.session_id.clone(),
            seq: self.seq,
            stage: self.stage.clone(),
            round: self.round,
            model_id: self.model_id.clone(),
            started_at: self.started_at.clone(),
            elapsed_ms: self.elapsed_ms,
            request_tokens: self.request_tokens,
            response_tokens: self.response_tokens,
            is_truncated: self.is_truncated,
            is_error: self.is_error,
            error: self.error.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTraceSummary {
    pub id: String,
    pub turn_id: String,
    pub session_id: String,
    pub seq: i64,
    pub stage: String,
    pub round: Option<i64>,
    pub model_id: Option<String>,
    pub started_at: String,
    pub elapsed_ms: Option<i64>,
    pub request_tokens: Option<i64>,
    pub response_tokens: Option<i64>,
    pub is_truncated: bool,
    pub is_error: bool,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_session() -> Session {
        Session {
            id: "session-a".to_string(),
            title: "测试会话".to_string(),
            model_id: "model-a".to_string(),
            provider: "test".to_string(),
            system_prompt: None,
            persona_id: None,
            config: SessionConfig::default(),
            title_source: "manual".to_string(),
            archived: false,
            created_at: "2026-11-05T00:00:00Z".to_string(),
            updated_at: "2026-11-05T00:00:00Z".to_string(),
            project_id: None,
            parent_session_id: None,
            agent_id: None,
            kind: "primary".to_string(),
            task_mode: "auto".to_string(),
            subagent_brief: None,
            base_branch: None,
            base_commit: None,
            branch: None,
            worktree_path: None,
            linked_mcp_servers: Vec::new(),
        }
    }

    #[test]
    fn session_json_round_trips_core_fields() {
        let session = sample_session();
        let json = serde_json::to_string(&session).unwrap();
        let restored: Session = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.id, session.id);
        assert_eq!(restored.title, session.title);
        assert_eq!(restored.project_id, session.project_id);
    }

    #[test]
    fn session_json_without_legacy_intent_fields_still_deserializes() {
        let mut value = serde_json::to_value(sample_session()).unwrap();
        let object = value.as_object_mut().unwrap();
        object.insert(
            "intent_domain_id".to_string(),
            serde_json::Value::String("domain-a".to_string()),
        );
        object.insert(
            "intent_domain_mode".to_string(),
            serde_json::Value::String("pinned".to_string()),
        );

        let restored: Session = serde_json::from_value(value).unwrap();

        assert_eq!(restored.id, "session-a");
        assert!(restored.project_id.is_none());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpAuditLogRecord {
    pub id: String,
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
    pub created_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct McpAuditLogFilter {
    pub server_id: Option<String>,
    pub tool_name: Option<String>,
    pub conversation_id: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpTrustedServer {
    pub server_hash: String,
    pub first_trusted_at: String,
    pub last_connected_at: String,
    pub trust_level: i64,
}
