use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Serialize, Deserialize)]
pub struct StreamChunk {
    pub content: String,
    pub done: bool,
    pub tool_calls: Option<Vec<ToolCallEvent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ToolCallEvent {
    pub id: String,
    pub name: String,
    pub status: String,
    pub result: Option<String>,
    #[serde(default)]
    pub is_error: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk_with_session(session_id: Option<&str>) -> StreamChunk {
        StreamChunk {
            content: String::new(),
            done: false,
            tool_calls: None,
            phase: None,
            session_id: session_id.map(str::to_string),
        }
    }

    #[test]
    fn stream_chunk_serializes_session_id_when_present() {
        let value = serde_json::to_value(chunk_with_session(Some("sess-1")))
            .expect("StreamChunk 必须可序列化");
        assert_eq!(value["session_id"], "sess-1");
    }

    #[test]
    fn stream_chunk_omits_session_id_when_absent() {
        let value =
            serde_json::to_value(chunk_with_session(None)).expect("StreamChunk 必须可序列化");
        assert!(value.get("session_id").is_none());
    }
}
