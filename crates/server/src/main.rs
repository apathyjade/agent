//! `agent-server` 入口：stdio 上的 NDJSON + JSON-RPC。
//!
//! stdout 是协议通道，日志与诊断一律走 stderr；任何 `println!` 都会破坏帧流。
//! 每条请求都单独 `spawn`，因此一个耗时回合不会阻塞同一连接上的其他请求。

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::task::JoinSet;

use agent_api::config::default_config_dir;
use agent_api::state::{AppState, Paths};
use agent_core::db::repository::Database;
use agent_protocol::jsonrpc::{self, Message};

use agent_server::dispatch::Server;
use agent_server::sink::{ProtocolEventSink, StdoutLineWriter};

#[derive(Parser)]
#[command(name = "agent-server", about = "Standalone agent daemon speaking JSON-RPC")]
struct Args {
    /// 使用 stdin/stdout 通信（当前唯一实现）。
    #[arg(long, default_value_t = true)]
    stdio: bool,
    /// 命名管道名称；本阶段尚未实现。
    #[arg(long, value_name = "NAME")]
    pipe: Option<String>,
    /// 数据根目录；实际数据在 `<DIR>/agent`。
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
    /// 配置根目录；实际配置在 `<DIR>/agent`。
    #[arg(long, value_name = "DIR")]
    config_dir: Option<PathBuf>,
    /// 资源目录；缺省时用可执行文件所在目录。
    #[arg(long, value_name = "DIR")]
    resource_dir: Option<PathBuf>,
}

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .target(env_logger::Target::Stderr)
        .init();

    let args = Args::parse();
    if args.pipe.is_some() {
        eprintln!("error: --pipe is not implemented in this phase");
        return ExitCode::from(2);
    }

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: failed to start tokio runtime: {error}");
            return ExitCode::FAILURE;
        }
    };

    match runtime.block_on(run(args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let paths = resolve_paths(&args);
    let out = StdoutLineWriter::shared();
    let sink = Arc::new(ProtocolEventSink::new(out.clone()));
    let state = Arc::new(AppState::new(sink, paths)?);
    let server = Arc::new(Server::new(state, out.clone()));

    log::info!("agent-server listening on stdio");

    let mut reader = BufReader::new(tokio::io::stdin());
    let mut line = String::new();
    // 请求各自并发执行；EOF 时等它们全部落地再退出，避免丢掉最后一条响应。
    let mut tasks = JoinSet::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        let frame = line.trim_end_matches(['\r', '\n']);
        if frame.is_empty() {
            continue;
        }

        match jsonrpc::decode(frame) {
            Ok(message) => {
                let server = server.clone();
                let out = out.clone();
                tasks.spawn(async move {
                    if let Some(response) = server.handle(message).await {
                        out.write_line(jsonrpc::encode(&response));
                    }
                });
            }
            // 解析失败的帧没有可用的 id；按 JSON-RPC 惯例用 0 占位。
            Err(error) => out.write_line(jsonrpc::encode(&Message::Error { id: 0, error })),
        }
    }

    while tasks.join_next().await.is_some() {}
    log::info!("agent-server stdin closed, exiting");
    Ok(())
}

/// 把 CLI 参数翻译成装配根需要的三个目录。
///
/// `--data-dir` / `--config-dir` 是「根」，真正的数据/配置在 `<root>/agent`，
/// 与桌面端 `dirs::data_dir()/agent` 的结构保持一致。
fn resolve_paths(args: &Args) -> Paths {
    let data_dir = args.data_dir.as_ref().map_or_else(
        || {
            Database::default_db_path()
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."))
        },
        |root| root.join("agent"),
    );
    let config_dir = args
        .config_dir
        .as_ref()
        .map_or_else(default_config_dir, |root| root.join("agent"));
    let resource_dir = args.resource_dir.clone().unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."))
    });

    Paths {
        data_dir,
        config_dir,
        resource_dir,
    }
}
