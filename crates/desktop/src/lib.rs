//! Tauri 外壳。
//!
//! 本模块只做一件事：把桌面端接到常驻 `agent-server` 上。业务实现在
//! `agent-api`，协议包装在 `agent-server`；这里不做决策，也不构造
//! `AppState`。

#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod app;
