#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//
// Note: the `windows_subsystem` attribute hides the console in release builds.
// Toolchain CLI output therefore requires a debug build (`cargo run -- toolchain status`).

use agent_lib::app::{cli::Cli, commands, remote, run, webview_guard};
use clap::Parser;
use tauri::Manager;

/// 启动桌面应用。
///
/// 初始化失败只会写日志：桌面进程没有可返回错误的调用方。
// `tauri::generate_context!` 展开出的代码会被 clippy 判为 unwrap/expect。
#[allow(clippy::disallowed_methods)]
pub fn main() {
    env_logger::init();

    // 带子命令时只跑 CLI（如 `agent toolchain status`），不启动窗口。
    let cli = Cli::parse();
    if cli.command.is_some() {
        if let Err(error) = run(cli) {
            log::error!("cli command failed: {error}");
            std::process::exit(1);
        }
        return;
    }

    let runtime = tokio::runtime::Runtime::new().unwrap_or_else(|e| {
        log::error!("Failed to create tokio runtime: {}", e);
        std::process::exit(1);
    });
    runtime.block_on(async {
        let result = tauri::Builder::default()
            .plugin(tauri_plugin_shell::init())
            .plugin(tauri_plugin_dialog::init())
            .setup(setup)
            .invoke_handler(tauri::generate_handler![
                commands::rpc,
                commands::window::set_window_position,
            ])
            .run(tauri::generate_context!());

        if let Err(error) = result {
            log::error!("error while running tauri application: {}", error);
        }
    });
}

/// Tauri 的同步启动钩子：连接常驻 daemon。
///
/// 桌面进程不构造 `AppState`：数据库与工具链的所有权只属于 daemon。
/// 连接失败直接让启动失败——静默退回进程内运行会变成双所有者。
fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let app_handle = app.handle().clone();
    // 先装导航兜底：dev server 掉线时页面显示可重试的本地兜底页，而不是
    // WebView2/Edge 自带的错误页。
    webview_guard::install(app);
    let db_file = agent_core::db::repository::Database::default_db_path();
    let paths = agent_api::state::Paths {
        // `<data_dir>/agent/agent.db` 的父目录，即 `<data_dir>/agent`。
        data_dir: db_file
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| std::path::PathBuf::from(".")),
        config_dir: agent_api::config::default_config_dir(),
        resource_dir: app.path().resource_dir()?,
    };

    let remote_state = remote::RemoteState::connect_blocking(&paths, env!("CARGO_PKG_VERSION"))?;
    let client = remote_state.client.clone();
    app.manage(remote_state);
    remote::spawn_event_pump(app_handle, client);
    log::info!("desktop connected to daemon");

    Ok(())
}
