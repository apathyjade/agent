//! agent 引擎层：工具循环、编排器、工具实现、worker、critic 与工作流转换。
//!
//! 分层约束：本 crate 可以依赖 `agent-core`、`agent-llm`、`agent-runtime`，
//! 但不得反向被它们依赖。

pub mod critic;
pub mod fast_loop;
pub mod orchestrator;
pub mod search;
pub mod tools;
pub mod workflow;
pub mod workers;
