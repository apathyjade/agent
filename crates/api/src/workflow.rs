use agent_core::error::{AppError, Result};

use crate::state::AppState;

pub use agent_features::workflow::models::{StepProgress, WorkflowInfo, WorkflowRunRecord};

pub async fn list_workflows(_state: &AppState) -> Result<Vec<WorkflowInfo>> {
    agent_features::workflow::scanner::list_workflows()
}

pub async fn run_workflow(state: &AppState, name: String) -> Result<String> {
    let workflows = agent_features::workflow::scanner::scan_workflow_files()?;
    let (path, workflow) = workflows
        .into_iter()
        .find(|(_, wf)| wf.name == name)
        .ok_or_else(|| AppError::NotFound(format!("Workflow '{}' not found", name)))?;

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

    let results = engine.run(&workflow).await?;

    let summary: Vec<String> = results
        .iter()
        .map(|(k, v)| format!("{}: {}", k, serde_json::to_string(v).unwrap_or_default()))
        .collect();

    let log_path = path.to_string_lossy().to_string();
    Ok(format!(
        "Workflow '{}' completed.\nFile: {}\nResults:\n{}",
        name,
        log_path,
        summary.join("\n")
    ))
}

pub async fn list_workflow_runs(state: &AppState) -> Result<Vec<WorkflowRunRecord>> {
    let db = state.db.lock().await;
    db.list_workflow_runs(50)
}

pub async fn pause_workflow_schedule(_state: &AppState, name: String) -> Result<()> {
    log::info!(
        "Workflow schedule pause requested for '{}' (not yet implemented)",
        name
    );
    Ok(())
}

pub async fn resume_workflow_schedule(_state: &AppState, name: String) -> Result<()> {
    log::info!(
        "Workflow schedule resume requested for '{}' (not yet implemented)",
        name
    );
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
