use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;

use agent_core::events::EventSink;

use crate::state::AppState;

#[derive(Clone)]
pub struct Ui {
    pub events: Arc<dyn EventSink>,
    pub resource_dir: PathBuf,
}

impl Ui {
    pub fn from_state(state: &AppState) -> Self {
        Self {
            events: state.events.clone(),
            resource_dir: state.paths.resource_dir.clone(),
        }
    }

    pub fn emit<T: Serialize>(&self, topic: &str, payload: T) {
        let payload = serde_json::to_value(payload).unwrap_or(serde_json::Value::Null);
        self.events.emit(topic, None, None, payload);
    }
}
