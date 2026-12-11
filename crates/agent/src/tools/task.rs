//! 任务工具共享的运行期状态：模式锁定与任务状态持久化。

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;

use agent_core::task_mode::TaskMode;

/// 任务状态持久化：由上层实现（写 `session_task_state`）。
#[async_trait]
pub trait TaskStateStore: Send + Sync {
    /// 保存一次任务表示；`payload` 是完整 JSON。
    async fn save(&self, session_id: &str, mode: TaskMode, payload: &str) -> Result<(), String>;
}

/// 一回合的任务工具共享状态。
pub struct TaskTurn {
    pub session_id: String,
    /// auto 模式下首次任务工具调用写入锁定；手动模式预置为对应值。
    pub chosen: Arc<Mutex<Option<TaskMode>>>,
    pub store: Arc<dyn TaskStateStore>,
}

impl TaskTurn {
    /// 新建回合状态；`None` 表示 auto 尚未选择。
    pub fn new(session_id: impl Into<String>, store: Arc<dyn TaskStateStore>) -> Self {
        Self {
            session_id: session_id.into(),
            chosen: Arc::new(Mutex::new(None)),
            store,
        }
    }

    /// 以指定模式预置锁定（手动模式使用）。
    pub fn pinned(session_id: impl Into<String>, mode: TaskMode, store: Arc<dyn TaskStateStore>) -> Self {
        Self {
            session_id: session_id.into(),
            chosen: Arc::new(Mutex::new(Some(mode))),
            store,
        }
    }

    /// 认领一种任务表示；已锁定为另一模式时失败关闭。
    pub async fn claim(&self, mode: TaskMode) -> Result<(), String> {
        let mut chosen = self.chosen.lock().await;
        match *chosen {
            Some(existing) if existing != mode => Err(format!(
                "task mode already locked to '{}'; continue with that representation",
                existing.as_str()
            )),
            _ => {
                *chosen = Some(mode);
                Ok(())
            }
        }
    }

    /// 当前生效模式。
    pub async fn current(&self) -> Option<TaskMode> {
        *self.chosen.lock().await
    }
}
