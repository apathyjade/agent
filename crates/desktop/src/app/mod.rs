pub mod cli;
pub mod commands;
pub mod remote;
pub mod webview_guard;

use agent_core::error::Result;
use cli::{toolchain, Cli, Command};

pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Some(Command::Toolchain { action }) => {
            let runtime = tokio::runtime::Runtime::new()?;
            runtime.block_on(toolchain::execute(action))
        }
        None => Ok(()),
    }
}
