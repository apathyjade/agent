#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use agent_lib::app::{cli::Cli, commands, remote, run, webview_guard};
use clap::Parser;
use tauri::Manager;

#[allow(clippy::disallowed_methods)]
pub fn main() {
    env_logger::init();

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

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let app_handle = app.handle().clone();
    webview_guard::install(app);
    let db_file = agent_core::db::repository::Database::default_db_path();
    let paths = agent_api::state::Paths {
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
