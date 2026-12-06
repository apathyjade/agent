//! 模型配置的纯 Rust 实现。
//!
//! v2 起模型清单是 provider 缓存的派生数据，不再单独持久化：`get_models`
//! 把 `(provider, 模型名)` 展开成瞬态列表，默认模型用 [`ModelRef`] 表达。
//! `desktop` 与 `agent-server` 都只做参数转发，不复制这里的逻辑。

use agent_core::error::{AppError, Result};
use agent_llm::catalog::ModelInfo;

use crate::state::AppState;

/// 列出模型（仅限 provider 注册表中已注册的）。
///
/// 注册意味着「有有效 API key 或本身无需 key」，因此这里天然过滤掉了配置里
/// 残留的失效模型。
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

/// 把指定 `(provider, 模型)` 设为默认模型；不在 provider 缓存中时返回 `NotFound`。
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
    // 运行时注册表的兜底模型立即跟随系统设置，不必等重启。
    state
        .providers
        .lock()
        .await
        .set_default_model_id(Some(&id));
    Ok(())
}

/// 读取当前默认模型引用；未设置时返回 `Ok(None)`。
pub async fn get_default_model(state: &AppState) -> Result<Option<crate::config::ModelRef>> {
    let config = state.config.lock().await;
    Ok(config.default_model.clone())
}
