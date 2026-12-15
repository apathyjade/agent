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
        TaskMode::Dag => ids::TASK_PROTOCOL_DAG,
    };
    format!(
        "{}\n\n{}",
        catalog.get(ids::TASK_PROTOCOL_COMMON),
        catalog.get(mode_id)
    )
}

/// 该模式允许暴露的任务工具名。
pub fn allowed_task_tools(mode: TaskMode) -> &'static [&'static str] {
    match mode {
        TaskMode::Auto => &["todo_write", "plan_dag"],
        TaskMode::Todo => &["todo_write"],
        TaskMode::Dag => &["plan_dag"],
    }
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
        assert!(catalog.get(ids::TASK_PROTOCOL_DAG).contains("plan_dag"));
        assert!(catalog.get(ids::TASK_PROTOCOL_AUTO).contains("todo_write"));
        assert!(catalog.get(ids::TASK_PROTOCOL_AUTO).contains("plan_dag"));
    }

    #[test]
    fn common_fragment_forbids_unverified_done() {
        assert!(catalog().get(ids::TASK_PROTOCOL_COMMON).contains("不得标记完成"));
    }

    #[test]
    fn manual_modes_expose_only_their_tool() {
        assert_eq!(allowed_task_tools(TaskMode::Todo), &["todo_write"]);
        assert_eq!(allowed_task_tools(TaskMode::Dag), &["plan_dag"]);
        assert_eq!(
            allowed_task_tools(TaskMode::Auto),
            &["todo_write", "plan_dag"]
        );
    }

    #[test]
    fn fragment_matches_mode() {
        let catalog = catalog();
        let auto = task_protocol_text(&catalog, TaskMode::Auto);
        assert!(auto.contains(catalog.get(ids::TASK_PROTOCOL_COMMON)));
        assert!(auto.contains(catalog.get(ids::TASK_PROTOCOL_AUTO)));
        assert!(!auto.contains(catalog.get(ids::TASK_PROTOCOL_DAG)));

        let dag = task_protocol_text(&catalog, TaskMode::Dag);
        assert!(dag.contains(catalog.get(ids::TASK_PROTOCOL_DAG)));
        assert!(!dag.contains(catalog.get(ids::TASK_PROTOCOL_TODO)));

        let todo = task_protocol_text(&catalog, TaskMode::Todo);
        assert!(todo.contains(catalog.get(ids::TASK_PROTOCOL_TODO)));
        assert!(!todo.contains(catalog.get(ids::TASK_PROTOCOL_DAG)));
    }
}
