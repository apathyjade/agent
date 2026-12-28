use std::sync::Mutex;

pub type SinkEvent = (String, Option<String>, Option<String>, serde_json::Value);

pub trait EventSink: Send + Sync {
    fn emit(
        &self,
        topic: &str,
        session_id: Option<&str>,
        turn_id: Option<&str>,
        payload: serde_json::Value,
    );
}

#[derive(Default)]
pub struct RecordingSink {
    events: Mutex<Vec<SinkEvent>>,
}

impl RecordingSink {
    pub fn events(&self) -> Vec<SinkEvent> {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl EventSink for RecordingSink {
    fn emit(
        &self,
        topic: &str,
        session_id: Option<&str>,
        turn_id: Option<&str>,
        payload: serde_json::Value,
    ) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((
                topic.to_string(),
                session_id.map(str::to_string),
                turn_id.map(str::to_string),
                payload,
            ));
    }
}

pub fn emit_serde<T: serde::Serialize>(
    sink: &dyn EventSink,
    topic: &str,
    session_id: Option<&str>,
    turn_id: Option<&str>,
    payload: &T,
) {
    match serde_json::to_value(payload) {
        Ok(value) => sink.emit(topic, session_id, turn_id, value),
        Err(error) => log::warn!("failed to serialize event '{}': {}", topic, error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_sink_collects_events() {
        let sink = RecordingSink::default();
        sink.emit(
            "stream_chunk",
            Some("s1"),
            Some("t1"),
            serde_json::json!({"content": "hi"}),
        );
        let seen = sink.events();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "stream_chunk");
        assert_eq!(seen[0].1.as_deref(), Some("s1"));
        assert_eq!(seen[0].2.as_deref(), Some("t1"));
        assert_eq!(seen[0].3["content"], serde_json::json!("hi"));
    }

    #[test]
    fn emit_serde_forwards_serialized_payload() {
        let sink = RecordingSink::default();
        emit_serde(
            &sink,
            "execution_log",
            Some("s1"),
            None,
            &serde_json::json!({"step": 3}),
        );
        let seen = sink.events();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "execution_log");
        assert_eq!(seen[0].3["step"], serde_json::json!(3));
    }
}
