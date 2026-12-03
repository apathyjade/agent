//! 命令层的运行环境视图：事件出口 + 资源目录。
//!
//! 命令实现曾经直接持有 `tauri::AppHandle` 来 emit 事件、解析资源目录。
//! 用 [`Ui`] 取代它之后，同一份实现既不依赖 Tauri，又能被 `desktop` 的
//! `#[tauri::command]` 与 `agent-server` 的方法分派共用。

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;

use agent_core::events::EventSink;

use crate::state::AppState;

/// 事件出口与资源目录的只读视图。
#[derive(Clone)]
pub struct Ui {
    /// 业务事件出口。
    pub events: Arc<dyn EventSink>,
    /// 打包资源目录。
    pub resource_dir: PathBuf,
}

impl Ui {
    /// 从应用状态构造。
    pub fn from_state(state: &AppState) -> Self {
        Self {
            events: state.events.clone(),
            resource_dir: state.paths.resource_dir.clone(),
        }
    }

    /// 投递一条事件。
    ///
    /// 保留原来的两参数调用习惯；会话/回合归属在本阶段仍为 `None`，
    /// 由 Phase B 的服务端事件帧补齐。
    pub fn emit<T: Serialize>(&self, topic: &str, payload: T) {
        let payload = serde_json::to_value(payload).unwrap_or(serde_json::Value::Null);
        self.events.emit(topic, None, None, payload);
    }
}
