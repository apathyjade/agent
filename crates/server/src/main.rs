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
    #[arg(long, conflicts_with = "pipe")]
    stdio: bool,
    #[arg(long, value_name = "NAME")]
    pipe: Option<String>,
    #[arg(long)]
    bootstrap: bool,
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
    #[arg(long, value_name = "DIR")]
    config_dir: Option<PathBuf>,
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

fn bootstrap_enabled(explicit: bool, default_on: bool) -> bool {
    if std::env::var_os("AGENT_SERVER_NO_BOOTSTRAP").is_some() {
        return false;
    }
    explicit || default_on
}

async fn run_stdio(paths: Paths, bootstrap: bool) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let guard_endpoint = std::env::var("AGENT_SERVER_STDIO_GUARD_ENDPOINT")
        .unwrap_or_else(|_| agent_protocol::initialize::default_pipe_name());
    if let Ok(client) = agent_client::Client::connect_pipe(&guard_endpoint).await {
        drop(client);
        eprintln!(
            "another agent-server is already serving {guard_endpoint}; use the local IPC endpoint instead of --stdio"
        );
        return Ok(ExitCode::from(3));
    }
    let out = StdoutLineWriter::shared();
    let sink = Arc::new(ProtocolEventSink::new(out.clone(), HISTORY_CAPACITY));
    let state = AppState::new_shared(sink.clone(), paths)?;
    state.spawn_agents_watcher();
    state.spawn_prompts_watcher();
    state.spawn_workflow_scheduler();
    state.spawn_lifecycle_scheduler();
    spawn_bootstrap(&state, bootstrap);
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
    state.spawn_workflow_scheduler();
    state.spawn_lifecycle_scheduler();
    spawn_bootstrap(&state, bootstrap);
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

fn spawn_bootstrap(state: &Arc<AppState>, enabled: bool) {
    if !enabled {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        agent_api::bootstrap::run(&state).await;
    });
}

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
