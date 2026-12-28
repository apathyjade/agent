use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use agent_core::error::{AppError, Result};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryProviderKind {
    #[default]
    File,
    Mcp,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MemoryConfig {
    pub provider: MemoryProviderKind,
    pub mcp: Option<McpMemoryConfig>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpMemoryConfig {
    pub server: String,
    pub recall: McpRecallConfig,
    pub remember: McpRememberConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpRecallConfig {
    pub tool: String,
    pub query_arg: String,
    pub limit_arg: Option<String>,
    pub extra_args: BTreeMap<String, serde_json::Value>,
}

impl Default for McpRecallConfig {
    fn default() -> Self {
        Self {
            tool: String::new(),
            query_arg: "query".to_string(),
            limit_arg: None,
            extra_args: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpRememberConfig {
    pub tool: String,
    pub content_arg: String,
    pub content_shape: ContentShape,
    pub extra_args: BTreeMap<String, serde_json::Value>,
}

impl Default for McpRememberConfig {
    fn default() -> Self {
        Self {
            tool: String::new(),
            content_arg: "content".to_string(),
            content_shape: ContentShape::Text,
            extra_args: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContentShape {
    #[default]
    Text,
    Messages,
}

impl McpMemoryConfig {
    pub fn recall_tool_name(&self) -> String {
        format!("{}__{}", self.server, self.recall.tool)
    }

    pub fn remember_tool_name(&self) -> String {
        format!("{}__{}", self.server, self.remember.tool)
    }
}

impl MemoryConfig {
    pub fn validate(&self) -> Result<()> {
        if self.provider == MemoryProviderKind::File {
            return Ok(());
        }
        let Some(mcp) = &self.mcp else {
            return Err(AppError::InvalidInput(
                "mcp memory config missing".to_string(),
            ));
        };
        if mcp.server.trim().is_empty()
            || mcp.recall.tool.trim().is_empty()
            || mcp.recall.query_arg.trim().is_empty()
            || mcp.remember.tool.trim().is_empty()
            || mcp.remember.content_arg.trim().is_empty()
        {
            return Err(AppError::InvalidInput(
                "mcp memory config has empty required field".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_memory_config_is_file() {
        let cfg = MemoryConfig::default();
        assert_eq!(cfg.provider, MemoryProviderKind::File);
        assert!(cfg.mcp.is_none());
    }

    #[test]
    fn memory_config_round_trips_json() {
        let cfg = MemoryConfig {
            provider: MemoryProviderKind::Mcp,
            mcp: Some(McpMemoryConfig::default()),
        };
        let text = serde_json::to_string(&cfg).expect("serialize");
        let back: MemoryConfig = serde_json::from_str(&text).expect("deserialize");
        assert_eq!(cfg, back);
    }

    #[test]
    fn validate_rejects_mcp_without_config() {
        let cfg = MemoryConfig {
            provider: MemoryProviderKind::Mcp,
            mcp: None,
        };
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn validate_rejects_empty_mcp_field() {
        let cfg = MemoryConfig {
            provider: MemoryProviderKind::Mcp,
            mcp: Some(McpMemoryConfig {
                server: String::new(),
                ..Default::default()
            }),
        };
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn validate_accepts_minimal_mcp_config() {
        let cfg = MemoryConfig {
            provider: MemoryProviderKind::Mcp,
            mcp: Some(McpMemoryConfig {
                server: "mem".to_string(),
                recall: McpRecallConfig {
                    tool: "search".to_string(),
                    ..Default::default()
                },
                remember: McpRememberConfig {
                    tool: "add".to_string(),
                    ..Default::default()
                },
            }),
        };
        assert!(cfg.validate().is_ok());
    }
}
