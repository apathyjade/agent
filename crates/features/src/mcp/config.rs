use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};

use agent_runtime::toolchain::RuntimeType;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmationMode {
    #[default]
    AutoAllow,
    ConfirmOnce,
    Deny,
}

impl ConfirmationMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConfirmationMode::AutoAllow => "auto_allow",
            ConfirmationMode::ConfirmOnce => "confirm_once",
            ConfirmationMode::Deny => "deny",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "confirm_once" => ConfirmationMode::ConfirmOnce,
            "deny" => ConfirmationMode::Deny,
            _ => ConfirmationMode::AutoAllow,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolConfig {
    #[serde(default = "default_tool_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub confirmation: ConfirmationMode,
}

fn default_tool_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupPolicy {
    #[serde(default)]
    pub priority: Option<u32>,
    #[serde(default)]
    pub delay_ms: u64,
    #[serde(default = "default_launch_on_startup")]
    pub launch_on_startup: bool,
    #[serde(default)]
    pub launch_on_demand: bool,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_retry_delay_ms")]
    pub retry_delay_ms: u64,
    #[serde(default = "default_health_check_interval_ms")]
    pub health_check_interval_ms: u64,
}

fn default_launch_on_startup() -> bool {
    true
}
fn default_max_retries() -> u32 {
    3
}
fn default_retry_delay_ms() -> u64 {
    2000
}
fn default_health_check_interval_ms() -> u64 {
    30000
}

impl Default for StartupPolicy {
    fn default() -> Self {
        Self {
            priority: Some(10),
            delay_ms: 0,
            launch_on_startup: true,
            launch_on_demand: false,
            max_retries: default_max_retries(),
            retry_delay_ms: default_retry_delay_ms(),
            health_check_interval_ms: default_health_check_interval_ms(),
        }
    }
}

impl StartupPolicy {
    pub fn should_launch_on_startup(&self) -> bool {
        self.launch_on_startup && self.priority.is_some()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionStatus {
    Disabled,
    Waiting,
    Starting,
    Ready,
    Degraded,
    Stopping,
    Stopped,
    Error(String),
}

impl ConnectionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConnectionStatus::Disabled => "disabled",
            ConnectionStatus::Waiting => "waiting",
            ConnectionStatus::Starting => "starting",
            ConnectionStatus::Ready => "ready",
            ConnectionStatus::Degraded => "degraded",
            ConnectionStatus::Stopping => "stopping",
            ConnectionStatus::Stopped => "stopped",
            ConnectionStatus::Error(_) => "error",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, ConnectionStatus::Ready | ConnectionStatus::Degraded)
    }

    pub fn error_message(&self) -> Option<&str> {
        match self {
            ConnectionStatus::Error(msg) => Some(msg.as_str()),
            _ => None,
        }
    }
}

pub fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "passwd",
        "pwd",
        "api_key",
        "apikey",
        "key",
        "credential",
        "auth",
        "cookie",
        "private",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EnvValue {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default)]
    pub sensitive: bool,
}

impl EnvValue {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        let key = key.into();
        let sensitive = is_sensitive_key(&key);
        Self {
            key,
            value: Some(value.into()),
            sensitive,
        }
    }

    pub fn with_sensitive(mut self, sensitive: bool) -> Self {
        self.sensitive = sensitive;
        self
    }

    pub fn plaintext(&self) -> Option<&str> {
        self.value.as_deref().filter(|value| !value.is_empty())
    }
}

impl<'de> Deserialize<'de> for EnvValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        match value {
            serde_json::Value::Array(mut items) => {
                if items.len() != 2 {
                    return Err(serde::de::Error::custom(
                        "env pair must contain key and value",
                    ));
                }
                let key = items
                    .remove(0)
                    .as_str()
                    .map(ToString::to_string)
                    .ok_or_else(|| serde::de::Error::custom("env key must be a string"))?;
                let raw = items.remove(0);
                let value = match raw {
                    serde_json::Value::String(text) => Some(text),
                    serde_json::Value::Null => None,
                    _ => return Err(serde::de::Error::custom("env value must be a string")),
                };
                let sensitive = is_sensitive_key(&key);
                Ok(Self {
                    key,
                    value,
                    sensitive,
                })
            }
            serde_json::Value::Object(map) => {
                let key = map
                    .get("key")
                    .or_else(|| map.get("name"))
                    .and_then(serde_json::Value::as_str)
                    .map(ToString::to_string)
                    .ok_or_else(|| serde::de::Error::custom("env entry requires key"))?;
                let value = match map.get("value") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(serde_json::Value::String(text)) => Some(text.clone()),
                    Some(_) => return Err(serde::de::Error::custom("env value must be a string")),
                };
                let sensitive = map
                    .get("sensitive")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or_else(|| is_sensitive_key(&key));
                Ok(Self {
                    key,
                    value,
                    sensitive,
                })
            }
            _ => Err(serde::de::Error::custom("invalid env entry")),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportType {
    #[default]
    Stdio,
    #[serde(alias = "streamable-http")]
    StreamableHttp,
}

impl TransportType {
    pub fn is_http(self) -> bool {
        matches!(self, TransportType::StreamableHttp)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TransportType::Stdio => "stdio",
            TransportType::StreamableHttp => "streamable_http",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<Vec<EnvValue>>,
    #[serde(default, skip_serializing_if = "TransportType::is_stdio")]
    pub transport: TransportType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<Vec<EnvValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default)]
    pub startup: StartupPolicy,
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "deserialize_auto_connect"
    )]
    pub auto_connect: bool,
    #[serde(default)]
    pub tool_configs: HashMap<String, ToolConfig>,
    #[serde(default)]
    pub runtime: String,
}

impl TransportType {
    fn is_stdio(&self) -> bool {
        *self == TransportType::Stdio
    }
}

fn is_false(b: &bool) -> bool {
    !b
}

fn deserialize_auto_connect<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let val: serde_json::Value = serde_json::Value::deserialize(deserializer)?;
    Ok(val.as_bool().unwrap_or(false))
}

impl McpServerConfig {
    pub fn is_http(&self) -> bool {
        self.transport.is_http()
    }

    pub fn effective_runtime(&self) -> Option<RuntimeType> {
        if self.is_http() {
            return None;
        }
        if self.runtime.is_empty() || self.runtime == "auto" {
            RuntimeType::infer_from_command(&self.command)
        } else {
            self.runtime.parse().ok()
        }
    }

    pub fn should_auto_connect(&self) -> bool {
        if self.startup.launch_on_startup || self.startup.priority.is_some() {
            return true;
        }
        self.auto_connect
    }

    pub fn env_value(&self, key: &str) -> Option<&EnvValue> {
        self.env
            .as_ref()
            .and_then(|entries| entries.iter().find(|entry| entry.key == key))
    }

    pub fn masked_env(&self) -> Vec<EnvValue> {
        mask_entries(self.env.as_deref())
    }

    pub fn masked_headers(&self) -> Vec<EnvValue> {
        mask_entries(self.headers.as_deref())
    }

    pub fn header_value(&self, key: &str) -> Option<&EnvValue> {
        self.headers
            .as_ref()
            .and_then(|entries| entries.iter().find(|entry| entry.key == key))
    }
}

fn mask_entries(entries: Option<&[EnvValue]>) -> Vec<EnvValue> {
    let Some(entries) = entries else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|entry| {
            let value = match &entry.value {
                Some(raw) if raw.is_empty() => None,
                Some(raw) if entry.sensitive => Some(mask_env_value(raw)),
                Some(raw) => Some(raw.clone()),
                None => None,
            };
            EnvValue {
                key: entry.key.clone(),
                value,
                sensitive: entry.sensitive,
            }
        })
        .collect()
}

fn mask_env_value(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 4 {
        return "***".to_string();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("***{tail}")
}

pub fn on_demand_config<'a>(
    configs: &'a [McpServerConfig],
    tool_name: &str,
) -> Option<&'a McpServerConfig> {
    configs
        .iter()
        .filter(|config| config.startup.launch_on_demand)
        .filter(|config| {
            tool_name
                .strip_prefix(config.name.as_str())
                .is_some_and(|rest| rest.starts_with("__") && rest.len() > 2)
        })
        .max_by_key(|config| config.name.len())
}

#[cfg(test)]
mod tests {
    use super::{is_sensitive_key, on_demand_config, EnvValue, McpServerConfig, StartupPolicy};

    fn config(name: &str, launch_on_demand: bool) -> McpServerConfig {
        McpServerConfig {
            id: format!("id-{name}"),
            name: name.to_string(),
            command: "npx".to_string(),
            args: Vec::new(),
            env: None,
            transport: super::TransportType::Stdio,
            url: None,
            headers: None,
            description: None,
            tags: Vec::new(),
            source: None,
            startup: StartupPolicy {
                launch_on_demand,
                ..StartupPolicy::default()
            },
            auto_connect: false,
            tool_configs: Default::default(),
            runtime: String::new(),
        }
    }

    #[test]
    fn matches_on_demand_server_by_tool_prefix() {
        let configs = vec![config("files", true)];
        let found = on_demand_config(&configs, "files__read");
        assert_eq!(found.map(|c| c.name.as_str()), Some("files"));
    }

    #[test]
    fn ignores_servers_without_on_demand() {
        let configs = vec![config("files", false)];
        assert!(on_demand_config(&configs, "files__read").is_none());
    }

    #[test]
    fn requires_double_underscore_separator() {
        let configs = vec![config("file", true)];
        assert!(on_demand_config(&configs, "files__read").is_none());
        assert!(on_demand_config(&configs, "file__").is_none());
        assert!(on_demand_config(&configs, "file").is_none());
    }

    #[test]
    fn prefers_longest_matching_name() {
        let configs = vec![config("file", true), config("file_extra", true)];
        let found = on_demand_config(&configs, "file_extra__read");
        assert_eq!(found.map(|c| c.name.as_str()), Some("file_extra"));
    }

    #[test]
    fn parses_legacy_env_pairs_and_marks_sensitive_keys() {
        let parsed: Vec<EnvValue> = serde_json::from_str(
            r#"[["GITHUB_TOKEN","ghp-123"],["LOG_LEVEL","debug"],["EMPTY_SECRET",null]]"#,
        )
        .expect("legacy env pairs should parse");
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].key, "GITHUB_TOKEN");
        assert_eq!(parsed[0].plaintext(), Some("ghp-123"));
        assert!(parsed[0].sensitive);
        assert_eq!(parsed[1].plaintext(), Some("debug"));
        assert!(!parsed[1].sensitive);
        assert_eq!(parsed[2].plaintext(), None);
        assert!(parsed[2].sensitive);
    }

    #[test]
    fn parses_env_objects_with_explicit_sensitive_flag() {
        let parsed: Vec<EnvValue> = serde_json::from_str(
            r#"[{"key":"DATABASE_URL","value":"postgres://","sensitive":false},{"name":"API_KEY","value":"sk-abc","sensitive":true}]"#,
        )
        .expect("env objects should parse");
        assert_eq!(parsed[0].key, "DATABASE_URL");
        assert!(!parsed[0].sensitive);
        assert_eq!(parsed[1].key, "API_KEY");
        assert!(parsed[1].sensitive);
        assert_eq!(parsed[1].plaintext(), Some("sk-abc"));
    }

    #[test]
    fn detects_sensitive_keys_by_substring() {
        assert!(is_sensitive_key("GITHUB_TOKEN"));
        assert!(is_sensitive_key("db_password"));
        assert!(is_sensitive_key("OPENAI_API_KEY"));
        assert!(is_sensitive_key("X-Auth-Header"));
        assert!(!is_sensitive_key("LOG_LEVEL"));
        assert!(!is_sensitive_key("PATH"));
    }

    #[test]
    fn env_value_finds_entry_by_key() {
        let mut server = config("files", false);
        server.env = Some(vec![
            EnvValue::new("LOG_LEVEL", "info").with_sensitive(false),
            EnvValue::new("GITHUB_TOKEN", "ghp-123"),
        ]);
        assert_eq!(
            server
                .env_value("GITHUB_TOKEN")
                .and_then(EnvValue::plaintext),
            Some("ghp-123")
        );
        assert!(server.env_value("MISSING").is_none());
    }

    #[test]
    fn masked_env_masks_sensitive_and_marks_unset() {
        let mut server = config("files", false);
        server.env = Some(vec![
            EnvValue::new("GITHUB_TOKEN", "ghp-123456"),
            EnvValue::new("API_SECRET", "ab"),
            EnvValue::new("UNSET_TOKEN", "placeholder"),
            EnvValue::new("LOG_LEVEL", "info").with_sensitive(false),
        ]);
        if let Some(entries) = server.env.as_mut() {
            entries[2].value = None;
        }
        let masked = server.masked_env();
        assert_eq!(masked.len(), 4);
        assert_eq!(masked[0].key, "GITHUB_TOKEN");
        assert!(masked[0].sensitive);
        assert_eq!(masked[0].value.as_deref(), Some("***3456"));
        assert_eq!(masked[1].value.as_deref(), Some("***"));
        assert_eq!(masked[2].value, None);
        assert_eq!(masked[3].value.as_deref(), Some("info"));
        assert!(!masked[3].sensitive);
    }

    #[test]
    fn legacy_config_defaults_to_stdio_transport() {
        let server: McpServerConfig = serde_json::from_str(
            r#"{"id":"s1","name":"legacy","command":"npx","args":["-y","pkg"]}"#,
        )
        .expect("legacy config should parse");
        assert_eq!(server.transport, super::TransportType::Stdio);
        assert!(server.url.is_none());
        assert!(server.headers.is_none());
        assert!(server.tags.is_empty());
        assert!(!server.is_http());
    }

    #[test]
    fn parses_streamable_http_config_with_url_headers_and_metadata() {
        let server: McpServerConfig = serde_json::from_str(
            r#"{
                "id":"h1",
                "name":"remote",
                "command":"",
                "args":[],
                "transport":"streamable_http",
                "url":"https://example.com/mcp",
                "headers":[{"key":"Authorization","value":"Bearer tok","sensitive":true}],
                "description":"Remote server",
                "tags":["remote","http"],
                "source":"market"
            }"#,
        )
        .expect("http config should parse");
        assert_eq!(server.transport, super::TransportType::StreamableHttp);
        assert_eq!(server.url.as_deref(), Some("https://example.com/mcp"));
        assert_eq!(
            server
                .headers
                .as_ref()
                .and_then(|entries| entries.first())
                .and_then(|entry| entry.plaintext()),
            Some("Bearer tok")
        );
        assert_eq!(server.description.as_deref(), Some("Remote server"));
        assert_eq!(server.tags, vec!["remote".to_string(), "http".to_string()]);
        assert_eq!(server.source.as_deref(), Some("market"));
        assert!(server.is_http());
        assert!(server.effective_runtime().is_none());
    }

    #[test]
    fn masked_headers_masks_sensitive_values() {
        let mut server = config("remote", false);
        server.transport = super::TransportType::StreamableHttp;
        server.url = Some("https://example.com/mcp".to_string());
        server.headers = Some(vec![
            EnvValue::new("Authorization", "Bearer secret-1234"),
            EnvValue::new("X-Trace", "trace").with_sensitive(false),
        ]);
        let masked = server.masked_headers();
        assert_eq!(masked[0].value.as_deref(), Some("***1234"));
        assert_eq!(masked[1].value.as_deref(), Some("trace"));
    }
}
