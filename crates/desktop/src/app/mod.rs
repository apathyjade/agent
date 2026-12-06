//! 应用装配层：把桌面端接到常驻 daemon 上。
//!
//! 业务能力在 `agent-api`，协议包装在 `agent-server`；这一层只负责连接、
//! 事件泵与窗口控制，不构造 `AppState`。

pub mod cli;
pub mod commands;
pub mod remote;
pub mod webview_guard;

use agent_core::error::Result;
use cli::{toolchain, Cli, Command};

/// 分发解析好的 CLI。没有子命令时启动桌面应用。
pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Some(Command::Toolchain { action }) => {
            let runtime = tokio::runtime::Runtime::new()?;
            runtime.block_on(toolchain::execute(action))
        }
        // 没有子命令时不做任何事：桌面窗口由 `main.rs` 直接启动。
        None => Ok(()),
    }
}
