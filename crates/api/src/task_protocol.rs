//! 任务协议提示片段：公共纪律 + 随模式替换的任务表示说明。
//!
//! 正文在提示词目录（`task_protocol.*`）里，本模块只负责拼接与工具名单。

use agent_core::prompts::{ids, PromptCatalog};
use agent_core::task_mode::TaskMode;

/// 拼接公共纪律与模式片段；正文来自提示词目录。
pub fn task_protocol_text(catalog: &PromptCatalog, mode: TaskMode) -> String {
    let mode_id = match mode {
        TaskMode::Auto => ids::TASK_PROTOCOL_AUTO,
        TaskMode::Todo => ids::TASK_PROTOCOL_TODO,
    };
    format!(
        "{}\n\n{}",
        catalog.get(ids::TASK_PROTOCOL_COMMON),
        catalog.get(mode_id)
    )
}

/// 该模式允许暴露的任务工具名单；auto 与 todo 相同。
pub fn allowed_task_tools(_mode: TaskMode) -> &'static [&'static str] {
    &["todo_write"]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> std::sync::Arc<PromptCatalog> {
        agent_core::prompts::builtin_catalog()
    }

    #[test]
    fn each_mode_fragment_names_its_tool() {
        let catalog = catalog();
        assert!(catalog.get(ids::TASK_PROTOCOL_TODO).contains("todo_write"));
        assert!(catalog.get(ids::TASK_PROTOCOL_AUTO).contains("todo_write"));
        assert!(!catalog.get(ids::TASK_PROTOCOL_AUTO).contains("plan_dag"));
    }

    #[test]
    fn common_fragment_forbids_unverified_done() {
        let common = catalog().get(ids::TASK_PROTOCOL_COMMON).to_string();
        assert!(common.contains("不得标记完成"));
        assert!(common.contains("完成前验证"));
        assert!(common.contains("未完成如实列出"));
    }

    #[test]
    fn allowed_task_tools_only_todo_write() {
        assert_eq!(allowed_task_tools(TaskMode::Todo), &["todo_write"]);
        assert_eq!(allowed_task_tools(TaskMode::Auto), &["todo_write"]);
    }

    #[test]
    fn fragment_matches_mode() {
        let catalog = catalog();
        let auto = task_protocol_text(&catalog, TaskMode::Auto);
        assert!(auto.contains(catalog.get(ids::TASK_PROTOCOL_COMMON)));
        assert!(auto.contains(catalog.get(ids::TASK_PROTOCOL_AUTO)));
        assert!(!auto.contains(catalog.get(ids::TASK_PROTOCOL_TODO)));

        let todo = task_protocol_text(&catalog, TaskMode::Todo);
        assert!(todo.contains(catalog.get(ids::TASK_PROTOCOL_TODO)));
        assert!(!todo.contains(catalog.get(ids::TASK_PROTOCOL_AUTO)));
    }
}
