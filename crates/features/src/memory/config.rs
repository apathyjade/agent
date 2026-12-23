//! 记忆配置类型与校验（文件 / 通用 MCP 桥）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use agent_core::error::{AppError, Result};

/// 记忆 provider 类型。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryProviderKind {
    /// 内置薄文件记忆（默认）。
    #[default]
    File,
    /// 通用 MCP 桥。
    Mcp,
}

/// 顶层记忆配置，持久化在 `AppConfig.memory`。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MemoryConfig {
    /// 使用的 provider。
    pub provider: MemoryProviderKind,
    /// MCP provider 的映射配置。
    pub mcp: Option<McpMemoryConfig>,
}

/// MCP 桥配置：指向某个已连接 MCP 服务器上的召回 / 写入工具。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpMemoryConfig {
    /// MCP 服务器名（等于 `McpServerConfig.name`）。
    pub server: String,
    /// 召回工具映射。
    pub recall: McpRecallConfig,
    /// 写入工具映射。
    pub remember: McpRememberConfig,
}

/// 召回工具参数映射。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpRecallConfig {
    /// 服务器内工具名（不含服务器前缀）。
    pub tool: String,
    /// 查询文本参数名。
    pub query_arg: String,
    /// 结果条数参数名；`None` 表示不传。
    pub limit_arg: Option<String>,
    /// 额外透传参数。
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

/// 写入工具参数映射。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpRememberConfig {
    /// 服务器内工具名（不含服务器前缀）。
    pub tool: String,
    /// 记忆内容参数名。
    pub content_arg: String,
    /// 内容参数形状。
    pub content_shape: ContentShape,
    /// 额外透传参数。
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

/// 写入内容参数形状。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContentShape {
    /// 纯文本字符串（默认）。
    #[default]
    Text,
    /// OpenAI 风格消息数组：`[{ role: "user", content }]`。
    Messages,
}

impl McpMemoryConfig {
    /// 召回工具的完整注册名：`{server}__{tool}`。
    pub fn recall_tool_name(&self) -> String {
        format!("{}__{}", self.server, self.recall.tool)
    }

    /// 写入工具的完整注册名：`{server}__{tool}`。
    pub fn remember_tool_name(&self) -> String {
        format!("{}__{}", self.server, self.remember.tool)
    }
}

impl MemoryConfig {
    /// 校验配置；`File` 恒通过，`Mcp` 要求关键字段非空。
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
