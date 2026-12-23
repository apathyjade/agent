//! 记忆服务：按配置选择 provider 并委托召回与写入。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::Mutex;

use agent_core::error::{AppError, Result};
use agent_engine::tools::registry::{ToolRegistry, ToolResolver};

use super::config::{MemoryConfig, MemoryProviderKind};
use super::file::FileMemoryProvider;
use super::mcp::McpMemoryProvider;
use super::provider::MemoryProvider;

/// 记忆服务：持有共享工具注册表与全局配置目录，按每次传入的配置构造 provider。
#[derive(Clone)]
pub struct MemoryService {
    tools: Arc<Mutex<ToolRegistry>>,
    resolver: Option<Arc<dyn ToolResolver>>,
    global_config_dir: PathBuf,
}

impl MemoryService {
    /// 用共享工具注册表、全局配置目录与可选按需解析钩子构造。
    pub fn new(
        tools: Arc<Mutex<ToolRegistry>>,
        global_config_dir: PathBuf,
        resolver: Option<Arc<dyn ToolResolver>>,
    ) -> Self {
        Self {
            tools,
            resolver,
            global_config_dir,
        }
    }

    /// 全局配置目录（全局记忆文件位于其下 `memory/MEMORY.md`）。
    pub fn global_config_dir(&self) -> &Path {
        &self.global_config_dir
    }

    /// 按配置构造对应 provider。
    pub fn provider(&self, cfg: &MemoryConfig) -> Result<Box<dyn MemoryProvider>> {
        match cfg.provider {
            MemoryProviderKind::File => Ok(Box::new(FileMemoryProvider::new(
                self.global_config_dir.clone(),
            ))),
            MemoryProviderKind::Mcp => {
                cfg.validate()?;
                let mcp = cfg
                    .mcp
                    .clone()
                    .ok_or_else(|| AppError::InvalidInput("mcp memory config missing".to_string()))?;
                Ok(Box::new(McpMemoryProvider::new(
                    self.tools.clone(),
                    self.resolver.clone(),
                    mcp,
                )))
            }
        }
    }

    /// 委托 provider 召回记忆文本（原始文本，不包标签）。
    pub async fn recall(
        &self,
        cfg: &MemoryConfig,
        query: &str,
        limit: usize,
        workspace: Option<&Path>,
    ) -> Result<Option<String>> {
        let provider = self.provider(cfg)?;
        provider.recall(query, limit, workspace).await
    }

    /// 委托 provider 写入一条记忆。
    pub async fn remember(
        &self,
        cfg: &MemoryConfig,
        content: &str,
        workspace: Option<&Path>,
    ) -> Result<()> {
        let provider = self.provider(cfg)?;
        provider.remember(content, workspace).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::config::{MemoryConfig, MemoryProviderKind};
    use crate::memory::{read_memory_file, write_memory_file};

    #[tokio::test]
    async fn file_provider_recall_reads_project_file() {
        let cfg_dir = tempfile::tempdir().expect("config dir");
        let ws = tempfile::tempdir().expect("workspace");
        let service = MemoryService::new(
            Arc::new(Mutex::new(ToolRegistry::new())),
            cfg_dir.path().to_path_buf(),
            None,
        );
        let project_file = ws.path().join("memory").join("MEMORY.md");
        write_memory_file(&project_file, "- project memory\n").expect("write");
        let out = service
            .recall(&MemoryConfig::default(), "q", 5, Some(ws.path()))
            .await
            .expect("recall");
        assert_eq!(out.as_deref(), Some("- project memory"));
        let _ = read_memory_file(&project_file).expect("read");
    }

    #[tokio::test]
    async fn mcp_provider_without_config_errors() {
        let cfg_dir = tempfile::tempdir().expect("config dir");
        let service = MemoryService::new(
            Arc::new(Mutex::new(ToolRegistry::new())),
            cfg_dir.path().to_path_buf(),
            None,
        );
        let cfg = MemoryConfig {
            provider: MemoryProviderKind::Mcp,
            mcp: None,
        };
        assert!(service.provider(&cfg).is_err());
    }

    #[tokio::test]
    async fn file_config_remember_writes_project_file() {
        let cfg_dir = tempfile::tempdir().expect("config dir");
        let ws = tempfile::tempdir().expect("workspace");
        let service = MemoryService::new(
            Arc::new(Mutex::new(ToolRegistry::new())),
            cfg_dir.path().to_path_buf(),
            None,
        );
        service
            .remember(&MemoryConfig::default(), "note", Some(ws.path()))
            .await
            .expect("remember");
        let content =
            read_memory_file(&ws.path().join("memory").join("MEMORY.md")).expect("read");
        assert_eq!(content, "- note\n");
    }
}
