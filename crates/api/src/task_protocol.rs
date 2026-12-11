//! 任务协议提示片段：公共纪律 + 随模式替换的任务表示说明。

use agent_core::task_mode::TaskMode;

/// 与任务表示无关的公共纪律，两模式都必须遵守。
pub const TASK_PROTOCOL_COMMON: &str = "[Task protocol: common]\n\
- 先声明目标与完成标准，再开始任务。\n\
- 任务状态必须真实：没有验证证据不得标记完成。\n\
- 工具失败要如实上报；同一失败不要静默重试超过一次。\n\
- 写操作遵守审批与工作区约束。";

/// 强制线性清单。
pub const TASK_PROTOCOL_TODO: &str = "[Task protocol: todo]\n\
用 todo_write 维护任务清单：\n\
- 每次调用重写整张表；同一时刻只有一个 in_progress。\n\
- 完成一项立即标 completed；可增删项，但不得静默丢弃未完成项。";

/// 强制 DAG。
pub const TASK_PROTOCOL_DAG: &str = "[Task protocol: dag]\n\
动手前用 plan_dag 把目标拆成图：\n\
- edges 只表达真实的数据/顺序依赖，无环。\n\
- 只读节点可并行，写节点串行（除非按工作区分区）。\n\
- 每个节点写清 role、instruction、需要哪些上游结论。\n\
- 节点失败才重规划，不要每轮重建图。";

/// 由模型选择任务表示。
pub const TASK_PROTOCOL_AUTO: &str = "[Task protocol: auto]\n\
为本轮用户任务选择一种任务表示：\n\
- todo_write：单线推进、可边做边改、独立子任务 < 2。\n\
- plan_dag：≥ 2 个可独立推进的子任务，或 ≥ 3 个文件，或 ≥ 2 类角色可并发。\n\
规则：只用一种；首次任务工具调用后本轮锁定；拿不准用 todo_write。";

/// 按模式取出片段全文（公共纪律由调用方单独拼接）。
pub fn task_protocol_fragment(mode: TaskMode) -> &'static str {
    match mode {
        TaskMode::Auto => TASK_PROTOCOL_AUTO,
        TaskMode::Todo => TASK_PROTOCOL_TODO,
        TaskMode::Dag => TASK_PROTOCOL_DAG,
    }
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

    #[test]
    fn each_mode_fragment_names_its_tool() {
        assert!(TASK_PROTOCOL_TODO.contains("todo_write"));
        assert!(TASK_PROTOCOL_DAG.contains("plan_dag"));
        assert!(TASK_PROTOCOL_AUTO.contains("todo_write"));
        assert!(TASK_PROTOCOL_AUTO.contains("plan_dag"));
    }

    #[test]
    fn common_fragment_forbids_unverified_done() {
        assert!(TASK_PROTOCOL_COMMON.contains("不得标记完成"));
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
        assert_eq!(
            task_protocol_fragment(TaskMode::Dag),
            TASK_PROTOCOL_DAG
        );
        assert_eq!(
            task_protocol_fragment(TaskMode::Todo),
            TASK_PROTOCOL_TODO
        );
        assert_eq!(
            task_protocol_fragment(TaskMode::Auto),
            TASK_PROTOCOL_AUTO
        );
    }
}
