//! 工作流定义与扫描。
//!
//! 这两个模块原属 `features::workflow`，因 `orchestrator::pipeline_adapter`
//! 需要把 `WorkflowDef` 转成 `ExecutionPlan` 而下沉到引擎层；
//! `features::workflow::{models, scanner}` 保留同名转出。

pub mod models;
pub mod scanner;
