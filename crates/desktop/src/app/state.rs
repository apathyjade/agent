//! 兼容壳：实现已迁至 `agent-api`。
//!
//! 保留此模块是为了让 `desktop` 内的 `crate::app::state::AppState` 引用不用
//! 全量改写；新代码应直接使用 `agent_api::state`。

pub use agent_api::state::*;
