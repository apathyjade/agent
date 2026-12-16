//! 业务功能层：意图管理、MCP 接入、记忆、人格、会话生命周期、技能、
//! 工作区与工作流。
//!
//! 本层不依赖 `app`，也不直接依赖 Tauri——上层通过 IPC 命令调用它。

pub mod agents;
pub mod intent_management;
pub mod mcp;
pub mod memory;
pub mod overview;
pub mod persona;
pub mod prompts;
pub mod session;
pub mod skills;
pub mod workflow;
pub mod workspace;
