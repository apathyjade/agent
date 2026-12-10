//! 协议方法实现。
//!
//! 每个模块把一类协议方法翻译成 [`agent_api`] 的调用；参数校验与错误码映射
//! 都在这里完成，`dispatch` 只负责按方法名路由。

pub mod agents;
pub mod execution;
pub mod intent;
pub mod intent_plan;
pub mod lifecycle;
pub mod mcp;
pub mod memory;
pub mod model;
pub mod orchestrate;
pub mod params;
pub mod persona;
pub mod project;
pub mod project_env;
pub mod prompt;
pub mod provider;
pub mod session;
pub mod settings;
pub mod skills;
pub mod subagent;
pub mod tool;
pub mod toolchain;
pub mod workflow;
