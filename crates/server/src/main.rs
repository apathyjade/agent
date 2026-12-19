//! `agent-server` 入口：NDJSON + JSON-RPC 上的常驻 agent。
//!
//! 两种传输后端：`--stdio` 给测试与编辑器嵌入用，`--pipe` 给常驻 daemon 用。
//! stdout 只在 stdio 模式下是协议通道，日志与诊断一律走 stderr。
//!
//! 退出码：`2` 参数错误或传输不可用，`3` 同名管道已被占用。抢占管道名发生在
//! 打开数据库之前，因此第二个实例不会碰同一个 SQLite 文件。

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use tokio::io::BufReader;

use agent_api::config::default_config_dir;
use agent_api::state::{AppState, Paths};
use agent_core::db::repository::Database;

use agent_server::connection;
use agent_server::dispatch::Server;
use agent_server::sink::{BroadcastWriter, ProtocolEventSink, StdoutLineWriter, HISTORY_CAPACITY};

#[derive(Parser)]
#[command(
    name = "agent-server",
    about = "Standalone agent daemon speaking JSON-RPC"
)]
struct Args {
    /// 使用 stdin/stdout 通信。
    #[arg(long, conflicts_with = "pipe")]
    stdio: bool,
    /// 监听命名管道 `<NAME>`。
    #[arg(long, value_name = "NAME")]
    pipe: Option<String>,
    /// 启动后运行后台初始化；`--pipe` 默认开启，`--stdio` 默认关闭。
    #[arg(long)]
    bootstrap: bool,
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

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: failed to start tokio runtime: {error}");
            return ExitCode::FAILURE;
        }
    };

    match runtime.block_on(run(args)) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let paths = resolve_paths(&args);
    if args.stdio {
        return run_stdio(paths, bootstrap_enabled(args.bootstrap, false)).await;
    }
    match args.pipe {
        Some(name) => run_pipe(name, paths, bootstrap_enabled(args.bootstrap, true)).await,
        None => {
            eprintln!("error: pick a transport: --stdio or --pipe <NAME>");
            Ok(ExitCode::from(2))
        }
    }
}

/// 是否运行后台初始化：`--bootstrap` 显式开启，pipe 默认开启；环境变量可强制关闭。
fn bootstrap_enabled(explicit: bool, default_on: bool) -> bool {
    if std::env::var_os("AGENT_SERVER_NO_BOOTSTRAP").is_some() {
        return false;
    }
    explicit || default_on
}

/// stdio 后端：一条连接，出口就是 stdout。
async fn run_stdio(paths: Paths, bootstrap: bool) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let out = StdoutLineWriter::shared();
    let sink = Arc::new(ProtocolEventSink::new(out.clone(), HISTORY_CAPACITY));
    let state = AppState::new_shared(sink.clone(), paths)?;
    state.spawn_agents_watcher();
    state.spawn_prompts_watcher();
    spawn_bootstrap(&state, bootstrap);
    // 退出前取消仍在跑的子代理任务，避免后台回合继续写库。
    let background = state.background.clone();
    let shell_processes = state.shell_processes.clone();
    let server = Arc::new(Server::new(state, sink));

    log::info!("agent-server listening on stdio");

    let reader = BufReader::new(tokio::io::stdin());
    connection::serve_stream(server, reader, out).await?;
    background.cancel_all();
    shell_processes.kill_all().await;
    log::info!("agent-server stdin closed, exiting");
    Ok(ExitCode::SUCCESS)
}

/// 命名管道后端：先抢管道名，再开库；抢不到直接以 3 退出。
#[cfg(windows)]
async fn run_pipe(
    name: String,
    paths: Paths,
    bootstrap: bool,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    use agent_server::pipe;

    let listener = match pipe::listen(name.clone()) {
        Ok(listener) => listener,
        Err(error) if pipe::is_already_serving(&error) => {
            eprintln!("another agent-server is already serving {name}");
            return Ok(ExitCode::from(3));
        }
        Err(error) => return Err(error.into()),
    };

    let hub = BroadcastWriter::new();
    let out: Arc<dyn agent_server::sink::LineWriter> = hub.clone();
    let sink = Arc::new(ProtocolEventSink::new(out, HISTORY_CAPACITY));
    let state = AppState::new_shared(sink.clone(), paths)?;
    state.spawn_agents_watcher();
    state.spawn_prompts_watcher();
    spawn_bootstrap(&state, bootstrap);
    // 退出前取消仍在跑的子代理任务，避免后台回合继续写库。
    let background = state.background.clone();
    let shell_processes = state.shell_processes.clone();
    let server = Arc::new(Server::new(state, sink));

    log::info!("agent-server listening on {name}");
    let shutdown = async {
        match tokio::signal::ctrl_c().await {
            Ok(()) => log::info!("received shutdown signal"),
            Err(error) => log::warn!("failed to listen for shutdown signal: {error}"),
        }
    };
    listener.serve_with_shutdown(server, hub, shutdown).await?;
    background.cancel_all();
    shell_processes.kill_all().await;
    log::info!("agent-server stopped");
    Ok(ExitCode::SUCCESS)
}

#[cfg(not(windows))]
async fn run_pipe(
    _name: String,
    _paths: Paths,
    _bootstrap: bool,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    eprintln!("error: pipe transport is only supported on windows");
    Ok(ExitCode::from(2))
}

/// 后台初始化不阻塞监听：daemon 先对外可用，订阅与探测在后台完成。
fn spawn_bootstrap(state: &Arc<AppState>, enabled: bool) {
    if !enabled {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        agent_api::bootstrap::run(&state).await;
    });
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
