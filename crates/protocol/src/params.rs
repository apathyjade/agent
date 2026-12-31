use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmptyParams {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateProjectParams {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectIdParams {
    pub project_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateSessionParams {
    pub title: String,
    pub model_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona_id: Option<String>,
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ListSessionsParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_archived: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionIdParams {
    pub session_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CancelSessionParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeleteSessionParams {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdParams {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SendMessageStreamParams {
    pub session_id: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_persona_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RespondToolApprovalParams {
    pub id: String,
    pub approved: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RespondClarificationParams {
    pub id: String,
    pub outcome: Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn create_session_params_match_wire_fields() {
        let value = json!({
            "title": "demo",
            "model_id": "m1",
            "provider": "openai",
            "project_id": "p1"
        });
        let params: CreateSessionParams =
            serde_json::from_value(value.clone()).expect("create_session params");
        assert_eq!(params.title, "demo");
        assert_eq!(params.model_id, "m1");
        assert_eq!(params.provider.as_deref(), Some("openai"));
        assert_eq!(params.system_prompt, None);
        assert_eq!(serde_json::to_value(&params).unwrap(), value);
    }

    #[test]
    fn create_session_params_accept_optional_anchor_branch() {
        let value = json!({
            "title": "demo",
            "model_id": "m1",
            "project_id": "p1",
            "anchor_branch": "develop"
        });
        let params: CreateSessionParams =
            serde_json::from_value(value.clone()).expect("create_session params");
        assert_eq!(params.anchor_branch.as_deref(), Some("develop"));
        assert_eq!(serde_json::to_value(&params).unwrap(), value);

        let legacy = json!({
            "title": "demo",
            "model_id": "m1",
            "project_id": "p1"
        });
        let params: CreateSessionParams =
            serde_json::from_value(legacy.clone()).expect("legacy create_session params");
        assert_eq!(params.anchor_branch, None);
        assert_eq!(serde_json::to_value(&params).unwrap(), legacy);
    }

    #[test]
    fn list_sessions_params_accept_empty_object() {
        let params: ListSessionsParams = serde_json::from_value(json!({})).expect("list params");
        assert_eq!(params.include_archived, None);
        assert_eq!(params.project_id, None);
    }

    #[test]
    fn send_message_stream_params_round_trip() {
        let value = json!({
            "session_id": "s1",
            "content": "hi",
            "tools_enabled": true,
            "turn_id": "t1"
        });
        let params: SendMessageStreamParams =
            serde_json::from_value(value.clone()).expect("send params");
        assert_eq!(params.active_persona_id, None);
        assert_eq!(serde_json::to_value(&params).unwrap(), value);
    }

    #[test]
    fn respond_clarification_keeps_outcome_shape() {
        let value = json!({ "id": "c1", "outcome": { "kind": "skipped" } });
        let params: RespondClarificationParams =
            serde_json::from_value(value.clone()).expect("respond params");
        assert_eq!(params.outcome["kind"], "skipped");
        assert_eq!(serde_json::to_value(&params).unwrap(), value);
    }
}
