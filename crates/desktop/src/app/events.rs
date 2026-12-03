//! 把业务层事件转成 Tauri 事件。

use std::sync::Arc;

use tauri::Emitter;

use agent_core::events::EventSink;

/// Tauri 实现：事件名与 payload 原样透传。
///
/// payload 必须原样转发——调用点构造的已经是完整信封
/// （例如 `session_log` 的 `{session_id, turn_id, entry}`）。
/// 这里再加一层包裹会让前端 `listen()` 读不到字段，且不会报错。
pub struct TauriEventSink {
    app: tauri::AppHandle,
}

impl TauriEventSink {
    /// 用应用句柄构造。
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }

    /// 构造为共享 trait 对象，供 `AppState` 持有。
    pub fn shared(app: tauri::AppHandle) -> Arc<dyn EventSink> {
        Arc::new(Self::new(app))
    }
}

impl EventSink for TauriEventSink {
    fn emit(
        &self,
        topic: &str,
        _session_id: Option<&str>,
        _turn_id: Option<&str>,
        payload: serde_json::Value,
    ) {
        let _ = self.app.emit(topic, payload);
    }
}
