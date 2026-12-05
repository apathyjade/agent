//! LLM 原文留痕出口。
//!
//! 上层（api / agent / llm）在每次调用模型前后，把请求与响应组装成
//! [`LlmTraceRecord`] 交给 [`LlmTraceSink`]；实现方负责缓冲/落库/推送，
//! 调用方只投递。用 trait 而不是具体类型，避免下层 crate 反向依赖 api。

use std::sync::Arc;

use chrono::{DateTime, Utc};

use crate::db::models::LlmTraceRecord;

/// LLM 原文留痕出口：实现方负责缓冲与持久化，调用方只投递。
pub trait LlmTraceSink: Send + Sync {
    /// 记录一次 LLM 子调用。实现方应尽量非阻塞。
    fn record(&self, rec: LlmTraceRecord);
}

/// 传给下层调用的上下文：谁在记录 + 属于哪个回合/阶段。
#[derive(Clone)]
pub struct TraceCtx {
    /// 投递出口。
    pub sink: Arc<dyn LlmTraceSink>,
    /// 所属回合。
    pub turn_id: String,
    /// 所属会话。
    pub session_id: String,
    /// 当前阶段（route/plan/execute/...）。
    pub stage: String,
}

impl TraceCtx {
    /// 派生一个阶段不同的子上下文，共享同一出口与回合。
    pub fn child(&self, stage: &str) -> Self {
        Self {
            sink: self.sink.clone(),
            turn_id: self.turn_id.clone(),
            session_id: self.session_id.clone(),
            stage: stage.to_string(),
        }
    }

    /// 记录一次成功调用：请求/响应对象按 JSON 原文投递。
    ///
    /// `model_id` 由调用方给出（下层拿不到时可传 `None`）；`started_at` 是调用
    /// 开始时间，`elapsed_ms` 由调用方计时。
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

    /// 记录一次失败调用：响应位置留空，错误信息单独存。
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

    /// 记录一次工具轮次（由流事件重建，没有原始字节）。
    ///
    /// 与 [`Self::record_ok`] 的差别：`round` 带轮次序号，`elapsed_ms` 可为空
    /// （重建无法精确计时），响应里带 `reconstructed: true` 由调用方标注。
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

    /// 底层投递：补齐 id / 回合 / 阶段后交给 sink。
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
        // 共享同一出口：经由 child 投递会命中原 sink。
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
