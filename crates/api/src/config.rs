use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use agent_core::error::{AppError, Result};
use agent_features::mcp::config::{EnvValue, McpServerConfig};
use agent_llm::catalog::{ClientKind, ProviderSpec};
use agent_llm::model::ModelConfig;

fn env_entry_needs_encryption(entry: &EnvValue) -> bool {
    entry.sensitive
        && entry
            .value
            .as_deref()
            .map(|value| !value.is_empty() && !agent_core::workflow_secrets::is_encrypted(value))
            .unwrap_or(false)
}

fn is_opencode_url(url: &str) -> bool {
    url.trim().to_ascii_lowercase().contains("opencode.ai")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelRef {
    pub provider: String,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CachedModel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub context_window: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub client: Option<ClientKind>,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub models: Vec<CachedModel>,
    #[serde(default)]
    pub models_fetched_at: Option<i64>,
}

impl ProviderConfig {
    pub fn resolved_client(&self) -> ClientKind {
        let client = self
            .client
            .or_else(|| ProviderSpec::find(&self.id).map(|spec| spec.client))
            .unwrap_or(ClientKind::OpenAiCompatible);
        if client == ClientKind::OpenAiCompatible && is_opencode_url(&self.base_url) {
            ClientKind::OpenCodeGo
        } else {
            client
        }
    }

    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        if let Some(spec) = ProviderSpec::find(&self.id) {
            return spec.label.to_string();
        }
        self.id.clone()
    }
}

fn default_enabled() -> bool {
    true
}

fn default_mcp_audit_retention_days() -> u32 {
    90
}

fn de_legacy_models<'de, D>(deserializer: D) -> std::result::Result<Vec<ModelConfig>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let values: Vec<serde_json::Value> = Vec::deserialize(deserializer)?;
    let mut out = Vec::with_capacity(values.len());
    for mut value in values {
        if let Some(obj) = value.as_object_mut() {
            if !obj.contains_key("client") {
                let pid = obj
                    .get("provider")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let client = ProviderSpec::find(pid)
                    .map(|spec| spec.client)
                    .unwrap_or(ClientKind::OpenAiCompatible);
                if let Ok(client_value) = serde_json::to_value(client) {
                    obj.insert("client".to_string(), client_value);
                }
            }
            if !obj.contains_key("headers") {
                obj.insert("headers".to_string(), serde_json::json!({}));
            }
        }
        out.push(serde_json::from_value(value).map_err(serde::de::Error::custom)?);
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(
        default,
        rename = "models",
        skip_serializing,
        deserialize_with = "de_legacy_models"
    )]
    pub legacy_models: Vec<ModelConfig>,
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
    #[serde(default)]
    pub default_model: Option<ModelRef>,
    pub enabled_tools: Vec<String>,
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
    #[serde(default = "default_mcp_audit_retention_days")]
    pub mcp_audit_retention_days: u32,
    #[serde(default)]
    pub workflow_vars: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub workflow_secrets: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub runtime_install_dir: Option<String>,
    #[serde(default)]
    pub download_proxy: Option<String>,
    #[serde(default)]
    pub active_managers: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub runtime_defaults: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub harness: HarnessAppConfig,
    #[serde(default)]
    pub memory: agent_features::memory::MemoryConfig,
    #[serde(skip)]
    pub config_dir: Option<PathBuf>,
}

fn push_unique(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|item| item == name) {
        list.push(name.to_string());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HarnessAppConfig {
    pub per_segment_turns: u32,
    pub max_segments: u32,
    pub total_turns: u32,
    pub wall_time_limit_secs: u64,
}

impl Default for HarnessAppConfig {
    fn default() -> Self {
        Self {
            per_segment_turns: 40,
            max_segments: 5,
            total_turns: 200,
            wall_time_limit_secs: 0,
        }
    }
}

impl HarnessAppConfig {
    pub const fn to_budget(&self) -> crate::turn_harness::HarnessBudget {
        crate::turn_harness::HarnessBudget {
            per_segment_turns: self.per_segment_turns as usize,
            max_segments: self.max_segments as usize,
            total_turns: self.total_turns as usize,
            wall_time_limit_secs: self.wall_time_limit_secs,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            legacy_models: vec![
                ModelConfig {
                    id: "default-openai".to_string(),
                    name: "gpt-5.5".to_string(),
                    display_name: "GPT-5.5".to_string(),
                    provider: "openai".to_string(),
                    client: ClientKind::OpenAi,
                    headers: BTreeMap::new(),
                    api_key: String::new(),
                    base_url: None,
                    is_default: true,
                    enabled: true,
                    context_window: Some(1_000_000),
                    max_tokens: Some(128_000),
                },
                ModelConfig {
                    id: "default-ollama".to_string(),
                    name: "llama3.3".to_string(),
                    display_name: "Llama 3.3 (Ollama)".to_string(),
                    provider: "ollama".to_string(),
                    client: ClientKind::Ollama,
                    headers: BTreeMap::new(),
                    api_key: String::new(),
                    base_url: None,
                    is_default: false,
                    enabled: false,
                    context_window: Some(131072),
                    max_tokens: Some(32768),
                },
            ],
            enabled_tools: vec![
                "read".to_string(),
                "write".to_string(),
                "edit".to_string(),
                "search".to_string(),
                "list".to_string(),
                "shell".to_string(),
                "delete".to_string(),
                "move".to_string(),
                "fetch".to_string(),
                "now".to_string(),
                "project_overview".to_string(),
                "remember".to_string(),
            ],
            schema_version: 6,
            providers: Vec::new(),
            default_model: None,
            mcp_servers: vec![],
            mcp_audit_retention_days: default_mcp_audit_retention_days(),
            workflow_vars: std::collections::HashMap::new(),
            workflow_secrets: std::collections::HashMap::new(),
            runtime_install_dir: None,
            download_proxy: None,
            active_managers: std::collections::HashMap::new(),
            runtime_defaults: std::collections::HashMap::new(),
            harness: HarnessAppConfig::default(),
            memory: agent_features::memory::MemoryConfig::default(),
            config_dir: None,
        }
    }
}

pub fn default_config_dir() -> PathBuf {
    agent_core::paths::default_config_dir()
}

fn config_path_in(config_dir: &std::path::Path) -> PathBuf {
    config_dir.join("config.json")
}

fn write_atomic(path: &std::path::Path, content: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.json");
    let temp_path = path.with_file_name(format!(".{file_name}.tmp-{}-{seq}", std::process::id()));

    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp_path)?;
        file.write_all(content)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temp_path);
        return Err(error.into());
    }

    if let Err(error) = std::fs::rename(&temp_path, path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(error.into());
    }
    Ok(())
}

pub fn fallback_workspace_dir(paths: &crate::state::Paths) -> PathBuf {
    let path = paths.config_dir.join("workspace");
    if let Err(error) = std::fs::create_dir_all(&path) {
        log::warn!(
            "failed to create fallback workspace {}: {error}",
            path.display()
        );
    }
    path
}

impl AppConfig {
    pub fn runtime_options(&self) -> agent_runtime::toolchain::RuntimeOptions {
        agent_runtime::toolchain::RuntimeOptions {
            install_dir: self
                .runtime_install_dir
                .as_ref()
                .map(std::path::PathBuf::from),
            download_proxy: self.download_proxy.clone(),
            defaults: self.runtime_defaults.clone(),
        }
    }

    pub fn load() -> Result<Self> {
        Self::load_from(&default_config_dir())
    }

    pub fn load_from(config_dir: &std::path::Path) -> Result<Self> {
        let config_path = config_path_in(config_dir);
        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            let mut config: AppConfig = serde_json::from_str(&content)
                .map_err(|e| AppError::InvalidInput(e.to_string()))?;
            config.config_dir = Some(config_dir.to_path_buf());
            config.decrypt_workflow_secrets(config_dir);
            config.decrypt_mcp_env(config_dir);
            if config.migrate_legacy_tool_names() {
                log::info!(
                    "config: migrated legacy tool names to rig-tools: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist migrated tool names: {error}");
                }
            }
            if config.migrate_builtin_tools_v1() {
                log::info!(
                    "config: migrated builtin tools to schema v1: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist builtin tool migration: {error}");
                }
            }
            if config.schema_version < 3 {
                let backup = config_path.with_extension("json.bak");
                if let Err(error) = std::fs::copy(&config_path, &backup) {
                    log::warn!("config: failed to back up before migration: {error}");
                }
                config.migrate_config();
                log::info!("config: migrated to schema v3 (providers)");
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist provider migration: {error}");
                }
            }
            if config.migrate_shell_control_tools() {
                log::info!(
                    "config: migrated shell control tools to schema v4: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist shell control tool migration: {error}");
                }
            }
            if config.migrate_project_overview_tool() {
                log::info!(
                    "config: migrated project overview tool to schema v5: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist project overview migration: {error}");
                }
            }
            if config.migrate_remember_tool() {
                log::info!(
                    "config: migrated remember tool to schema v6: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist remember migration: {error}");
                }
            }
            Ok(config)
        } else {
            let mut config = Self {
                config_dir: Some(config_dir.to_path_buf()),
                ..Self::default()
            };
            config.migrate_config();
            config.migrate_shell_control_tools();
            config.migrate_project_overview_tool();
            config.migrate_remember_tool();
            config.save()?;
            Ok(config)
        }
    }

    fn migrate_legacy_tool_names(&mut self) -> bool {
        const LEGACY: [&str; 5] = [
            "file_system",
            "code_executor",
            "calculator",
            "web_search",
            "run_workflow",
        ];
        if !self
            .enabled_tools
            .iter()
            .any(|tool| LEGACY.contains(&tool.as_str()))
        {
            return false;
        }

        let mut migrated = Vec::new();
        for tool in std::mem::take(&mut self.enabled_tools) {
            match tool.as_str() {
                "file_system" => {
                    for name in ["read", "write", "edit", "search", "list", "delete", "move"] {
                        push_unique(&mut migrated, name);
                    }
                }
                "code_executor" => push_unique(&mut migrated, "shell"),
                "calculator" | "web_search" | "run_workflow" => {}
                other => push_unique(&mut migrated, other),
            }
        }
        self.enabled_tools = migrated;
        true
    }

    fn migrate_builtin_tools_v1(&mut self) -> bool {
        if self.schema_version >= 1 {
            return false;
        }
        for name in ["fetch", "now"] {
            if !self.enabled_tools.iter().any(|item| item == name) {
                self.enabled_tools.push(name.to_string());
            }
        }
        self.schema_version = 1;
        true
    }

    fn migrate_shell_control_tools(&mut self) -> bool {
        if self.schema_version >= 4 {
            return false;
        }
        for name in ["shell_output", "shell_kill"] {
            if !self.enabled_tools.iter().any(|item| item == name) {
                self.enabled_tools.push(name.to_string());
            }
        }
        self.schema_version = 4;
        true
    }

    fn migrate_project_overview_tool(&mut self) -> bool {
        if self.schema_version >= 5 {
            return false;
        }
        if !self
            .enabled_tools
            .iter()
            .any(|item| item == "project_overview")
        {
            self.enabled_tools.push("project_overview".to_string());
        }
        self.schema_version = 5;
        true
    }

    fn migrate_remember_tool(&mut self) -> bool {
        if self.schema_version >= 6 {
            return false;
        }
        if !self.enabled_tools.iter().any(|item| item == "remember") {
            self.enabled_tools.push("remember".to_string());
        }
        self.schema_version = 6;
        true
    }

    pub fn get_provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    pub fn get_provider_mut(&mut self, id: &str) -> Option<&mut ProviderConfig> {
        self.providers.iter_mut().find(|p| p.id == id)
    }

    pub fn upsert_provider(&mut self, provider: ProviderConfig) {
        if let Some(slot) = self.providers.iter_mut().find(|p| p.id == provider.id) {
            *slot = provider;
        } else {
            self.providers.push(provider);
        }
    }

    pub fn migrate_config(&mut self) {
        if self.schema_version < 2 {
            let mut providers: Vec<ProviderConfig> = Vec::new();
            for model in &self.legacy_models {
                let pid = model.provider.clone();
                let cached = CachedModel {
                    id: model.name.clone(),
                    name: model.display_name.clone(),
                    context_window: model.context_window,
                };
                match providers.iter_mut().find(|p| p.id == pid) {
                    Some(p) => {
                        if p.api_key.is_empty() && !model.api_key.is_empty() {
                            p.api_key = model.api_key.clone();
                        }
                        if p.base_url.is_empty() {
                            if let Some(url) = model.base_url.as_ref().filter(|u| !u.is_empty()) {
                                p.base_url = url.clone();
                            }
                        }
                        p.models.push(cached);
                    }
                    None => providers.push(ProviderConfig {
                        id: pid,
                        name: String::new(),
                        client: None,
                        api_key: model.api_key.clone(),
                        base_url: model.base_url.clone().unwrap_or_default(),
                        headers: BTreeMap::new(),
                        enabled: true,
                        models: vec![cached],
                        models_fetched_at: None,
                    }),
                }
            }
            if self.default_model.is_none() {
                if let Some(dm) = agent_llm::model::default_model(&self.legacy_models) {
                    self.default_model = Some(ModelRef {
                        provider: dm.provider.clone(),
                        model_id: dm.name.clone(),
                    });
                }
            }
            self.legacy_models.clear();
            self.providers = providers;
            self.schema_version = 2;
        }
        if self.schema_version < 3 {
            for provider in &mut self.providers {
                let spec = ProviderSpec::find(&provider.id);
                if provider.name.trim().is_empty() {
                    provider.name = spec
                        .map(|s| s.label.to_string())
                        .unwrap_or_else(|| provider.id.clone());
                }
                if provider.client.is_none() {
                    provider.client = Some(
                        spec.map(|s| s.client)
                            .unwrap_or(ClientKind::OpenAiCompatible),
                    );
                }
            }
            self.schema_version = 3;
        }
    }

    pub fn resolved_model_configs(&self) -> Vec<ModelConfig> {
        let mut out = Vec::new();
        for provider in &self.providers {
            let client = provider.resolved_client();
            for model in &provider.models {
                let api_key = agent_core::keychain::resolve_provider_key(
                    &provider.id,
                    Some(&model.id),
                    &provider.api_key,
                );
                out.push(ModelConfig {
                    id: model.id.clone(),
                    name: model.id.clone(),
                    display_name: model.name.clone(),
                    provider: provider.id.clone(),
                    client,
                    headers: provider.headers.clone(),
                    api_key,
                    base_url: if provider.base_url.trim().is_empty() {
                        None
                    } else {
                        Some(provider.base_url.clone())
                    },
                    is_default: false,
                    enabled: provider.enabled,
                    context_window: model.context_window,
                    max_tokens: None,
                });
            }
        }
        out
    }

    pub fn default_model_id(&self, models: &[ModelConfig]) -> Option<String> {
        let reference = self.default_model.as_ref()?;
        models
            .iter()
            .any(|model| model.id == reference.model_id)
            .then(|| reference.model_id.clone())
    }
    pub fn save(&self) -> Result<()> {
        let config_dir = self.config_dir.clone().unwrap_or_else(default_config_dir);
        let config_path = config_path_in(&config_dir);
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut persisted = self.clone();
        let workflow_needs_key = persisted
            .workflow_secrets
            .values()
            .any(|value| !agent_core::workflow_secrets::is_encrypted(value));
        let env_needs_key = persisted.mcp_servers.iter().any(|server| {
            server
                .env
                .iter()
                .chain(server.headers.iter())
                .flatten()
                .any(env_entry_needs_encryption)
        });
        if workflow_needs_key || env_needs_key {
            let key_path = agent_core::workflow_secrets::key_path(&config_dir);
            let key = agent_core::workflow_secrets::load_or_create_key(&key_path)?;
            for value in persisted.workflow_secrets.values_mut() {
                if agent_core::workflow_secrets::is_encrypted(value) {
                    continue;
                }
                *value = agent_core::workflow_secrets::encrypt(value, &key)?;
            }
            for server in persisted.mcp_servers.iter_mut() {
                for entries in [server.env.as_mut(), server.headers.as_mut()]
                    .into_iter()
                    .flatten()
                {
                    for entry in entries.iter_mut() {
                        if !env_entry_needs_encryption(entry) {
                            continue;
                        }
                        let Some(plaintext) = entry.value.as_deref() else {
                            continue;
                        };
                        entry.value = Some(agent_core::workflow_secrets::encrypt(plaintext, &key)?);
                    }
                }
            }
        }
        let content = serde_json::to_string_pretty(&persisted)
            .map_err(|e| AppError::InvalidInput(e.to_string()))?;
        write_atomic(&config_path, content.as_bytes())
    }

    fn decrypt_workflow_secrets(&mut self, config_dir: &std::path::Path) {
        if !self
            .workflow_secrets
            .values()
            .any(|value| agent_core::workflow_secrets::is_encrypted(value))
        {
            return;
        }
        let key_path = agent_core::workflow_secrets::key_path(config_dir);
        let key = match agent_core::workflow_secrets::load_existing_key(&key_path) {
            Ok(Some(key)) => key,
            Ok(None) => {
                log::warn!("config: workflow secret key missing; clearing encrypted secrets");
                for value in self.workflow_secrets.values_mut() {
                    if agent_core::workflow_secrets::is_encrypted(value) {
                        value.clear();
                    }
                }
                return;
            }
            Err(error) => {
                log::warn!("config: failed to read workflow secret key: {error}");
                return;
            }
        };
        for (name, value) in self.workflow_secrets.iter_mut() {
            if !agent_core::workflow_secrets::is_encrypted(value) {
                continue;
            }
            match agent_core::workflow_secrets::decrypt(value, &key) {
                Ok(plaintext) => *value = plaintext,
                Err(error) => {
                    log::warn!("config: failed to decrypt workflow secret '{name}': {error}");
                    value.clear();
                }
            }
        }
    }

    fn decrypt_mcp_env(&mut self, config_dir: &std::path::Path) {
        let needs_key = self.mcp_servers.iter().any(|server| {
            server
                .env
                .iter()
                .chain(server.headers.iter())
                .flatten()
                .any(|entry| {
                    entry.sensitive
                        && entry
                            .value
                            .as_deref()
                            .map(agent_core::workflow_secrets::is_encrypted)
                            .unwrap_or(false)
                })
        });
        if !needs_key {
            return;
        }
        let key_path = agent_core::workflow_secrets::key_path(config_dir);
        let key = match agent_core::workflow_secrets::load_existing_key(&key_path) {
            Ok(Some(key)) => key,
            Ok(None) => {
                log::warn!(
                    "config: workflow secret key missing; clearing encrypted MCP env values"
                );
                for server in self.mcp_servers.iter_mut() {
                    for entries in [server.env.as_mut(), server.headers.as_mut()]
                        .into_iter()
                        .flatten()
                    {
                        for entry in entries.iter_mut() {
                            if entry.sensitive
                                && entry
                                    .value
                                    .as_deref()
                                    .map(agent_core::workflow_secrets::is_encrypted)
                                    .unwrap_or(false)
                            {
                                entry.value = None;
                            }
                        }
                    }
                }
                return;
            }
            Err(error) => {
                log::warn!("config: failed to read workflow secret key: {error}");
                return;
            }
        };
        for server in self.mcp_servers.iter_mut() {
            for entries in [server.env.as_mut(), server.headers.as_mut()]
                .into_iter()
                .flatten()
            {
                for entry in entries.iter_mut() {
                    let Some(value) = entry.value.as_deref() else {
                        continue;
                    };
                    if !entry.sensitive || !agent_core::workflow_secrets::is_encrypted(value) {
                        continue;
                    }
                    match agent_core::workflow_secrets::decrypt(value, &key) {
                        Ok(plaintext) => entry.value = Some(plaintext),
                        Err(error) => {
                            log::warn!(
                                "config: failed to decrypt MCP env '{}': {error}",
                                entry.key
                            );
                            entry.value = None;
                        }
                    }
                }
            }
        }
    }

    pub fn set_default_model_ref(&mut self, provider: &str, model_id: &str) -> bool {
        let resolved = if provider.is_empty() {
            self.providers
                .iter()
                .find(|entry| entry.models.iter().any(|model| model.id == model_id))
                .map(|entry| entry.id.clone())
        } else {
            self.providers
                .iter()
                .find(|entry| entry.id == provider && entry.models.iter().any(|m| m.id == model_id))
                .map(|entry| entry.id.clone())
        };
        match resolved {
            Some(provider_id) => {
                self.default_model = Some(ModelRef {
                    provider: provider_id,
                    model_id: model_id.to_string(),
                });
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, ProviderConfig};
    use agent_features::mcp::config::{EnvValue, McpServerConfig};
    use agent_llm::catalog::ClientKind;

    #[test]
    fn save_writes_config_atomically_without_leftover_temp_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut config = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        config.enabled_tools = vec!["read".to_string()];
        config.save().expect("save config");

        let loaded = AppConfig::load_from(dir.path()).expect("reload config");
        assert_eq!(loaded.enabled_tools, vec!["read".to_string()]);
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .expect("read config dir")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name != "config.json")
            .collect();
        assert!(names.is_empty(), "临时文件必须清理: {names:?}");
    }

    #[test]
    fn save_failure_cleans_temp_and_preserves_existing_target() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("config.json");
        std::fs::create_dir(&target).expect("create blocking directory");
        let config = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        assert!(config.save().is_err(), "rename 到目录必须失败");
        assert!(target.is_dir(), "失败时不得破坏已存在的目标");
        let leftovers: Vec<String> = std::fs::read_dir(dir.path())
            .expect("read config dir")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with('.'))
            .collect();
        assert!(
            leftovers.is_empty(),
            "失败后临时文件必须清理: {leftovers:?}"
        );
    }

    #[test]
    fn opencode_go_url_resolves_to_native_client() {
        let mut provider = ProviderConfig {
            id: "opencode-go".to_string(),
            name: String::new(),
            client: Some(ClientKind::OpenAiCompatible),
            api_key: String::new(),
            base_url: "https://opencode.ai/inference/go/openai/v1/chat/completions".to_string(),
            headers: Default::default(),
            enabled: true,
            models: Vec::new(),
            models_fetched_at: None,
        };
        assert_eq!(provider.resolved_client(), ClientKind::OpenCodeGo);

        provider.base_url = "https://api.deepseek.com/v1/chat/completions".to_string();
        assert_eq!(provider.resolved_client(), ClientKind::OpenAiCompatible);
    }

    #[test]
    fn legacy_intent_section_is_tolerated() {
        let json = r#"{
            "models": [],
            "enabled_tools": [],
            "intent": {
                "enabled": true,
                "classifier_model_id": null,
                "per_turn_routing": true,
                "orchestrate": false,
                "route_timeout_ms": 3000
            },
            "intent_routing": { "enabled": true }
        }"#;

        let config: AppConfig =
            serde_json::from_str(json).expect("含已退役 intent 段的旧配置必须能加载");
        assert!(config.default_model.is_none());
    }

    #[test]
    fn harness_defaults_apply_to_legacy_config() {
        let json = r#"{ "models": [], "enabled_tools": [], "intent": {} }"#;
        let config: AppConfig = serde_json::from_str(json).expect("旧配置必须能加载");
        assert_eq!(config.harness.per_segment_turns, 40);
        assert_eq!(config.harness.max_segments, 5);
        assert_eq!(config.harness.total_turns, 200);
        assert_eq!(config.harness.wall_time_limit_secs, 0);
        let budget = config.harness.to_budget();
        assert_eq!(budget.per_segment_turns, 40);
        assert_eq!(budget.max_segments, 5);
        assert_eq!(budget.total_turns, 200);
        assert_eq!(budget.wall_time_limit_secs, 0);
    }

    #[test]
    fn v0_config_gains_fetch_and_now_once() {
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 0;

        assert!(config.migrate_builtin_tools_v1());
        assert!(config.enabled_tools.contains(&"fetch".to_string()));
        assert!(config.enabled_tools.contains(&"now".to_string()));
        assert_eq!(config.schema_version, 1);

        config.enabled_tools.retain(|name| name != "now");
        assert!(!config.migrate_builtin_tools_v1());
        assert!(!config.enabled_tools.contains(&"now".to_string()));
    }

    #[test]
    fn config_migration_enables_shell_control_tools() {
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string(), "shell".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 3;

        assert!(config.migrate_shell_control_tools());
        assert!(config.enabled_tools.contains(&"shell_output".to_string()));
        assert!(config.enabled_tools.contains(&"shell_kill".to_string()));
        assert_eq!(config.schema_version, 4);

        config.enabled_tools.retain(|name| name != "shell_kill");
        assert!(!config.migrate_shell_control_tools());
        assert!(!config.enabled_tools.contains(&"shell_kill".to_string()));
        assert_eq!(config.schema_version, 4);
    }

    #[test]
    fn config_migration_adds_project_overview_tool_once() {
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 4;

        assert!(config.migrate_project_overview_tool());
        assert!(config
            .enabled_tools
            .contains(&"project_overview".to_string()));
        assert_eq!(config.schema_version, 5);

        config
            .enabled_tools
            .retain(|name| name != "project_overview");
        assert!(!config.migrate_project_overview_tool());
        assert!(!config
            .enabled_tools
            .contains(&"project_overview".to_string()));
        assert_eq!(config.schema_version, 5);
    }

    #[test]
    fn config_migration_does_not_duplicate_project_overview_tool() {
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string(), "project_overview".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 4;

        assert!(config.migrate_project_overview_tool());
        let count = config
            .enabled_tools
            .iter()
            .filter(|name| name.as_str() == "project_overview")
            .count();
        assert_eq!(count, 1);
        assert_eq!(config.schema_version, 5);
    }

    #[test]
    fn default_config_enables_project_overview_and_remember_at_schema_v6() {
        let config = AppConfig::default();
        assert!(config
            .enabled_tools
            .contains(&"project_overview".to_string()));
        assert!(config.enabled_tools.contains(&"remember".to_string()));
        assert_eq!(config.schema_version, 6);
    }

    #[test]
    fn config_migration_adds_remember_tool_once() {
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 5;

        assert!(config.migrate_remember_tool());
        assert!(config.enabled_tools.contains(&"remember".to_string()));
        assert_eq!(config.schema_version, 6);

        config.enabled_tools.retain(|name| name != "remember");
        assert!(!config.migrate_remember_tool());
        assert!(!config.enabled_tools.contains(&"remember".to_string()));
        assert_eq!(config.schema_version, 6);
    }

    #[test]
    fn workflow_secrets_encrypted_at_rest_and_decrypted_on_load() {
        let dir = tempfile::tempdir().expect("temp config dir");
        let mut config = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        config
            .workflow_vars
            .insert("EMAIL_TO".to_string(), "ops@example.com".to_string());
        config
            .workflow_secrets
            .insert("API_KEY".to_string(), "super-secret-token".to_string());
        config.save().expect("save config");

        let raw = std::fs::read_to_string(dir.path().join("config.json")).expect("raw config");
        assert!(raw.contains("enc:v1:"));
        assert!(!raw.contains("super-secret-token"));
        assert!(raw.contains("ops@example.com"));

        let loaded = AppConfig::load_from(dir.path()).expect("reload config");
        assert_eq!(
            loaded.workflow_secrets.get("API_KEY").map(String::as_str),
            Some("super-secret-token")
        );
        assert_eq!(
            loaded.workflow_vars.get("EMAIL_TO").map(String::as_str),
            Some("ops@example.com")
        );
    }

    #[test]
    fn workflow_secret_key_file_is_reused_across_saves() {
        let dir = tempfile::tempdir().expect("temp config dir");
        let key_path = dir.path().join("workflow-secrets.key");
        let mut first = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        first
            .workflow_secrets
            .insert("API_KEY".to_string(), "first".to_string());
        first.save().expect("first save");
        let first_key = std::fs::read_to_string(&key_path).expect("key file");

        let mut second = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        second
            .workflow_secrets
            .insert("API_KEY".to_string(), "second".to_string());
        second.save().expect("second save");
        let second_key = std::fs::read_to_string(&key_path).expect("key file");
        assert_eq!(first_key, second_key);

        let loaded = AppConfig::load_from(dir.path()).expect("reload config");
        assert_eq!(
            loaded.workflow_secrets.get("API_KEY").map(String::as_str),
            Some("second")
        );
    }

    fn server_with_env(env: Vec<EnvValue>) -> McpServerConfig {
        McpServerConfig {
            id: "srv-1".to_string(),
            name: "github".to_string(),
            command: "npx".to_string(),
            args: vec!["-y".to_string(), "@anthropic/mcp-server-github".to_string()],
            env: Some(env),
            transport: Default::default(),
            url: None,
            headers: None,
            description: None,
            tags: Vec::new(),
            source: None,
            startup: Default::default(),
            auto_connect: true,
            tool_configs: Default::default(),
            runtime: String::new(),
        }
    }

    #[test]
    fn mcp_env_sensitive_values_encrypted_at_rest_and_decrypted_on_load() {
        let dir = tempfile::tempdir().expect("temp config dir");
        let mut config = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        config.mcp_servers.push(server_with_env(vec![
            EnvValue::new("GITHUB_TOKEN", "ghp-secret-token-1234"),
            EnvValue::new("LOG_LEVEL", "debug").with_sensitive(false),
        ]));
        config.save().expect("save config");

        let raw = std::fs::read_to_string(dir.path().join("config.json")).expect("raw config");
        assert!(raw.contains("enc:v1:"));
        assert!(!raw.contains("ghp-secret-token-1234"));
        assert!(raw.contains("debug"));

        let loaded = AppConfig::load_from(dir.path()).expect("reload config");
        let env = loaded.mcp_servers[0].env.as_ref().expect("env");
        assert_eq!(env[0].value.as_deref(), Some("ghp-secret-token-1234"));
        assert!(env[0].sensitive);
        assert_eq!(env[1].value.as_deref(), Some("debug"));
        assert!(!env[1].sensitive);
    }

    #[test]
    fn mcp_env_legacy_plaintext_config_still_loads() {
        let dir = tempfile::tempdir().expect("temp config dir");
        let raw = r#"{
            "providers": [],
            "enabled_tools": [],
            "schema_version": 6,
            "mcp_servers": [
                {
                    "id": "srv-1",
                    "name": "github",
                    "command": "npx",
                    "args": ["-y", "@anthropic/mcp-server-github"],
                    "env": [["GITHUB_TOKEN", "legacy-plain"]]
                }
            ]
        }"#;
        std::fs::write(dir.path().join("config.json"), raw).expect("write legacy config");
        let loaded = AppConfig::load_from(dir.path()).expect("load legacy config");
        let env = loaded.mcp_servers[0].env.as_ref().expect("env");
        assert_eq!(env[0].value.as_deref(), Some("legacy-plain"));
        assert!(env[0].sensitive);
    }

    #[test]
    fn mcp_env_encryption_failure_does_not_write_plaintext() {
        let dir = tempfile::tempdir().expect("temp config dir");
        std::fs::create_dir_all(dir.path().join("workflow-secrets.key"))
            .expect("block key path with directory");
        let mut config = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        config.mcp_servers.push(server_with_env(vec![EnvValue::new(
            "GITHUB_TOKEN",
            "ghp-must-not-leak",
        )]));
        assert!(config.save().is_err());
        let config_path = dir.path().join("config.json");
        if config_path.exists() {
            let raw = std::fs::read_to_string(&config_path).expect("raw config");
            assert!(!raw.contains("ghp-must-not-leak"));
        }
    }

    #[test]
    fn mcp_env_missing_key_clears_encrypted_values_without_returning_ciphertext() {
        let dir = tempfile::tempdir().expect("temp config dir");
        let mut config = AppConfig {
            config_dir: Some(dir.path().to_path_buf()),
            ..AppConfig::default()
        };
        config.mcp_servers.push(server_with_env(vec![EnvValue::new(
            "GITHUB_TOKEN",
            "ghp-secret-token-1234",
        )]));
        config.save().expect("save config");
        std::fs::remove_file(dir.path().join("workflow-secrets.key")).expect("remove key");
        let loaded = AppConfig::load_from(dir.path()).expect("reload config");
        let env = loaded.mcp_servers[0].env.as_ref().expect("env");
        assert_eq!(env[0].value, None);
    }

    #[test]
    fn memory_config_defaults_to_file_when_absent() {
        let json = r#"{ "models": [], "enabled_tools": [] }"#;
        let config: AppConfig = serde_json::from_str(json).expect("旧配置必须能加载");
        assert_eq!(
            config.memory,
            agent_features::memory::MemoryConfig::default()
        );
        assert_eq!(
            config.memory.provider,
            agent_features::memory::MemoryProviderKind::File
        );
        assert!(config.memory.mcp.is_none());
    }
}

#[cfg(test)]
mod decouple_tests {
    use super::*;

    #[test]
    fn v1_models_migrate_to_providers() {
        let json = r#"{
          "models": [
            {"id":"m1","name":"gpt-4o","display_name":"GPT","provider":"openai","api_key":"sk-1","base_url":null,"is_default":true,"enabled":true,"context_window":null,"max_tokens":null},
            {"id":"m2","name":"gpt-4o-mini","display_name":"mini","provider":"openai","api_key":"","base_url":null,"is_default":false,"enabled":true,"context_window":null,"max_tokens":null}
          ],
          "enabled_tools": [], "schema_version": 1, "intent": {}
        }"#;
        let mut cfg: AppConfig = serde_json::from_str(json).expect("v1 loads");
        cfg.migrate_config();
        assert_eq!(cfg.schema_version, 3);
        let p = cfg.get_provider("openai").expect("openai provider");
        assert_eq!(p.api_key, "sk-1");
        assert_eq!(p.models.len(), 2);
        assert_eq!(p.display_name(), "OpenAI");
        assert_eq!(p.resolved_client(), ClientKind::OpenAi);
        assert_eq!(
            cfg.default_model,
            Some(ModelRef {
                provider: "openai".into(),
                model_id: "gpt-4o".into()
            })
        );
    }

    #[test]
    fn migration_is_idempotent() {
        let json = r#"{"models":[],"providers":[],"default_model":null,"enabled_tools":[],"schema_version":3,"intent":{}}"#;
        let mut cfg: AppConfig = serde_json::from_str(json).expect("v3 loads");
        cfg.migrate_config();
        assert_eq!(cfg.schema_version, 3);
        assert!(cfg.providers.is_empty());
    }

    #[test]
    fn migrates_v2_provider_to_v3_with_preset_metadata() {
        let mut config: AppConfig = serde_json::from_str(
            r#"{
            "providers": [
                {"id":"anthropic","api_key":"k","base_url":"","enabled":true,
                 "models":[{"id":"claude-sonnet-4-6","name":"Claude"}]},
                {"id":"my-gateway","api_key":"k2","base_url":"http://x/v1/chat/completions","enabled":true}
            ],
            "enabled_tools": [],
            "schema_version": 2
        }"#,
        )
        .unwrap();
        config.migrate_config();
        assert_eq!(config.schema_version, 3);
        let anthropic = config.get_provider("anthropic").unwrap();
        assert_eq!(anthropic.display_name(), "Anthropic");
        assert_eq!(anthropic.resolved_client(), ClientKind::Anthropic);
        let custom = config.get_provider("my-gateway").unwrap();
        assert_eq!(custom.display_name(), "my-gateway");
        assert_eq!(custom.resolved_client(), ClientKind::OpenAiCompatible);
        assert_eq!(custom.models.len(), 0);
        config.migrate_config();
        assert_eq!(config.schema_version, 3);
    }

    #[test]
    fn resolved_model_configs_carry_provider_id_client_and_headers() {
        let mut config = AppConfig::default();
        config.upsert_provider(ProviderConfig {
            id: "my-gateway".into(),
            name: "My Gateway".into(),
            client: Some(ClientKind::OpenAiCompatible),
            api_key: "k".into(),
            base_url: "http://x/v1/chat/completions".into(),
            headers: BTreeMap::from([("X-Org".into(), "team".into())]),
            enabled: true,
            models: vec![CachedModel {
                id: "m1".into(),
                name: "M1".into(),
                context_window: Some(32000),
            }],
            models_fetched_at: None,
        });
        let models = config.resolved_model_configs();
        let m = models.iter().find(|m| m.id == "m1").unwrap();
        assert_eq!(m.provider, "my-gateway");
        assert_eq!(m.client, ClientKind::OpenAiCompatible);
        assert_eq!(m.headers.get("X-Org").map(String::as_str), Some("team"));
    }

    #[test]
    fn mcp_audit_retention_defaults_to_ninety_days_and_is_configurable() {
        let defaulted: AppConfig =
            serde_json::from_str(r#"{"enabled_tools":["read"],"providers":[],"schema_version":6}"#)
                .expect("deserialize legacy config");
        assert_eq!(defaulted.mcp_audit_retention_days, 90);
        let custom: AppConfig = serde_json::from_str(
            r#"{"enabled_tools":["read"],"providers":[],"schema_version":6,"mcp_audit_retention_days":14}"#,
        )
        .expect("deserialize custom retention");
        assert_eq!(custom.mcp_audit_retention_days, 14);
    }
}
