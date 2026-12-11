//! 会话任务模式：LLM 自主选择（auto）、线性清单（todo）或图调度（dag）。

use serde::{Deserialize, Serialize};

/// 会话任务表示与调度模式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskMode {
    /// 由模型在本回合选择用清单还是 DAG。
    #[default]
    Auto,
    /// 强制线性状态机任务清单。
    Todo,
    /// 强制有依赖的 DAG 调度。
    Dag,
}

impl TaskMode {
    /// 稳定的对外字符串（与数据库、IPC 取值一致）。
    pub fn as_str(self) -> &'static str {
        match self {
            TaskMode::Auto => "auto",
            TaskMode::Todo => "todo",
            TaskMode::Dag => "dag",
        }
    }

    /// 解析数据库或 IPC 传入的值；非法值返回 `None`。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "auto" => Some(TaskMode::Auto),
            "todo" => Some(TaskMode::Todo),
            "dag" => Some(TaskMode::Dag),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_known_modes_only() {
        assert_eq!(TaskMode::parse("auto"), Some(TaskMode::Auto));
        assert_eq!(TaskMode::parse(" todo "), Some(TaskMode::Todo));
        assert_eq!(TaskMode::parse("dag"), Some(TaskMode::Dag));
        assert_eq!(TaskMode::parse("DAG"), None);
        assert_eq!(TaskMode::parse(""), None);
    }

    #[test]
    fn as_str_round_trips() {
        for mode in [TaskMode::Auto, TaskMode::Todo, TaskMode::Dag] {
            assert_eq!(TaskMode::parse(mode.as_str()), Some(mode));
        }
    }
}
