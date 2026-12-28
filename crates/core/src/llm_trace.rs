use std::sync::Arc;

use chrono::{DateTime, Utc};

use crate::db::models::LlmTraceRecord;

pub trait LlmTraceSink: Send + Sync {
    fn record(&self, rec: LlmTraceRecord);
}

#[derive(Clone)]
pub struct TraceCtx {
    pub sink: Arc<dyn LlmTraceSink>,
    pub turn_id: String,
    pub session_id: String,
    pub stage: String,
}

impl TraceCtx {
    pub fn child(&self, stage: &str) -> Self {
        Self {
            sink: self.sink.clone(),
            turn_id: self.turn_id.clone(),
            session_id: self.session_id.clone(),
            stage: stage.to_string(),
        }
    }

    pub fn record_ok(
        &self,
        model_id: Option<&str>,
        started_at: DateTime<Utc>,
        elapsed_ms: i64,
        request: &serde_json::Value,
        response: &serde_json::Value,
    ) {
        self.record_meta(
            model_id,
            started_at,
            Some(elapsed_ms),
            &request.to_string(),
            Some(response.to_string()),
            false,
            None,
        );
    }

    pub fn record_err(
        &self,
        model_id: Option<&str>,
        started_at: DateTime<Utc>,
        elapsed_ms: i64,
        request: &serde_json::Value,
        error: &str,
    ) {
        self.record_meta(
            model_id,
            started_at,
            Some(elapsed_ms),
            &request.to_string(),
            None,
            true,
            Some(error.to_string()),
        );
    }

    pub fn record_round(
        &self,
        round: usize,
        model_id: Option<&str>,
        started_at: DateTime<Utc>,
        request: &serde_json::Value,
        response: &serde_json::Value,
    ) {
        self.sink.record(LlmTraceRecord {
            id: uuid::Uuid::new_v4().to_string(),
            turn_id: self.turn_id.clone(),
            session_id: self.session_id.clone(),
            seq: 0,
            stage: self.stage.clone(),
            round: Some(round as i64),
            model_id: model_id.map(str::to_string),
            started_at: started_at.to_rfc3339(),
            elapsed_ms: None,
            request_tokens: None,
            response_tokens: None,
            request_json: request.to_string(),
            response_json: response.to_string(),
            is_truncated: false,
            is_error: false,
            error: None,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_meta(
        &self,
        model_id: Option<&str>,
        started_at: DateTime<Utc>,
        elapsed_ms: Option<i64>,
        request_json: &str,
        response_json: Option<String>,
        is_error: bool,
        error: Option<String>,
    ) {
        self.sink.record(LlmTraceRecord {
            id: uuid::Uuid::new_v4().to_string(),
            turn_id: self.turn_id.clone(),
            session_id: self.session_id.clone(),
            seq: 0,
            stage: self.stage.clone(),
            round: None,
            model_id: model_id.map(str::to_string),
            started_at: started_at.to_rfc3339(),
            elapsed_ms,
            request_tokens: None,
            response_tokens: None,
            request_json: request_json.to_string(),
            response_json: response_json.unwrap_or_default(),
            is_truncated: false,
            is_error,
            error,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingSink(AtomicUsize);

    impl LlmTraceSink for CountingSink {
        fn record(&self, _rec: LlmTraceRecord) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn child_keeps_sink_and_swaps_stage() {
        let sink = Arc::new(CountingSink(AtomicUsize::new(0)));
        let ctx = TraceCtx {
            sink: sink.clone(),
            turn_id: "t1".to_string(),
            session_id: "s1".to_string(),
            stage: "execute".to_string(),
        };
        let child = ctx.child("plan");
        assert_eq!(child.turn_id, "t1");
        assert_eq!(child.session_id, "s1");
        assert_eq!(child.stage, "plan");
        child.sink.record(LlmTraceRecord {
            id: "x".to_string(),
            turn_id: child.turn_id.clone(),
            session_id: child.session_id.clone(),
            seq: 1,
            stage: child.stage.clone(),
            round: None,
            model_id: None,
            started_at: String::new(),
            elapsed_ms: None,
            request_tokens: None,
            response_tokens: None,
            request_json: "{}".to_string(),
            response_json: "{}".to_string(),
            is_truncated: false,
            is_error: false,
            error: None,
        });
        assert_eq!(sink.0.load(Ordering::SeqCst), 1);
    }
}
