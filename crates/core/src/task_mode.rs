//! 会话任务模式：LLM 自主选择（auto）或线性清单（todo）。

use serde::{Deserialize, Serialize};

/// 会话任务表示与调度模式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskMode {
    /// 由模型在本回合使用清单。
    #[default]
    Auto,
    /// 强制线性状态机任务清单。
    Todo,
}

impl TaskMode {
    /// 稳定的对外字符串（与数据库、IPC 取值一致）。
    pub fn as_str(self) -> &'static str {
        match self {
            TaskMode::Auto => "auto",
            TaskMode::Todo => "todo",
        }
    }

    /// 解析数据库或 IPC 传入的值；非法值返回 `None`。
    ///
    /// 历史值 `dag` 已收敛为 `todo`，兼容返回 [`TaskMode::Todo`]。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "auto" => Some(TaskMode::Auto),
            "todo" | "dag" => Some(TaskMode::Todo),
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
        assert_eq!(TaskMode::parse("dag"), Some(TaskMode::Todo));
        assert_eq!(TaskMode::parse("DAG"), None);
        assert_eq!(TaskMode::parse(""), None);
    }

    #[test]
    fn as_str_round_trips() {
        for mode in [TaskMode::Auto, TaskMode::Todo] {
            assert_eq!(TaskMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(TaskMode::Todo.as_str(), "todo");
        assert_eq!(TaskMode::Auto.as_str(), "auto");
    }
}
