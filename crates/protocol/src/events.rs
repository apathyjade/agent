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
}
