use async_trait::async_trait;
use serde::Deserialize;

use crate::toolchain::http_client::get_http_client;
use crate::toolchain::node_integration::{
    ExternalManager, ExternalNodeManager, NodeIntegrationStrategy,
};
use crate::toolchain::platform;
use crate::toolchain::registry::{RuntimeVersion, VersionSource};
use crate::toolchain::version::sort_versions_desc;
use crate::toolchain::RuntimeType;
use agent_core::error::Result;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub enum NodeMirror {
    #[default]
    Official,
    NpmMirror,
    Custom {
        index_url: String,
        download_base: String,
    },
}

impl NodeMirror {
    pub fn index_url(&self) -> &str {
        match self {
            NodeMirror::Official => "https://nodejs.org/dist/index.json",
            NodeMirror::NpmMirror => "https://npmmirror.com/mirrors/node/index.json",
            NodeMirror::Custom { index_url, .. } => index_url,
        }
    }

    pub fn download_url(&self, version: &str, platform: &str, ext: &str) -> String {
        let base = match self {
            NodeMirror::Official => "https://nodejs.org/dist",
            NodeMirror::NpmMirror => "https://npmmirror.com/mirrors/node",
            NodeMirror::Custom { download_base, .. } => download_base.trim_end_matches('/'),
        };
        format!("{base}/v{version}/node-v{version}-{platform}.{ext}")
    }

    pub fn shasums_url(&self, version: &str) -> String {
        let base = match self {
            NodeMirror::Official => "https://nodejs.org/dist",
            NodeMirror::NpmMirror => "https://npmmirror.com/mirrors/node",
            NodeMirror::Custom { download_base, .. } => download_base.trim_end_matches('/'),
        };
        format!("{base}/v{version}/SHASUMS256.txt")
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum WindowsActivationStrategy {
    Symlink,
    PathJunction,
    ProcessPath,
}

#[derive(Debug, Deserialize)]
struct NodeDistEntry {
    version: String,
    lts: serde_json::Value,
    date: String,
    files: Vec<String>,
}

pub struct NodeVersionSource {
    pub strategy: NodeIntegrationStrategy,
    pub mirror: NodeMirror,
    pub verify_checksum: bool,
    #[cfg(target_os = "windows")]
    pub windows_activation: WindowsActivationStrategy,
}

impl NodeVersionSource {
    pub fn new() -> Self {
        Self {
            strategy: NodeIntegrationStrategy::default(),
            mirror: NodeMirror::default(),
            verify_checksum: true,
            #[cfg(target_os = "windows")]
            windows_activation: WindowsActivationStrategy::PathJunction,
        }
    }

    async fn fetch_from_nodejs_org(&self) -> Result<Vec<RuntimeVersion>> {
        let platform_label = platform::node_dist_platform();
        let ext = platform::archive_ext(&RuntimeType::Node);

        let client = get_http_client();
        let response = client
            .get(self.mirror.index_url())
            .send()
            .await
            .map_err(agent_core::error::AppError::Http)?;

        let entries: Vec<NodeDistEntry> = response
            .json()
            .await
            .map_err(agent_core::error::AppError::Http)?;

        let mut versions: Vec<RuntimeVersion> = entries
            .into_iter()
            .filter(|e| {
                let has_platform_file = e.files.iter().any(|f| f.contains(platform_label));
                let is_stable = !matches!(&e.lts, serde_json::Value::Bool(false));
                has_platform_file && is_stable
            })
            .map(|e| {
                let version = e
                    .version
                    .strip_prefix('v')
                    .unwrap_or(&e.version)
                    .to_string();
                let lts = e.lts.as_str().map(|s| s.to_string());
                let url = self.mirror.download_url(&version, platform_label, ext);

                RuntimeVersion {
                    runtime_type: RuntimeType::Node,
                    version: version.clone(),
                    display_name: if let Some(ref codename) = lts {
                        format!("Node.js v{} (LTS - {})", version, codename)
                    } else {
                        format!("Node.js v{}", version)
                    },
                    url,
                    lts,
                    is_stable: true,
                    release_date: Some(e.date),
                    file_size: None,
                }
            })
            .collect();

        sort_versions_desc(&mut versions);

        Ok(versions)
    }

    async fn fetch_from_external_manager(&self) -> Result<Vec<RuntimeVersion>> {
        let managers = ExternalNodeManager::detect_all().await;
        let available: Vec<ExternalManager> = managers
            .into_iter()
            .filter(|(_, available)| *available)
            .map(|(mgr, _)| mgr)
            .collect();

        if available.is_empty() {
            return Err(agent_core::error::AppError::NotFound(
                "未检测到外部 Node.js 版本管理器 (fnm/volta/nvm)".into(),
            ));
        }

        let mut combined = Vec::new();

        for manager in &available {
            let versions = ExternalNodeManager::list_manager_versions(manager).await;
            for ver in versions {
                let url = self.mirror.download_url(
                    &ver,
                    platform::node_dist_platform(),
                    platform::archive_ext(&RuntimeType::Node),
                );
                combined.push(RuntimeVersion {
                    runtime_type: RuntimeType::Node,
                    version: ver.clone(),
                    display_name: format!("Node.js v{} [{}]", ver, manager.name()),
                    url,
                    lts: None,
                    is_stable: true,
                    release_date: None,
                    file_size: None,
                });
            }
        }

        combined.sort_by(|a, b| a.version.cmp(&b.version));
        combined.dedup_by(|a, b| a.version == b.version);

        if combined.is_empty() {
            return Err(agent_core::error::AppError::NotFound(
                "外部管理器已检测到但没有可用的 Node.js 版本".into(),
            ));
        }

        Ok(combined)
    }

    pub async fn verify_download(&self, version: &str, binary: &[u8]) -> Result<bool> {
        if !self.verify_checksum {
            return Ok(true);
        }

        let platform_label = platform::node_dist_platform();
        let ext = platform::archive_ext(&RuntimeType::Node);
        let shasums_url = self.mirror.shasums_url(version);
        let filename = format!("node-v{}-{}.{}", version, platform_label, ext);

        let client = get_http_client();
        let response = client
            .get(&shasums_url)
            .send()
            .await
            .map_err(agent_core::error::AppError::Http)?;

        if !response.status().is_success() {
            log::warn!("无法获取 SHASUMS256.txt ({}), 跳过校验", response.status());
            return Ok(true);
        }

        let text = response
            .text()
            .await
            .map_err(agent_core::error::AppError::Http)?;

        let expected_hash = text
            .lines()
            .find(|line| line.contains(&filename))
            .and_then(|line| line.split_whitespace().next())
            .ok_or_else(|| {
                agent_core::error::AppError::NotFound(format!(
                    "未在 SHASUMS256.txt 中找到 {} 的校验和",
                    filename
                ))
            })?;

        let actual_hash = {
            use sha2::Digest;
            let mut hasher = sha2::Sha256::new();
            hasher.update(binary);
            let result = hasher.finalize();
            format!("{:x}", result)
        };

        if actual_hash != expected_hash {
            return Err(agent_core::error::AppError::InvalidInput(format!(
                "SHA256 校验失败: 期望 {}，实际 {}",
                expected_hash, actual_hash
            )));
        }

        log::info!("SHA256 校验通过: {}", filename);
        Ok(true)
    }

    #[cfg(target_os = "windows")]
    pub fn can_create_symlink() -> bool {
        let tmp_dir = std::env::temp_dir();
        let tmp_link = tmp_dir.join("_agent_symlink_test_node");
        let tmp_target = tmp_dir.join("_agent_symlink_target_node");
        let _ = std::fs::write(&tmp_target, b"test");
        let result = std::os::windows::fs::symlink_file(&tmp_target, &tmp_link);
        let _ = std::fs::remove_file(&tmp_link);
        let _ = std::fs::remove_file(&tmp_target);
        result.is_ok()
    }
}

impl Default for NodeVersionSource {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl VersionSource for NodeVersionSource {
    fn runtime_type(&self) -> RuntimeType {
        RuntimeType::Node
    }

    async fn fetch_versions(&self) -> Result<Vec<RuntimeVersion>> {
        match &self.strategy {
            NodeIntegrationStrategy::Standalone => self.fetch_from_nodejs_org().await,
            NodeIntegrationStrategy::WrapExisting => self.fetch_from_external_manager().await,
            NodeIntegrationStrategy::Hybrid => {
                let external_result = self.fetch_from_external_manager().await;

                match external_result {
                    Ok(mut ext_versions) => {
                        if let Ok(standalone) = self.fetch_from_nodejs_org().await {
                            let existing: std::collections::HashSet<String> =
                                ext_versions.iter().map(|v| v.version.clone()).collect();
                            for v in standalone {
                                if !existing.contains(&v.version) {
                                    ext_versions.push(v);
                                }
                            }
                        }
                        sort_versions_desc(&mut ext_versions);
                        Ok(ext_versions)
                    }
                    Err(_) => self.fetch_from_nodejs_org().await,
                }
            }
        }
    }
}
