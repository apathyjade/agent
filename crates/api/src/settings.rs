use std::collections::HashMap;

use agent_core::error::Result;

use crate::state::AppState;

pub async fn update_settings(state: &AppState, settings: HashMap<String, String>) -> Result<()> {
    let db = state.db.lock().await;
    for (key, value) in settings {
        db.set_setting(&key, &value)?;
        if key == "default_workspace" {
            let root = std::path::PathBuf::from(value.trim());
            let root = if root.is_dir() {
                root
            } else {
                crate::config::fallback_workspace_dir(&state.paths)
            };
            state.tools.lock().await.set_root(Some(root));
        }
    }
    Ok(())
}

pub async fn get_settings(state: &AppState) -> Result<HashMap<String, String>> {
    let db = state.db.lock().await;
    let rows = db.get_all_settings()?;
    Ok(rows.into_iter().map(|s| (s.key, s.value)).collect())
}
