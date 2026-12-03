//! 客户端与 agent-server 之间的协议类型。
//!
//! 本 crate 不依赖任何项目内 crate，也不依赖 tauri。

pub mod events;
pub mod initialize;
pub mod jsonrpc;
pub mod methods;

/// 协议版本。任何破坏性改动都要 +1。
pub const PROTOCOL_VERSION: u32 = 1;
