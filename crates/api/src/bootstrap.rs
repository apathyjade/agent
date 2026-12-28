use crate::state::AppState;

pub async fn run(state: &AppState) {
    let export_result = {
        let db = state.db.lock().await;
        crate::memory::export_legacy_memories(&db, state.memory.global_config_dir())
    };
    if let Err(e) = export_result {
        log::warn!("legacy memory export failed: {e}");
    }
    let global_marker =
        agent_features::workspace::search::detect_global_marker(std::path::Path::new("/"));
    if let Err(e) = std::fs::write(
        std::env::temp_dir().join("agent_global_guard.txt"),
        format!("{:?}\n", global_marker),
    ) {
        log::warn!("global guard marker write failed: {e}");
    }
    if let Err(e) = state.persona.seed_defaults().await {
        log::error!("Failed to seed personas: {}", e);
    }

    state.toolchain.detect_all().await;

    let mcp_configs = {
        let config = state.config.lock().await;
        config.mcp_servers.clone()
    };
    state.mcp.connect_all(&mcp_configs).await;

    state.lifecycle.load_config().await;

    if let Err(e) =
        agent_features::session::lifecycle::archiver::run_archive_check(&state.lifecycle).await
    {
        log::error!("Failed to run archive check: {}", e);
    }
}
