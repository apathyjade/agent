pub mod toolchain;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "agent",
    version,
    about = "Agent — desktop AI client",
    long_about = "Run without a subcommand to start the desktop app.\n\
                  Use `agent toolchain` to manage local language runtimes from a terminal."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(visible_alias = "runtime")]
    Toolchain {
        #[command(subcommand)]
        action: toolchain::ToolchainAction,
    },
}
