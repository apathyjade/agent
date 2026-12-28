use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskMode {
    #[default]
    Auto,
    Todo,
    Dag,
}

impl TaskMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskMode::Auto => "auto",
            TaskMode::Todo => "todo",
            TaskMode::Dag => "dag",
        }
    }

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
        assert_eq!(TaskMode::Todo.as_str(), "todo");
        assert_eq!(TaskMode::Auto.as_str(), "auto");
        assert_eq!(TaskMode::Dag.as_str(), "dag");
    }
}
