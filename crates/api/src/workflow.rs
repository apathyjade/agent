use std::path::PathBuf;
use std::sync::Arc;

use chrono::{DateTime, Utc};

use agent_core::error::{AppError, Result};
use agent_core::workflow_models::{TriggerDef, WorkflowDef};
use agent_core::workflow_scanner::{scan_workflow_files_in, workflow_dirs_for, workflow_info};
use agent_core::workflow_schedule::{expand_home, matches_file_watch};

use crate::state::AppState;

pub use agent_features::workflow::models::{StepProgress, WorkflowInfo, WorkflowRunRecord};

const PAUSED_SCHEDULES_KEY: &str = "workflow_paused_schedules";

pub async fn list_workflows(state: &AppState) -> Result<Vec<WorkflowInfo>> {
    let workflows = scan_workflow_files_in(&workflow_dirs_for(&state.paths.config_dir));
    let now = Utc::now();
    let db = state.db.lock().await;
    let mut infos = Vec::with_capacity(workflows.len());
    for (path, def) in workflows {
        let mut info = workflow_info(&path, &def);
        info.paused = state.workflow_scheduler.is_paused(&def.name);
        info.next_run_at = state.workflow_scheduler.next_run_at(&def, now);
        if let Some(run) = db.latest_workflow_run(&def.name)? {
            info.last_run_status = Some(run.status);
            info.last_run_at = run.finished_at.or(Some(run.started_at));
        }
        infos.push(info);
    }
    Ok(infos)
}

async fn execute_workflow(state: &AppState, workflow: &WorkflowDef) -> Result<String> {
    let (event_tx, mut event_rx) = tokio::sync::mpsc::channel::<StepProgress>(100);

    tokio::spawn(async move {
        while let Some(progress) = event_rx.recv().await {
            log::info!(
                "Step '{}' status: {} (duration: {:?})",
                progress.step_id,
                progress.status,
                progress.duration_ms,
            );
        }
    });

    let (workflow_vars, workflow_secrets) = {
        let config = state.config.lock().await;
        (
            config.workflow_vars.clone(),
            config.workflow_secrets.clone(),
        )
    };

    let engine = agent_features::workflow::PipelineEngine::new(
        state.tools.clone(),
        state.db.clone(),
        state.providers.clone(),
        event_tx,
    )
    .with_resolver(state.tool_resolver.clone())
    .with_vars(workflow_vars)
    .with_secrets(workflow_secrets);

    let (run_id, _results) = engine.run_with_id(workflow).await?;
    Ok(run_id)
}

async fn execute_workflow_by_name(state: &AppState, name: &str) -> Result<String> {
    let workflows = scan_workflow_files_in(&workflow_dirs_for(&state.paths.config_dir));
    let (path, workflow) = workflows
        .into_iter()
        .find(|(_, workflow)| workflow.name == name)
        .ok_or_else(|| AppError::NotFound(format!("Workflow '{}' not found", name)))?;

    let run_id = execute_workflow(state, &workflow).await?;
    log::info!(
        "Workflow '{}' completed from {} with run id {}",
        name,
        path.display(),
        run_id
    );
    Ok(run_id)
}

pub async fn run_workflow(state: &AppState, name: String) -> Result<String> {
    execute_workflow_by_name(state, &name).await
}

fn collect_file_watch_roots(workflows: &[(PathBuf, WorkflowDef)]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for (_, def) in workflows {
        if let TriggerDef::FileWatch { path, .. } = &def.trigger {
            let root = expand_home(path);
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
    }
    roots
}

pub async fn scheduler_tick(state: &Arc<AppState>) {
    let workflows = scan_workflow_files_in(&workflow_dirs_for(&state.paths.config_dir));
    let roots = collect_file_watch_roots(&workflows);
    state.workflow_scheduler.sync_file_watchers(&roots);

    let defs: Vec<WorkflowDef> = workflows
        .into_iter()
        .map(|(_, workflow)| workflow)
        .collect();
    let due = state.workflow_scheduler.collect_due_cron(&defs, Utc::now());
    for name in due {
        let state = state.clone();
        tokio::spawn(async move {
            match execute_workflow_by_name(&state, &name).await {
                Ok(run_id) => log::info!(
                    "Scheduled workflow '{}' completed with run id {}",
                    name,
                    run_id
                ),
                Err(error) => log::warn!("Scheduled workflow '{}' failed: {}", name, error),
            }
        });
    }
}

pub async fn run_due_cron_at(state: &AppState, now: DateTime<Utc>) -> Vec<String> {
    let workflows = scan_workflow_files_in(&workflow_dirs_for(&state.paths.config_dir));
    let defs: Vec<WorkflowDef> = workflows
        .into_iter()
        .map(|(_, workflow)| workflow)
        .collect();
    let due = state.workflow_scheduler.collect_due_cron(&defs, now);
    for name in &due {
        match execute_workflow_by_name(state, name).await {
            Ok(run_id) => log::info!(
                "Scheduled workflow '{}' completed with run id {}",
                name,
                run_id
            ),
            Err(error) => log::warn!("Scheduled workflow '{}' failed: {}", name, error),
        }
    }
    due
}

pub fn matched_file_watch_workflows(state: &AppState, changed: &[PathBuf]) -> Vec<String> {
    if changed.is_empty() {
        return Vec::new();
    }
    let workflows = scan_workflow_files_in(&workflow_dirs_for(&state.paths.config_dir));
    let mut matched = Vec::new();
    for (_, def) in workflows {
        if state.workflow_scheduler.is_paused(&def.name) {
            continue;
        }
        if let TriggerDef::FileWatch { path, pattern } = &def.trigger {
            if changed
                .iter()
                .any(|changed_path| matches_file_watch(path, pattern, changed_path))
            {
                matched.push(def.name);
            }
        }
    }
    matched
}

pub fn dispatch_file_watch_events(state: &Arc<AppState>, changed: &[PathBuf]) {
    for name in matched_file_watch_workflows(state, changed) {
        let state = state.clone();
        tokio::spawn(async move {
            match execute_workflow_by_name(&state, &name).await {
                Ok(run_id) => log::info!(
                    "File-watch workflow '{}' completed with run id {}",
                    name,
                    run_id
                ),
                Err(error) => log::warn!("File-watch workflow '{}' failed: {}", name, error),
            }
        });
    }
}

pub async fn run_file_watch_events(state: &AppState, changed: &[PathBuf]) -> Vec<String> {
    let matched = matched_file_watch_workflows(state, changed);
    for name in &matched {
        match execute_workflow_by_name(state, name).await {
            Ok(run_id) => log::info!(
                "File-watch workflow '{}' completed with run id {}",
                name,
                run_id
            ),
            Err(error) => log::warn!("File-watch workflow '{}' failed: {}", name, error),
        }
    }
    matched
}

pub async fn list_workflow_runs(state: &AppState) -> Result<Vec<WorkflowRunRecord>> {
    let db = state.db.lock().await;
    db.list_workflow_runs(50)
}

async fn persist_paused_schedules(state: &AppState) -> Result<()> {
    let names = state.workflow_scheduler.paused_names();
    let raw = serde_json::to_string(&names)?;
    let db = state.db.lock().await;
    db.set_setting(PAUSED_SCHEDULES_KEY, &raw)?;
    Ok(())
}

pub async fn pause_workflow_schedule(state: &AppState, name: String) -> Result<()> {
    state.workflow_scheduler.pause(&name);
    persist_paused_schedules(state).await?;
    log::info!("Workflow schedule paused for '{}'", name);
    Ok(())
}

pub async fn resume_workflow_schedule(state: &AppState, name: String) -> Result<()> {
    state.workflow_scheduler.resume(&name);
    persist_paused_schedules(state).await?;
    log::info!("Workflow schedule resumed for '{}'", name);
    Ok(())
}

pub async fn get_workflow_run_detail(state: &AppState, id: String) -> Result<WorkflowRunRecord> {
    let db = state.db.lock().await;
    db.get_workflow_run(&id)?
        .ok_or_else(|| AppError::NotFound(format!("Workflow run '{}' not found", id)))
}

pub async fn set_workflow_var(state: &AppState, key: String, value: String) -> Result<()> {
    let mut config = state.config.lock().await;
    config.workflow_vars.insert(key, value);
    config.save()?;
    Ok(())
}

pub async fn delete_workflow_var(state: &AppState, key: String) -> Result<()> {
    let mut config = state.config.lock().await;
    config.workflow_vars.remove(&key);
    config.save()?;
    Ok(())
}

pub async fn list_workflow_vars(
    state: &AppState,
) -> Result<std::collections::HashMap<String, String>> {
    let config = state.config.lock().await;
    Ok(config.workflow_vars.clone())
}

pub async fn set_workflow_secret(state: &AppState, key: String, value: String) -> Result<()> {
    let mut config = state.config.lock().await;
    config.workflow_secrets.insert(key, value);
    config.save()?;
    Ok(())
}

pub async fn delete_workflow_secret(state: &AppState, key: String) -> Result<()> {
    let mut config = state.config.lock().await;
    config.workflow_secrets.remove(&key);
    config.save()?;
    Ok(())
}

pub async fn list_workflow_secrets(state: &AppState) -> Result<Vec<String>> {
    let config = state.config.lock().await;
    Ok(config.workflow_secrets.keys().cloned().collect())
}

pub async fn generate_workflow(state: &AppState, description: String) -> Result<String> {
    let yaml = {
        let providers = state.providers.lock().await;
        let mid = providers.default_model_id();
        if mid.is_empty() {
            return Err(AppError::Provider(
                "No default model configured".to_string(),
            ));
        }
        let provider = providers.get(mid)?;

        let system_prompt = state
            .prompt_catalog()
            .get(agent_core::prompts::ids::WORKFLOW_GENERATE)
            .to_string();

        provider.prompt(&system_prompt, &description, None).await
    }?;

    if let Some(home) = dirs::home_dir() {
        let dir = home.join(".config").join("agent").join("workflows");
        std::fs::create_dir_all(&dir)?;
        let file_name = format!(
            "ai-generated-{}.yaml",
            chrono::Utc::now().format("%Y%m%d-%H%M%S")
        );
        let path = dir.join(&file_name);
        std::fs::write(&path, &yaml)?;
        Ok(format!(
            "Workflow saved to: {}\n\n```yaml\n{}\n```",
            path.display(),
            yaml
        ))
    } else {
        Err(AppError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Home directory not found",
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Paths;
    use agent_core::events::RecordingSink;
    use chrono::Duration;

    fn test_state(dir: &std::path::Path) -> AppState {
        let paths = Paths {
            data_dir: dir.join("data"),
            config_dir: dir.join("config"),
            resource_dir: dir.join("resource"),
        };
        AppState::new(Arc::new(RecordingSink::default()), paths).expect("AppState should build")
    }

    #[tokio::test]
    async fn cron_workflow_triggers_and_pause_blocks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let workflows_dir = dir.path().join("config").join("workflows");
        std::fs::create_dir_all(&workflows_dir).expect("create workflows dir");
        std::fs::write(
            workflows_dir.join("cron-flow.yaml"),
            "name: cron-flow\ntrigger:\n  type: cron\n  schedule: \"* * * * *\"\nsteps:\n  - type: condition\n    id: gate\n    condition: \"true\"\n",
        )
        .expect("write workflow");
        let state = test_state(dir.path());
        let base = Utc::now();

        let due = run_due_cron_at(&state, base).await;
        assert_eq!(due, vec!["cron-flow".to_string()]);
        {
            let db = state.db.lock().await;
            let runs = db.list_workflow_runs(10).expect("list runs");
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].trigger_type, "cron");
            assert_eq!(runs[0].status, "completed");
        }

        pause_workflow_schedule(&state, "cron-flow".to_string())
            .await
            .expect("pause");
        let due = run_due_cron_at(&state, base + Duration::seconds(60)).await;
        assert!(due.is_empty());

        let workflows = list_workflows(&state).await.expect("list workflows");
        let workflow = workflows
            .iter()
            .find(|workflow| workflow.name == "cron-flow")
            .expect("workflow listed");
        assert!(workflow.paused);
        assert!(workflow.next_run_at.is_none());
        assert_eq!(workflow.last_run_status.as_deref(), Some("completed"));
        assert!(workflow.last_run_at.is_some());

        resume_workflow_schedule(&state, "cron-flow".to_string())
            .await
            .expect("resume");
        let due = run_due_cron_at(&state, base + Duration::seconds(120)).await;
        assert_eq!(due, vec!["cron-flow".to_string()]);
        let db = state.db.lock().await;
        let runs = db.list_workflow_runs(10).expect("list runs");
        assert_eq!(runs.len(), 2);
    }

    #[tokio::test]
    async fn file_watch_workflow_triggers_on_matching_change() {
        let dir = tempfile::tempdir().expect("tempdir");
        let watched = dir.path().join("watched");
        std::fs::create_dir_all(&watched).expect("create watched dir");
        let workflows_dir = dir.path().join("config").join("workflows");
        std::fs::create_dir_all(&workflows_dir).expect("create workflows dir");
        let yaml = format!(
            "name: watch-flow\ntrigger:\n  type: file_watch\n  path: '{}'\n  pattern: '*.txt'\nsteps:\n  - type: condition\n    id: gate\n    condition: 'true'\n",
            watched.display()
        );
        std::fs::write(workflows_dir.join("watch-flow.yaml"), yaml).expect("write workflow");
        let state = test_state(dir.path());

        let matched = run_file_watch_events(&state, &[watched.join("note.md")]).await;
        assert!(matched.is_empty());
        let matched = run_file_watch_events(&state, &[watched.join("note.txt")]).await;
        assert_eq!(matched, vec!["watch-flow".to_string()]);
        {
            let db = state.db.lock().await;
            let runs = db.list_workflow_runs(10).expect("list runs");
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].trigger_type, "file_watch");
            assert_eq!(runs[0].status, "completed");
        }

        pause_workflow_schedule(&state, "watch-flow".to_string())
            .await
            .expect("pause");
        let matched = run_file_watch_events(&state, &[watched.join("other.txt")]).await;
        assert!(matched.is_empty());
    }
}
