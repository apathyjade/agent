//! 事件出口抽象。
//!
//! 业务层（`agent` / `features`）只认识 [`EventSink`]，不认识 Tauri。
//! 桌面端用 `TauriEventSink` 转发成 `app.emit`，独立服务端用协议事件泵，
//! 测试用 [`RecordingSink`]。

use std::sync::Mutex;

/// 一条待投递的事件。
pub type SinkEvent = (
    String,
    Option<String>,
    Option<String>,
    serde_json::Value,
);

/// 事件出口。
///
/// `session_id` / `turn_id` 是 Phase B 的事件路由与补发所需的归属信息，
/// 单进程阶段可以为 `None`。
pub trait EventSink: Send + Sync {
    /// 投递一条事件。实现方不得 panic，也不得阻塞调用线程。
    fn emit(
        &self,
        topic: &str,
        session_id: Option<&str>,
        turn_id: Option<&str>,
        payload: serde_json::Value,
    );
}

/// 测试替身：把事件留在内存里。
#[derive(Default)]
pub struct RecordingSink {
    events: Mutex<Vec<SinkEvent>>,
}

impl RecordingSink {
    /// 取出已记录的事件（克隆一份，不消费）。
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

/// 序列化后投递；序列化失败只记日志，不影响调用方。
///
/// 迁移期调用点大量是「把已有结构体推给前端」，用这个避免每处重复
/// `to_value` + 错误分支。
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
            "plan_progress",
            Some("s1"),
            None,
            &serde_json::json!({"step": 3}),
        );
        let seen = sink.events();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "plan_progress");
        assert_eq!(seen[0].3["step"], serde_json::json!(3));
    }
}
