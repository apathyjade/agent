//! `agent-server`：常驻 agent 进程的协议实现。
//!
//! 本 crate 不依赖 tauri，也不链接桌面端资源；它只把 [`agent_api`] 的装配根
//! 接到 stdio 上的 JSON-RPC 帧流。

#[cfg(windows)]
pub mod pipe;

pub mod connection;
pub mod dispatch;
pub mod methods;
pub mod sink;
