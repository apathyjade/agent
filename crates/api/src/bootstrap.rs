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
    let trusted_configs = {
        let db = state.db.lock().await;
        let mut trusted = Vec::new();
        for config in mcp_configs {
            let hash = agent_features::mcp::trust::server_hash(&config);
            match db.get_mcp_trusted_server(&hash) {
                Ok(Some(_)) => trusted.push(config),
                Ok(None) => log::warn!(
                    "Skipping auto-connect for untrusted MCP server '{}'",
                    config.name
                ),
                Err(error) => log::warn!(
                    "Trust lookup failed for MCP server '{}': {error}",
                    config.name
                ),
            }
        }
        trusted
    };
    if let Err(error) = crate::mcp::purge_expired_mcp_audit_logs(state).await {
        log::warn!("MCP audit retention cleanup failed: {error}");
    }

    state.mcp.connect_all(&trusted_configs).await;

    state.lifecycle.load_config().await;

    if let Err(e) =
        agent_features::session::lifecycle::archiver::run_archive_check(&state.lifecycle).await
    {
        log::error!("Failed to run archive check: {}", e);
    }
}
