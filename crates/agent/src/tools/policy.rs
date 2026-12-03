//! 工具调用策略的对外入口。
//!
//! 实现已下沉到 `agent_llm::tool_policy`（它依赖 `llm::provider` 的流式类型，
//! 放在 `llm` 里才能避免 `agent` ↔ `llm` 的循环依赖）。此处保留同名转出，
//! 让 `agent` 内部调用点零改动。

pub use agent_llm::tool_policy::*;
