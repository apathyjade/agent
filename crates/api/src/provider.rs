//! Provider（模型服务商）配置的纯 Rust 实现。
//!
//! provider 只保存凭证（`api_key` + `base_url`）与从 `/models` 拉取的缓存；
//! 模型清单是派生数据，不再由用户勾选。会话里按 `(provider, model)` 选择。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use agent_core::error::{AppError, Result};
use agent_core::keychain;
use agent_llm::catalog::{ProviderSpec, PROVIDER_SPECS};

use crate::config::{AppConfig, CachedModel, ProviderConfig};
use crate::state::AppState;

/// 前端展示用的 provider 状态。
#[derive(Clone, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    /// 是否已配置完成（无需 key 的 provider 恒为 true）。
    pub configured: bool,
    /// 用户是否启用了该 provider。
    pub enabled: bool,
    pub base_url: Option<String>,
    pub enabled_models: Vec<String>,
    pub available_models: Vec<AvailableModel>,
    pub requires_api_key: bool,
}

/// 可选择的模型条目。
#[derive(Clone, Serialize, Deserialize)]
pub struct AvailableModel {
    pub id: String,
    pub name: String,
    pub context_window: Option<u32>,
}

impl From<&CachedModel> for AvailableModel {
    fn from(model: &CachedModel) -> Self {
        Self {
            id: model.id.clone(),
            name: model.name.clone(),
            context_window: model.context_window,
        }
    }
}

/// 按 provider id 查是否需要 API key；未知 provider 保守地要求 key。
#[cfg(test)]
fn provider_requires_api_key(id: &str) -> bool {
    ProviderSpec::find(id).map(|s| s.requires_api_key).unwrap_or(true)
}

/// 纯函数：从配置计算全部 provider 的展示状态（不触发网络）。
pub fn build_provider_statuses(config: &AppConfig) -> Vec<ProviderStatus> {
    PROVIDER_SPECS
        .iter()
        .map(|spec| {
            let stored = config.get_provider(spec.id);
            let cached: Vec<CachedModel> = stored.map(|p| p.models.clone()).unwrap_or_default();
            let api_key = stored
                .map(|p| keychain::resolve_provider_key(spec.id, None, &p.api_key))
                .unwrap_or_default();
            let configured = !spec.requires_api_key || !api_key.is_empty();
            let enabled = stored.map(|p| p.enabled).unwrap_or(false);
            let available_models = if cached.is_empty() {
                spec.models
                    .iter()
                    .map(|id| AvailableModel {
                        id: id.to_string(),
                        name: id.to_string(),
                        context_window: None,
                    })
                    .collect()
            } else {
                cached.iter().map(AvailableModel::from).collect()
            };
            let base_url = stored
                .map(|p| p.base_url.clone())
                .filter(|url| !url.is_empty())
                .or_else(|| Some(spec.default_base_url.to_string()));

            ProviderStatus {
                id: spec.id.to_string(),
                name: spec.label.to_string(),
                configured,
                enabled,
                base_url,
                enabled_models: if enabled {
                    cached.iter().map(|model| model.id.clone()).collect()
                } else {
                    Vec::new()
                },
                available_models,
                requires_api_key: spec.requires_api_key,
            }
        })
        .collect()
}

/// 列出所有内置 provider 的配置状态（不触发网络）。
pub async fn list_providers(state: &AppState) -> Result<Vec<ProviderStatus>> {
    let config = state.config.lock().await;
    Ok(build_provider_statuses(&config))
}

/// 把 provider 缓存展开进运行时注册表（按裸模型名建客户端）。
async fn resync_registry(state: &AppState) {
    let (models, default_model_id) = {
        let config = state.config.lock().await;
        let models = config.resolved_model_configs();
        let default_model_id = config.default_model_id(&models);
        (models, default_model_id)
    };
    let mut registry = state.providers.lock().await;
    registry.sync_configs(&models);
    // 默认模型也跟着配置走：删掉或被禁用时自动清空，避免指向不存在的 id。
    registry.set_default_model_id(default_model_id.as_deref());
}

/// 从 provider 的 `/models` 拉取模型清单并写入配置缓存。
///
/// 网络失败返回错误且不改动旧缓存；成功则更新 `models` / `models_fetched_at`
/// 并保存配置。key 优先用 provider 级钥匙串，兼容旧的按模型存储。
pub async fn fetch_provider_models(
    state: &AppState,
    provider_id: &str,
) -> Result<Vec<CachedModel>> {
    let spec = ProviderSpec::find(provider_id)
        .ok_or_else(|| AppError::InvalidInput(format!("unknown provider: {provider_id}")))?;

    let (base_url, api_key) = {
        let config = state.config.lock().await;
        let provider = config
            .get_provider(provider_id)
            .ok_or_else(|| AppError::InvalidInput(format!("unknown provider: {provider_id}")))?;
        let base_url = if provider.base_url.trim().is_empty() {
            spec.default_base_url.to_string()
        } else {
            provider.base_url.clone()
        };
        let api_key = keychain::resolve_provider_key(provider_id, None, &provider.api_key);
        (base_url, api_key)
    };

    let models = crate::provider_fetch::fetch_models(spec, &base_url, &api_key)
        .await
        .map_err(AppError::InvalidInput)?;

    let fetched_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .ok();

    {
        let mut config = state.config.lock().await;
        if let Some(provider) = config.get_provider_mut(provider_id) {
            provider.models = models.clone();
            provider.models_fetched_at = fetched_at;
        }
        config.save()?;
    }

    resync_registry(state).await;
    Ok(models)
}

/// 完整配置（或更新）一个 provider：存 key + url，并拉取模型缓存。
///
/// `_enabled_models` 为兼容旧 RPC 保留，已被忽略：模型由 `/models` 派生。
pub async fn setup_provider(
    state: &AppState,
    provider: String,
    api_key: String,
    base_url: Option<String>,
    _enabled_models: Vec<String>,
) -> Result<()> {
    let previous = state.config.lock().await.get_provider(&provider).cloned();
    let key_stored =
        api_key.is_empty() || keychain::store_provider_key(&provider, &api_key).is_ok();

    {
        let mut config = state.config.lock().await;
        let mut entry = previous.unwrap_or_else(|| ProviderConfig {
            id: provider.clone(),
            api_key: String::new(),
            base_url: String::new(),
            enabled: true,
            models: Vec::new(),
            models_fetched_at: None,
        });
        if let Some(url) = base_url.filter(|url| !url.trim().is_empty()) {
            entry.base_url = url;
        }
        entry.enabled = true;
        if !api_key.is_empty() {
            // keychain 成功就不落明文；失败才回落到配置。
            entry.api_key = if key_stored {
                String::new()
            } else {
                api_key.clone()
            };
        }
        config.upsert_provider(entry);
        config.save()?;
    }

    // 拉取失败保留旧缓存；随后把最新配置同步进注册表（fetch 内部也会同步）。
    let _ = fetch_provider_models(state, &provider).await;
    resync_registry(state).await;
    Ok(())
}

/// 增量更新 provider 配置；`None` 字段保持原值。
pub async fn update_provider_config(
    state: &AppState,
    provider: String,
    api_key: Option<String>,
    base_url: Option<String>,
    _enabled_models: Option<Vec<String>>,
) -> Result<()> {
    setup_provider(
        state,
        provider,
        api_key.unwrap_or_default(),
        base_url,
        Vec::new(),
    )
    .await
}

/// 移除一个 provider：删除配置、keychain 并同步注册表。
pub async fn remove_provider(state: &AppState, provider: String) -> Result<()> {
    {
        let mut config = state.config.lock().await;
        config.providers.retain(|entry| entry.id != provider);
        if config
            .default_model
            .as_ref()
            .map(|reference| reference.provider == provider)
            .unwrap_or(false)
        {
            config.default_model = None;
        }
        config.save()?;
    }
    let _ = keychain::delete_provider_key(&provider);
    resync_registry(state).await;
    Ok(())
}

/// 列出某 provider 的缓存模型（缺缓存时回退内置目录）。
pub async fn get_provider_models(
    state: &AppState,
    provider: String,
) -> Result<Vec<AvailableModel>> {
    let config = state.config.lock().await;
    let cached = config
        .get_provider(&provider)
        .map(|entry| entry.models.clone())
        .unwrap_or_default();
    if !cached.is_empty() {
        return Ok(cached.iter().map(AvailableModel::from).collect());
    }
    Ok(ProviderSpec::find(&provider)
        .map(|spec| {
            spec.models
                .iter()
                .map(|id| AvailableModel {
                    id: id.to_string(),
                    name: id.to_string(),
                    context_window: None,
                })
                .collect()
        })
        .unwrap_or_default())
}

/// 按 provider 分组返回全部缓存模型（供会话模型选择器）。
pub async fn get_available_models(
    state: &AppState,
) -> Result<HashMap<String, Vec<AvailableModel>>> {
    let config = state.config.lock().await;
    let mut result = HashMap::new();
    for provider in &config.providers {
        let models: Vec<AvailableModel> =
            provider.models.iter().map(AvailableModel::from).collect();
        if !models.is_empty() {
            result.insert(provider.id.clone(), models);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn requires_key_lookup_matches_spec() {
        assert!(!provider_requires_api_key("llamacpp"));
        assert!(!provider_requires_api_key("ollama"));
        assert!(provider_requires_api_key("custom"));
        assert!(provider_requires_api_key("unknown-provider"));
    }

    #[test]
    fn status_reads_cached_models_and_falls_back() {
        let mut config = AppConfig::default();
        config.upsert_provider(ProviderConfig {
            id: "llamacpp".to_string(),
            api_key: String::new(),
            base_url: String::new(),
            enabled: true,
            models: vec![CachedModel {
                id: "local-a".to_string(),
                name: "local-a".to_string(),
                context_window: Some(4096),
            }],
            models_fetched_at: None,
        });

        let statuses = build_provider_statuses(&config);
        let llamacpp = statuses
            .iter()
            .find(|status| status.id == "llamacpp")
            .expect("llamacpp status");
        assert_eq!(llamacpp.available_models[0].id, "local-a");
        assert_eq!(llamacpp.available_models[0].context_window, Some(4096));

        let openai = statuses
            .iter()
            .find(|status| status.id == "openai")
            .expect("openai status");
        assert!(
            !openai.available_models.is_empty(),
            "无缓存时回退内置目录"
        );
    }
}
