use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;

use agent_core::task_mode::TaskMode;

#[async_trait]
pub trait TaskStateStore: Send + Sync {
    async fn save(&self, session_id: &str, mode: TaskMode, payload: &str) -> Result<(), String>;
}

pub struct TaskTurn {
    pub session_id: String,
    pub chosen: Arc<Mutex<Option<TaskMode>>>,
    pub store: Arc<dyn TaskStateStore>,
}

impl TaskTurn {
    pub fn new(session_id: impl Into<String>, store: Arc<dyn TaskStateStore>) -> Self {
        Self {
            session_id: session_id.into(),
            chosen: Arc::new(Mutex::new(None)),
            store,
        }
    }

    pub fn pinned(
        session_id: impl Into<String>,
        mode: TaskMode,
        store: Arc<dyn TaskStateStore>,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            chosen: Arc::new(Mutex::new(Some(mode))),
            store,
        }
    }

    pub async fn claim(&self, mode: TaskMode) -> Result<(), String> {
        let mut chosen = self.chosen.lock().await;
        match *chosen {
            Some(existing) if existing != mode => Err(format!(
                "任务模式已锁定为 '{}'，请继续使用该表示方式",
                existing.as_str()
            )),
            _ => {
                *chosen = Some(mode);
                Ok(())
            }
        }
    }

    pub async fn current(&self) -> Option<TaskMode> {
        *self.chosen.lock().await
    }
}
