#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use agent_lib::app::{commands, remote, webview_guard};
use tauri::Manager;

#[allow(clippy::disallowed_methods)]
pub fn main() {
    env_logger::init();

    let runtime = tokio::runtime::Runtime::new().unwrap_or_else(|e| {
        log::error!("Failed to create tokio runtime: {}", e);
        std::process::exit(1);
    });
    runtime.block_on(async {
        let result = tauri::Builder::default()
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
    let resource_dir = app.path().resource_dir()?;

    let remote_state =
        remote::RemoteState::connect_blocking(&resource_dir, env!("CARGO_PKG_VERSION"))?;
    let client = remote_state.client.clone();
    app.manage(remote_state);
    remote::spawn_event_pump(app_handle, client);
    log::info!("desktop connected to daemon");

    Ok(())
}
