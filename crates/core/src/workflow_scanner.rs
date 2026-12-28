use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::workflow_models::{TriggerDef, WorkflowDef, WorkflowInfo};

const PIPELINE_DIRS: &[&str] = &[".config/agent/workflows"];

pub fn scan_workflow_files() -> Result<Vec<(PathBuf, WorkflowDef)>> {
    let mut results = Vec::new();

    let Some(home) = dirs::home_dir() else {
        return Ok(results);
    };

    for rel in PIPELINE_DIRS {
        let dir = home.join(rel);
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !is_workflow_file(&path) {
                continue;
            }

            let content = match std::fs::read_to_string(&path) {
                Ok(content) => content,
                Err(e) => {
                    log::warn!("Failed to read workflow file '{}': {}", path.display(), e);
                    continue;
                }
            };

            match serde_yaml::from_str::<WorkflowDef>(&content) {
                Ok(wf) => results.push((path, wf)),
                Err(e) => log::warn!("Failed to parse workflow YAML '{}': {}", path.display(), e),
            }
        }
    }

    Ok(results)
}

fn is_workflow_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("yaml" | "yml")
    )
}

pub fn list_workflows() -> Result<Vec<WorkflowInfo>> {
    let workflows = scan_workflow_files()?;
    let infos = workflows
        .into_iter()
        .map(|(path, def)| WorkflowInfo {
            name: def.name.clone(),
            description: def.description.clone(),
            step_count: def.steps.len(),
            file_path: path.to_string_lossy().to_string(),
            trigger: match &def.trigger {
                TriggerDef::Manual => "manual".to_string(),
                TriggerDef::Cron { schedule } => format!("cron: {}", schedule),
                TriggerDef::FileWatch { path, pattern } => {
                    format!("file_watch: {} ({})", path, pattern)
                }
            },
            next_run_at: None,
            last_run_status: None,
            last_run_at: None,
        })
        .collect();
    Ok(infos)
}
