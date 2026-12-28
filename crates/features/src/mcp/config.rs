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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<Vec<(String, String)>>,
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
    pub fn effective_runtime(&self) -> Option<RuntimeType> {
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
    use super::{on_demand_config, McpServerConfig, StartupPolicy};

    fn config(name: &str, launch_on_demand: bool) -> McpServerConfig {
        McpServerConfig {
            id: format!("id-{name}"),
            name: name.to_string(),
            command: "npx".to_string(),
            args: Vec::new(),
            env: None,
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
}
