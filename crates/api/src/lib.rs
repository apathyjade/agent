//! tauri 无关的应用装配根与命令实现层。
//!
//! 这里承载 [`AppState`] 与各域命令的纯 Rust 实现：`desktop` 用
//! `#[tauri::command]` 包装它们，`agent-server` 用 JSON-RPC method 包装它们。
//! 本 crate 及其依赖都不认识 Tauri。

pub mod config;
pub mod intent_plan;
pub mod session;
pub mod state;
pub mod ui;
