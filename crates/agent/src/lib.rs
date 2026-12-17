//! agent 引擎层：工具循环、计划预览、工具实现、角色目录与工作流转换。
//!
//! 分层约束：本 crate 可以依赖 `agent-core`、`agent-llm`、`agent-runtime`，
//! 但不得反向被它们依赖。

pub mod agents_catalog;
pub mod clarify;
pub mod fast_loop;
pub mod orchestrator;
pub mod overview;
pub mod search;
pub mod tools;
pub mod workflow;
