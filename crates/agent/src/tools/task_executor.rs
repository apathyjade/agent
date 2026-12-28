use async_trait::async_trait;

use crate::tools::plan_dag::DagRequest;
use crate::tools::todo_write::TodoItem;

#[derive(Clone, Debug)]
pub enum TaskPlan {
    Todo(Vec<TodoItem>),
    Dag(DagRequest),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskRunOutcome {
    pub summary: String,
    pub completed: usize,
    pub failed: usize,
    pub skipped: usize,
}

#[async_trait]
pub trait TaskExecutor: Send + Sync {
    async fn run(&self, plan: TaskPlan) -> Result<TaskRunOutcome, String>;
}
