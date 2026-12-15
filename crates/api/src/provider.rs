//! Provider（模型服务商）配置的纯 Rust 实现。
//!
//! provider 只保存凭证（`api_key` + `base_url` + 附加 headers）与从 `/models`
//! 拉取的缓存；内置预设只是模板，用户可添加任意自定义 provider。模型清单是
//! 派生数据，会话里按 `(provider, model)` 选择。

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use agent_core::error::{AppError, Result};
use agent_core::keychain;
use agent_llm::catalog::{ProviderSpec, PROVIDER_SPECS};

pub use agent_llm::catalog::ClientKind;

use crate::config::{AppConfig, CachedModel, ProviderConfig};
use crate::state::AppState;

/// 前端展示用的 provider 状态。
///
/// 只暴露 header 键名（`header_keys`），绝不包含 header 值与 api_key。
#[derive(Clone, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    /// 实际使用的底层协议。
    pub client: ClientKind,
    /// 是否已配置完成（无需 key 的 provider 与自定义 provider 恒为 true）。
    pub configured: bool,
    /// 用户是否启用了该 provider。
    pub enabled: bool,
    pub base_url: Option<String>,
    /// 附加请求头键名（不含值）。
    pub header_keys: Vec<String>,
    /// 是否为不在内置预设中的自定义 provider。
    pub is_custom: bool,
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

/// RPC 传入的模型条目（新增/编辑自定义 provider 时手填或预置）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderModelInput {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub context_window: Option<u32>,
}

/// 校验 provider id：非空、首字符 `[a-z0-9]`、其余 `[a-z0-9_-]`、长度 ≤64。
pub fn validate_provider_id(id: &str) -> Result<()> {
    let mut bytes = id.bytes();
    let Some(first) = bytes.next() else {
        return Err(AppError::InvalidInput("provider id must not be empty".to_string()));
    };
    let first_ok = first.is_ascii_lowercase() || first.is_ascii_digit();
    let rest_ok = bytes.all(|b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'
    });
    if id.len() > 64 || !first_ok || !rest_ok {
        return Err(AppError::InvalidInput(format!(
            "invalid provider id: {id}"
        )));
    }
    Ok(())
}

/// 非破坏合并模型清单：保留已有 id 的条目（含手填名称与 context_window），
/// 只追加远程返回的新 id。
pub fn merge_models(existing: &mut Vec<CachedModel>, fetched: Vec<CachedModel>) {
    for model in fetched {
        if !existing.iter().any(|entry| entry.id == model.id) {
            existing.push(model);
        }
    }
}

/// 纯函数：从配置计算全部 provider 的展示状态（不触发网络）。
///
/// 先输出全部预设（若配置中有覆盖则合并覆盖项），再追加不在预设中的自定义
/// provider。
pub fn build_provider_statuses(config: &AppConfig) -> Vec<ProviderStatus> {
    let mut out: Vec<ProviderStatus> = PROVIDER_SPECS
        .iter()
        .map(|spec| {
            let stored = config.get_provider(spec.id);
            let cached: Vec<CachedModel> = stored.map(|p| p.models.clone()).unwrap_or_default();
            let api_key = stored
                .map(|p| keychain::resolve_provider_key(spec.id, None, &p.api_key))
                .unwrap_or_default();
            // 预设必须先有持久化配置条目才算已配置；否则本地预设（无需 API Key）
            // 移除后会因「无需 key」重新变成已配置，导致永远删不掉。
            let configured = stored.is_some() && (!spec.requires_api_key || !api_key.is_empty());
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
            let name = stored
                .map(|p| p.display_name())
                .unwrap_or_else(|| spec.label.to_string());
            let client = stored.map(|p| p.resolved_client()).unwrap_or(spec.client);
            let header_keys: Vec<String> = stored
                .map(|p| p.headers.keys().cloned().collect())
                .unwrap_or_default();

            ProviderStatus {
                id: spec.id.to_string(),
                name,
                client,
                configured,
                enabled,
                base_url,
                header_keys,
                is_custom: false,
                enabled_models: if enabled {
                    cached.iter().map(|model| model.id.clone()).collect()
                } else {
                    Vec::new()
                },
                available_models,
                requires_api_key: spec.requires_api_key,
            }
        })
        .collect();

    for entry in &config.providers {
        if ProviderSpec::find(&entry.id).is_some() {
            continue;
        }
        let base_url = if entry.base_url.trim().is_empty() {
            None
        } else {
            Some(entry.base_url.clone())
        };
        out.push(ProviderStatus {
            id: entry.id.clone(),
            name: entry.display_name(),
            client: entry.resolved_client(),
            configured: true,
            enabled: entry.enabled,
            base_url,
            header_keys: entry.headers.keys().cloned().collect(),
            is_custom: true,
            enabled_models: if entry.enabled {
                entry.models.iter().map(|model| model.id.clone()).collect()
            } else {
                Vec::new()
            },
            available_models: entry.models.iter().map(AvailableModel::from).collect(),
            requires_api_key: false,
        });
    }

    out
}

/// 列出所有 provider 的配置状态（不触发网络）。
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

/// 从 provider 的 `/models` 拉取模型清单并合并写入配置缓存。
///
/// 非预设且未存储的 id 直接报错；预设未存储时先 upsert 再合并保存（首次拉取
/// 覆盖预设模板）。网络失败返回错误且不改动旧缓存。已有模型条目的名称与
/// `context_window` 不被覆盖或删除。key 优先用 provider 级钥匙串。
pub async fn fetch_provider_models(
    state: &AppState,
    provider_id: &str,
) -> Result<Vec<CachedModel>> {
    let spec = ProviderSpec::find(provider_id);
    let (base_url, api_key, headers, client) = {
        let config = state.config.lock().await;
        match config.get_provider(provider_id) {
            Some(provider) => {
                let base_url = if provider.base_url.trim().is_empty() {
                    spec.map(|s| s.default_base_url.to_string())
                        .unwrap_or_default()
                } else {
                    provider.base_url.clone()
                };
                let api_key = keychain::resolve_provider_key(provider_id, None, &provider.api_key);
                (
                    base_url,
                    api_key,
                    provider.headers.clone(),
                    provider.resolved_client(),
                )
            }
            None => {
                let Some(spec) = spec else {
                    return Err(AppError::InvalidInput(format!(
                        "unknown provider: {provider_id}"
                    )));
                };
                let api_key = keychain::resolve_provider_key(provider_id, None, "");
                (
                    spec.default_base_url.to_string(),
                    api_key,
                    BTreeMap::new(),
                    spec.client,
                )
            }
        }
    };

    let fetched = crate::provider_fetch::fetch_models(client, &base_url, &api_key, &headers)
        .await
        .map_err(AppError::InvalidInput)?;

    let fetched_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .ok();

    let merged = {
        let mut config = state.config.lock().await;
        if config.get_provider(provider_id).is_none() {
            let Some(spec) = spec else {
                return Err(AppError::InvalidInput(format!(
                    "unknown provider: {provider_id}"
                )));
            };
            // 预设首次拉取：落地一份最小配置，后续由用户补 key/启用。
            config.upsert_provider(ProviderConfig {
                id: provider_id.to_string(),
                name: spec.label.to_string(),
                client: Some(spec.client),
                api_key: String::new(),
                base_url: String::new(),
                headers: BTreeMap::new(),
                enabled: false,
                models: Vec::new(),
                models_fetched_at: None,
            });
        }
        let provider = config
            .get_provider_mut(provider_id)
            .ok_or_else(|| AppError::InvalidInput(format!("unknown provider: {provider_id}")))?;
        merge_models(&mut provider.models, fetched);
        provider.models_fetched_at = fetched_at;
        let merged = provider.models.clone();
        config.save()?;
        merged
    };

    resync_registry(state).await;
    Ok(merged)
}

/// 把手填模型条目转换为缓存模型（name 为空时回退 id）。
fn convert_models(inputs: Vec<ProviderModelInput>) -> Vec<CachedModel> {
    inputs
        .into_iter()
        .filter(|item| !item.id.trim().is_empty())
        .map(|item| {
            let name = if item.name.trim().is_empty() {
                item.id.clone()
            } else {
                item.name
            };
            CachedModel {
                id: item.id,
                name,
                context_window: item.context_window,
            }
        })
        .collect()
}

/// 完整配置（或更新）一个 provider：存 key + url + 元数据，并拉取模型缓存。
///
/// `Option` 字段为 `Some` 时覆盖（headers 传 `Some(空 map)` 清空），`None`
/// 保留原值。`_enabled_models` 为兼容旧 RPC 保留，已被忽略。
#[allow(clippy::too_many_arguments)]
pub async fn setup_provider(
    state: &AppState,
    provider: String,
    api_key: String,
    base_url: Option<String>,
    _enabled_models: Vec<String>,
    name: Option<String>,
    client: Option<ClientKind>,
    headers: Option<BTreeMap<String, String>>,
    models: Option<Vec<ProviderModelInput>>,
) -> Result<()> {
    validate_provider_id(&provider)?;
    let previous = state.config.lock().await.get_provider(&provider).cloned();
    let key_stored =
        api_key.is_empty() || keychain::store_provider_key(&provider, &api_key).is_ok();

    {
        let mut config = state.config.lock().await;
        let mut entry = previous.unwrap_or_else(|| ProviderConfig {
            id: provider.clone(),
            name: String::new(),
            client: None,
            api_key: String::new(),
            base_url: String::new(),
            headers: BTreeMap::new(),
            enabled: true,
            models: Vec::new(),
            models_fetched_at: None,
        });
        if let Some(value) = name {
            entry.name = value;
        }
        if let Some(value) = client {
            entry.client = Some(value);
        }
        if let Some(value) = headers {
            entry.headers = value;
        }
        if let Some(list) = models {
            entry.models = convert_models(list);
        }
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
#[allow(clippy::too_many_arguments)]
pub async fn update_provider_config(
    state: &AppState,
    provider: String,
    api_key: Option<String>,
    base_url: Option<String>,
    _enabled_models: Option<Vec<String>>,
    name: Option<String>,
    client: Option<ClientKind>,
    headers: Option<BTreeMap<String, String>>,
    models: Option<Vec<ProviderModelInput>>,
) -> Result<()> {
    setup_provider(
        state,
        provider,
        api_key.unwrap_or_default(),
        base_url,
        Vec::new(),
        name,
        client,
        headers,
        models,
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
    fn custom_provider_status_exposes_keys_not_header_values() {
        let mut config = AppConfig::default();
        config.upsert_provider(ProviderConfig {
            id: "my-gw".to_string(),
            name: "My GW".to_string(),
            client: Some(ClientKind::OpenAiCompatible),
            api_key: "secret-key".to_string(),
            base_url: "http://x".to_string(),
            headers: BTreeMap::from([("Authorization".to_string(), "Bearer secret".to_string())]),
            enabled: true,
            models: vec![CachedModel {
                id: "m1".to_string(),
                name: "M1".to_string(),
                context_window: Some(8192),
            }],
            models_fetched_at: None,
        });

        let statuses = build_provider_statuses(&config);
        let status = statuses
            .iter()
            .find(|status| status.id == "my-gw")
            .expect("custom provider status");
        assert_eq!(status.name, "My GW");
        assert_eq!(status.client, ClientKind::OpenAiCompatible);
        assert!(status.is_custom);
        assert!(!status.requires_api_key);
        assert!(status.configured);
        assert_eq!(status.header_keys, vec!["Authorization".to_string()]);
        assert_eq!(status.available_models[0].id, "m1");
        let json = serde_json::to_string(status).unwrap();
        assert!(!json.contains("Bearer secret"), "响应不得暴露 header 值");
        assert!(!json.contains("secret-key"), "响应不得暴露 api_key");
    }

    #[test]
    fn local_preset_only_configured_after_stored() {
        let config = AppConfig::default();
        let ollama = build_provider_statuses(&config)
            .into_iter()
            .find(|status| status.id == "ollama")
            .expect("ollama 预设状态");
        assert!(
            !ollama.configured,
            "未持久化配置的本地预设不应显示为已配置"
        );

        let mut stored = AppConfig::default();
        stored.upsert_provider(ProviderConfig {
            id: "ollama".to_string(),
            name: String::new(),
            client: None,
            api_key: String::new(),
            base_url: String::new(),
            headers: BTreeMap::new(),
            enabled: true,
            models: Vec::new(),
            models_fetched_at: None,
        });
        let ollama = build_provider_statuses(&stored)
            .into_iter()
            .find(|status| status.id == "ollama")
            .expect("ollama 预设状态");
        assert!(ollama.configured);
    }

    #[test]
    fn validate_provider_id_rejects_bad_ids() {
        assert!(validate_provider_id("My GW").is_err());
        assert!(validate_provider_id("").is_err());
        assert!(validate_provider_id("-a").is_err());
        assert!(validate_provider_id(&"a".repeat(65)).is_err());
        assert!(validate_provider_id("my-gateway_1").is_ok());
        assert!(validate_provider_id("custom").is_ok());
    }

    #[test]
    fn merge_models_is_non_destructive() {
        let mut existing = vec![CachedModel {
            id: "a".to_string(),
            name: "Mine".to_string(),
            context_window: Some(1),
        }];
        let fetched = vec![
            CachedModel {
                id: "a".to_string(),
                name: "Remote".to_string(),
                context_window: Some(99),
            },
            CachedModel {
                id: "b".to_string(),
                name: "B".to_string(),
                context_window: None,
            },
        ];
        merge_models(&mut existing, fetched);
        assert_eq!(existing.len(), 2);
        assert_eq!(existing[0].name, "Mine");
        assert_eq!(existing[0].context_window, Some(1));
        assert_eq!(existing[1].id, "b");
    }

    #[test]
    fn status_reads_cached_models_and_falls_back() {
        let mut config = AppConfig::default();
        config.upsert_provider(ProviderConfig {
            id: "llamacpp".to_string(),
            name: String::new(),
            client: None,
            api_key: String::new(),
            base_url: String::new(),
            headers: BTreeMap::new(),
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
        assert_eq!(llamacpp.client, ClientKind::OpenAiCompatible);
        assert!(!llamacpp.is_custom);

        let openai = statuses
            .iter()
            .find(|status| status.id == "openai")
            .expect("openai status");
        assert!(
            !openai.available_models.is_empty(),
            "无缓存时回退内置目录"
        );
        assert!(!openai.is_custom);
    }
}
