//! 兼容壳：实现已迁至 `agent-api`。
//!
//! 保留此模块是为了让 `desktop` 内的 `crate::app::config::*` 引用不用全量
//! 改写；新代码应直接使用 `agent_api::config`。

pub use agent_api::config::*;
