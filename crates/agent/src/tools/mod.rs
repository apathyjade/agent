//! 内置工具实现与工具注册表。
//!
//! 每个工具实现 [`rig::tool::Tool`]（唯一编写形态），由 `convert` 转成
//! [`rig::tool::DynamicTool`]（唯一运行时形态），再由 `registry` 统一注册。

pub mod approval;
pub mod ask_user;
pub mod base;
pub mod convert;
pub mod fetch;
pub mod now;
pub mod plan_dag;
pub mod policy;
pub mod project_overview;
pub mod registry;
pub mod remember;
pub mod rig_tools;
pub mod shell;
pub mod shell_control;
pub mod shell_process;
pub mod subagent;
pub mod task;
pub mod task_executor;
pub mod todo_write;
pub mod toolchain_status;
