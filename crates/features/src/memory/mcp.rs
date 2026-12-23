//! 通用 MCP 桥记忆 provider：把已连接 MCP 服务器的工具包装成记忆源。

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Map, Value};
use tokio::sync::Mutex;

use agent_core::error::{AppError, Result};
use agent_engine::tools::convert::ToolEntry;
use agent_engine::tools::registry::{ToolRegistry, ToolResolver};

use super::config::{ContentShape, McpMemoryConfig, McpRecallConfig, McpRememberConfig};
use super::provider::MemoryProvider;

/// 构造召回工具的参数对象：先放 `extra_args`，后写查询与上限（后者覆盖前者）。
pub fn build_recall_args(cfg: &McpRecallConfig, query: &str, limit: usize) -> Value {
    let mut map: Map<String, Value> = BTreeMap::new()
        .into_iter()
        .chain(cfg.extra_args.clone())
        .collect();
    map.insert(cfg.query_arg.clone(), Value::String(query.to_string()));
    if let Some(limit_arg) = &cfg.limit_arg {
        map.insert(limit_arg.clone(), json!(limit));
    }
    Value::Object(map)
}

/// 构造写入工具的参数对象：先放 `extra_args`，再按内容形状写内容参数。
pub fn build_remember_args(cfg: &McpRememberConfig, content: &str) -> Value {
    let mut map: Map<String, Value> = BTreeMap::new()
        .into_iter()
        .chain(cfg.extra_args.clone())
        .collect();
    let value = match cfg.content_shape {
        ContentShape::Text => Value::String(content.to_string()),
        ContentShape::Messages => {
            json!([{ "role": "user", "content": content }])
        }
    };
    map.insert(cfg.content_arg.clone(), value);
    Value::Object(map)
}

/// MCP 桥记忆 provider。
pub struct McpMemoryProvider {
    tools: Arc<Mutex<ToolRegistry>>,
    resolver: Option<Arc<dyn ToolResolver>>,
    config: McpMemoryConfig,
}

impl McpMemoryProvider {
    /// 用共享工具注册表、可选按需解析钩子与 MCP 配置构造。
    pub fn new(
        tools: Arc<Mutex<ToolRegistry>>,
        resolver: Option<Arc<dyn ToolResolver>>,
        config: McpMemoryConfig,
    ) -> Self {
        Self {
            tools,
            resolver,
            config,
        }
    }

    /// 查找工具；查不到时先释放注册表锁再经 `resolver` 按需解析，再查一次。
    async fn resolve_entry(&self, full_name: &str) -> Result<ToolEntry> {
        let first = {
            let guard = self.tools.lock().await;
            guard.get(full_name)
        };
        if let Ok(entry) = first {
            return Ok(entry);
        }
        if let Some(resolver) = &self.resolver {
            if resolver.resolve(full_name).await {
                let guard = self.tools.lock().await;
                if let Ok(entry) = guard.get(full_name) {
                    return Ok(entry);
                }
            }
        }
        Err(AppError::Tool(format!("Tool '{}' not found", full_name)))
    }
}

#[async_trait]
impl MemoryProvider for McpMemoryProvider {
    async fn recall(
        &self,
        query: &str,
        limit: usize,
        _workspace: Option<&Path>,
    ) -> Result<Option<String>> {
        let full_name = self.config.recall_tool_name();
        let entry = self.resolve_entry(&full_name).await?;
        let args = build_recall_args(&self.config.recall, query, limit);
        let output = entry
            .tool
            .run(args)
            .await
            .map_err(|err| AppError::Tool(format!("mcp recall failed: {err}")))?;
        let text = output.render();
        if text.trim().is_empty() {
            Ok(None)
        } else {
            Ok(Some(text))
        }
    }

    async fn remember(&self, content: &str, _workspace: Option<&Path>) -> Result<()> {
        let full_name = self.config.remember_tool_name();
        let entry = self.resolve_entry(&full_name).await?;
        let args = build_remember_args(&self.config.remember, content);
        entry
            .tool
            .run(args)
            .await
            .map_err(|err| AppError::Tool(format!("mcp remember failed: {err}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use agent_core::error::Result;
    use tokio::sync::Mutex;

    use crate::memory::config::{
        ContentShape, McpMemoryConfig, McpRecallConfig, McpRememberConfig,
    };
    use crate::memory::MemoryProvider;

    fn recall_cfg() -> McpRecallConfig {
        McpRecallConfig {
            tool: "search".to_string(),
            query_arg: "q".to_string(),
            limit_arg: None,
            extra_args: BTreeMap::new(),
        }
    }

    #[test]
    fn recall_args_merges_extra_and_overrides_query() {
        let mut cfg = recall_cfg();
        cfg.extra_args
            .insert("scope".to_string(), serde_json::json!("all"));
        cfg.extra_args
            .insert("q".to_string(), serde_json::json!("stale"));
        cfg.limit_arg = Some("top_k".to_string());
        let args = build_recall_args(&cfg, "hello", 5);
        assert_eq!(
            args,
            serde_json::json!({ "scope": "all", "q": "hello", "top_k": 5 })
        );
    }

    #[test]
    fn recall_args_omits_limit_when_unset() {
        let cfg = recall_cfg();
        let args = build_recall_args(&cfg, "hello", 5);
        assert_eq!(args, serde_json::json!({ "q": "hello" }));
    }

    #[test]
    fn remember_args_text_shape() {
        let cfg = McpRememberConfig::default();
        let args = build_remember_args(&cfg, "note");
        assert_eq!(args, serde_json::json!({ "content": "note" }));
    }

    #[test]
    fn remember_args_messages_shape() {
        let cfg = McpRememberConfig {
            content_shape: ContentShape::Messages,
            ..Default::default()
        };
        let args = build_remember_args(&cfg, "note");
        assert_eq!(
            args,
            serde_json::json!({ "content": [{ "role": "user", "content": "note" }] })
        );
    }

    #[test]
    fn remember_extra_args_merged() {
        let mut extra_args = std::collections::BTreeMap::new();
        extra_args.insert("user_id".to_string(), serde_json::json!("u1"));
        let cfg = McpRememberConfig {
            content_arg: "text".to_string(),
            extra_args,
            ..McpRememberConfig::default()
        };
        let args = build_remember_args(&cfg, "note");
        assert_eq!(args, serde_json::json!({ "user_id": "u1", "text": "note" }));
    }

    #[tokio::test]
    async fn recall_errors_when_tool_missing() -> Result<()> {
        let tools = Arc::new(Mutex::new(ToolRegistry::new()));
        let cfg = McpMemoryConfig {
            server: "mem".to_string(),
            recall: recall_cfg(),
            remember: McpRememberConfig::default(),
        };
        let provider = McpMemoryProvider::new(tools, None, cfg);
        let result = provider.recall("q", 5, None).await;
        assert!(result.is_err());
        Ok(())
    }
}
