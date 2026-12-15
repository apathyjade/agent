//! 计划预览层：把目标转成计划（供确认前预览与步骤装配）。
//!
//! 子模块职责：
//! - `planner`：自然语言目标 → `ExecutionPlan`；
//! - `pipeline_adapter`：YAML 工作流 → 计划（规划器模板使用）。

pub mod pipeline_adapter;
pub mod plan_error;
pub mod plan_types;
pub mod planner;

pub use plan_types::*;
