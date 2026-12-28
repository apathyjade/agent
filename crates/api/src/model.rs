use agent_core::error::{AppError, Result};
use agent_llm::catalog::ModelInfo;

use crate::state::AppState;

pub async fn get_models(state: &AppState) -> Result<Vec<ModelInfo>> {
    let config = state.config.lock().await;
    let providers = state.providers.lock().await;
    let models: Vec<ModelInfo> = config
        .resolved_model_configs()
        .into_iter()
        .filter(|model| providers.is_registered(&model.id))
        .map(|model| ModelInfo::from(&model))
        .collect();
    Ok(models)
}

pub async fn set_default_model(state: &AppState, provider: String, id: String) -> Result<()> {
    let mut config = state.config.lock().await;
    if !config.set_default_model_ref(&provider, &id) {
        return Err(AppError::NotFound(format!(
            "Model {} not found under provider {}",
            id, provider
        )));
    }
    config.save()?;
    drop(config);
    state.providers.lock().await.set_default_model_id(Some(&id));
    Ok(())
}

pub async fn get_default_model(state: &AppState) -> Result<Option<crate::config::ModelRef>> {
    let config = state.config.lock().await;
    Ok(config.default_model.clone())
}
