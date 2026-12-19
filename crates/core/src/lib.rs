//! 基础设施层：错误、IPC 数据契约、事件出口、数据库与加密工具。
//!
//! 本 crate 不依赖任何其他项目内 crate，也不依赖 tauri——
//! 上层（runtime / llm / agent / features / server / desktop）都可以引用它。

pub mod clarify;
pub mod db;
pub mod error;
pub mod events;
pub mod ipc;
pub mod keychain;
pub mod llm_trace;
pub mod prompts;
pub mod task_mode;
pub mod tool_names;
pub mod util;
pub mod workflow_models;
pub mod workflow_scanner;
