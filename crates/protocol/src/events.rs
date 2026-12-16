//! 推送给客户端的进度与日志负载类型。
//!
//! 这些类型的字段即 wire 格式，前端已依赖；改动字段名要同步前端。

use serde::{Deserialize, Serialize};

/// 后台 shell 进程状态变化事件名；payload 为 `{ id, status }`。
pub const SHELL_PROCESS_CHANGED: &str = "shell_process_changed";

/// 会话分支合并回基线分支事件名；payload 含目标分支、来源分支、基线与合并提交及改动路径。
pub const BRANCH_MERGED: &str = "branch_merged";

/// 执行日志条目（发送到前端用于调试）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionLogEntry {
    pub timestamp: String,
    /// 取值：`info` | `warn` | `error` | `debug`
    pub level: String,
    /// 取值：`intent` | `planner` | `execution` | `runtime`
    pub step: String,
    pub message: String,
    #[serde(default)]
    pub detail: Option<String>,
}

impl ExecutionLogEntry {
    /// 用当前时间构造一条日志条目，`detail` 默认为空。
    pub fn new(level: &str, step: &str, message: String) -> Self {
        Self {
            timestamp: chrono::Utc::now().to_rfc3339(),
            level: level.to_string(),
            step: step.to_string(),
            message,
            detail: None,
        }
    }

    /// 附加结构化细节（例如错误栈或参数快照）。
    pub fn with_detail(mut self, detail: String) -> Self {
        self.detail = Some(detail);
        self
    }
}

/// 执行进度事件（通过 Tauri event 发送到前端）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanProgressEvent {
    pub plan_id: String,
    pub session_id: String,
    pub event_type: String,
    pub step_index: Option<usize>,
    pub step_label: Option<String>,
    pub result_summary: Option<String>,
    pub error: Option<String>,
    pub total_steps: usize,
    pub completed_steps: usize,
}

impl PlanProgressEvent {
    /// 构造一个进度事件骨架。
    ///
    /// 计划与步骤标识、事件类型、进度计数是每个事件都要带的公共部分；
    /// 步骤序号、标签、结果摘要与错误信息用构建方法按需补充。
    pub fn new(
        plan_id: impl Into<String>,
        session_id: impl Into<String>,
        event_type: impl Into<String>,
        total_steps: usize,
        completed_steps: usize,
    ) -> Self {
        Self {
            plan_id: plan_id.into(),
            session_id: session_id.into(),
            event_type: event_type.into(),
            step_index: None,
            step_label: None,
            result_summary: None,
            error: None,
            total_steps,
            completed_steps,
        }
    }

    /// 附加步骤序号（从 0 开始）。
    pub fn with_step_index(mut self, index: usize) -> Self {
        self.step_index = Some(index);
        self
    }

    /// 附加步骤标签。
    pub fn with_step_label(mut self, label: impl Into<String>) -> Self {
        self.step_label = Some(label.into());
        self
    }

    /// 附加结果摘要。
    pub fn with_result_summary(mut self, summary: impl Into<String>) -> Self {
        self.result_summary = Some(summary.into());
        self
    }

    /// 附加错误信息。
    pub fn with_error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_log_entry_round_trips() {
        let entry = ExecutionLogEntry {
            timestamp: "2026-12-03T00:00:00Z".into(),
            level: "info".into(),
            step: "execution".into(),
            message: "调用工具".into(),
            detail: Some("参数快照".into()),
        };
        let json = serde_json::to_string(&entry).unwrap();
        let back: ExecutionLogEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back.level, entry.level);
        assert_eq!(back.detail, entry.detail);
    }

    #[test]
    fn plan_progress_event_builder_keeps_fields_absent() {
        let event = PlanProgressEvent::new("p1", "s1", "step_started", 3, 1);
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["plan_id"], serde_json::json!("p1"));
        assert_eq!(value["total_steps"], serde_json::json!(3));
        assert!(value["step_index"].is_null());
    }
}
