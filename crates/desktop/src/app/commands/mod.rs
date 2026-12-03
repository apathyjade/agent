//! IPC 命令集合。
//!
//! 桌面端只保留两类命令：通用协议代理 `rpc`，以及必须由窗口进程处理的
//! `set_window_position`。业务命令实现在 `agent-api`，经 `agent-server`
//! 以 JSON-RPC 暴露。

pub mod remote;
pub mod window;

pub use remote::*;
