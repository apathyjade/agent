//! 任务模式的 API 侧实现：任务状态落库。

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use tokio::sync::Mutex;

use agent_core::db::models::SessionTaskState;
use agent_core::db::repository::Database;
use agent_core::task_mode::TaskMode;
use agent_engine::tools::task::TaskStateStore;

/// 把任务载荷写入 `session_task_state`，并向前端推送状态变更。
pub struct DbTaskStateStore {
    db: Arc<Mutex<Database>>,
    events: Arc<dyn agent_core::events::EventSink>,
    /// 本回合是否已推送过 `task_mode_chosen`；模式一经锁定只需通知一次。
    chosen_emitted: AtomicBool,
}

impl DbTaskStateStore {
    /// 用共享数据库与事件出口构造。
    pub fn new(db: Arc<Mutex<Database>>, events: Arc<dyn agent_core::events::EventSink>) -> Self {
        Self {
            db,
            events,
            chosen_emitted: AtomicBool::new(false),
        }
    }
}

#[async_trait]
impl TaskStateStore for DbTaskStateStore {
    async fn save(&self, session_id: &str, mode: TaskMode, payload: &str) -> Result<(), String> {
        let state = SessionTaskState {
            session_id: session_id.to_string(),
            mode: mode.as_str().to_string(),
            payload: payload.to_string(),
            updated_at: Utc::now().to_rfc3339(),
        };
        let db = self.db.lock().await;
        db.upsert_session_task_state(&state)
            .map_err(|error| format!("save task state failed: {error}"))?;
        drop(db);

        if !self
            .chosen_emitted
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            self.events.emit(
                "task_mode_chosen",
                Some(session_id),
                None,
                serde_json::json!({ "mode": mode.as_str() }),
            );
        }
        // 载荷是工具写入的 JSON；解析失败时整串下发，前端按原始文本兜底。
        let task = serde_json::from_str::<serde_json::Value>(payload)
            .unwrap_or_else(|_| serde_json::Value::String(payload.to_string()));
        self.events.emit(
            "task_state_updated",
            Some(session_id),
            None,
            serde_json::json!({ "mode": mode.as_str(), "task": task }),
        );
        Ok(())
    }
}
