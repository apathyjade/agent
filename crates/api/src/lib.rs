//! tauri 无关的应用装配根与命令实现层。
//!
//! 这里承载 [`AppState`] 与各域命令的纯 Rust 实现：`desktop` 用
//! `#[tauri::command]` 包装它们，`agent-server` 用 JSON-RPC method 包装它们。
//! 本 crate 及其依赖都不认识 Tauri。

pub mod agents;
pub mod bootstrap;
pub mod clarification;
pub mod config;
pub mod dag_runner;
pub mod execution;
pub mod intent;
pub mod intent_plan;
pub mod lifecycle;
pub mod mcp;
pub mod memory;
pub mod model;
pub mod overview;
pub mod persona;
pub mod project;
pub mod project_env;
pub mod prompt;
pub mod prompt_registry;
pub mod provider;
pub mod provider_fetch;
pub mod session;
pub mod settings;
pub mod task_protocol;
pub mod task_runtime;
pub mod todo_runner;
pub mod skills;
pub mod state;
pub mod subagent_runner;
pub mod tool;
pub mod toolchain;
pub mod turn_harness;
pub mod turn_intent;
pub mod ui;
pub mod workflow;
