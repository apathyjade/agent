//! 工作区检索（ripgrep 包装）。
//!
//! 实现已下沉到 `agent_engine::search`（引擎的 code_explorer worker 直接使用），
//! 此处保留同名转出。

pub use agent_engine::search::*;
