use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::workflow_models::{TriggerDef, WorkflowDef, WorkflowInfo};

const PIPELINE_DIRS: &[&str] = &[".config/agent/workflows"];

pub fn default_workflow_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        for rel in PIPELINE_DIRS {
            dirs.push(home.join(rel));
        }
    }
    let config_dir = crate::paths::default_config_dir().join("workflows");
    if !dirs.iter().any(|dir| dir == &config_dir) {
        dirs.push(config_dir);
    }
    dirs
}

pub fn workflow_dirs_for(config_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        for rel in PIPELINE_DIRS {
            dirs.push(home.join(rel));
        }
    }
    let config_dir = config_dir.join("workflows");
    if !dirs.iter().any(|dir| dir == &config_dir) {
        dirs.push(config_dir);
    }
    dirs
}

pub fn scan_workflow_files() -> Result<Vec<(PathBuf, WorkflowDef)>> {
    Ok(scan_workflow_files_in(&default_workflow_dirs()))
}

pub fn scan_workflow_files_in(dirs: &[PathBuf]) -> Vec<(PathBuf, WorkflowDef)> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !is_workflow_file(&path) {
                continue;
            }
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            if !seen.insert(key) {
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

    results
}

fn is_workflow_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("yaml" | "yml")
    )
}

pub fn trigger_label(trigger: &TriggerDef) -> String {
    match trigger {
        TriggerDef::Manual => "manual".to_string(),
        TriggerDef::Cron { schedule } => format!("cron: {}", schedule),
        TriggerDef::FileWatch { path, pattern } => {
            format!("file_watch: {} ({})", path, pattern)
        }
    }
}

pub fn workflow_info(path: &Path, def: &WorkflowDef) -> WorkflowInfo {
    WorkflowInfo {
        name: def.name.clone(),
        description: def.description.clone(),
        step_count: def.steps.len(),
        file_path: path.to_string_lossy().to_string(),
        trigger: trigger_label(&def.trigger),
        next_run_at: None,
        last_run_status: None,
        last_run_at: None,
        paused: false,
    }
}

pub fn list_workflows() -> Result<Vec<WorkflowInfo>> {
    let workflows = scan_workflow_files()?;
    Ok(workflows
        .into_iter()
        .map(|(path, def)| workflow_info(&path, &def))
        .collect())
}
