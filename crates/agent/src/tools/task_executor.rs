//! 任务执行器接口：todo 与 dag 两种任务共享的上层边界。
//!
//! 任务计划一旦产出（线性清单或依赖图），就交给对应执行器推进到终态；
//! 主模型拿到的是执行摘要，不再逐项接管执行。

use async_trait::async_trait;

use crate::tools::plan_dag::DagRequest;
use crate::tools::todo_write::TodoItem;

/// 任务计划载荷：两种任务类型。
#[derive(Clone, Debug)]
pub enum TaskPlan {
    /// 线性清单（`todo_write`）。
    Todo(Vec<TodoItem>),
    /// 依赖图（`plan_dag`）。
    Dag(DagRequest),
}

/// 一次任务执行的结果摘要。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskRunOutcome {
    /// 返回给主模型的摘要文本。
    pub summary: String,
    /// 成功完成的项数。
    pub completed: usize,
    /// 失败的项数。
    pub failed: usize,
    /// 被跳过的项数。
    pub skipped: usize,
}

/// 任务执行器：把一份任务计划推进到终态。
///
/// 实现按任务类型注入（清单 / 依赖图），共享节点回合执行与状态持久化。
#[async_trait]
pub trait TaskExecutor: Send + Sync {
    /// 执行任务计划，返回摘要；`Err` 表示执行入口或整体失败。
    async fn run(&self, plan: TaskPlan) -> Result<TaskRunOutcome, String>;
}
