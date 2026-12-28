use async_trait::async_trait;
use serde::Deserialize;

use crate::toolchain::http_client::get_http_client;
use crate::toolchain::platform;
use crate::toolchain::registry::{RuntimeVersion, VersionSource};
use crate::toolchain::RuntimeType;
use agent_core::error::Result;

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[allow(dead_code)]
    name: String,
    #[allow(dead_code)]
    published_at: String,
}

const FALLBACK_VERSIONS: &[&str] = &["3.13.3", "3.12.10", "3.11.12", "3.10.20"];

pub struct PythonVersionSource;

impl PythonVersionSource {
    fn build_download_url(&self, version: &str, tag: &str) -> String {
        let platform_label = platform::rust_triple();
        let ext = platform::archive_ext(&RuntimeType::Python);
        let archive_name = format!(
            "cpython-{}+{}-{}-install_only",
            version, tag, platform_label
        );
        format!(
            "https://github.com/astral-sh/python-build-standalone/releases/download/{}/{}",
            tag, archive_name
        ) + "."
            + ext
    }

    fn parse_versions_from_release(&self, release: &GitHubRelease) -> Vec<(String, String)> {
        let tag = &release.tag_name;
        FALLBACK_VERSIONS
            .iter()
            .map(|v| (v.to_string(), tag.clone()))
            .collect()
    }

    fn build_versions(&self, version_tag_pairs: Vec<(String, String)>) -> Vec<RuntimeVersion> {
        version_tag_pairs
            .into_iter()
            .map(|(version, tag)| {
                let url = self.build_download_url(&version, &tag);
                RuntimeVersion {
                    runtime_type: RuntimeType::Python,
                    version: version.clone(),
                    display_name: format!("Python {}", version),
                    url,
                    lts: None,
                    is_stable: true,
                    release_date: None,
                    file_size: None,
                }
            })
            .collect()
    }
}

#[async_trait]
impl VersionSource for PythonVersionSource {
    fn runtime_type(&self) -> RuntimeType {
        RuntimeType::Python
    }

    async fn fetch_versions(&self) -> Result<Vec<RuntimeVersion>> {
        let client = get_http_client();
        match client
            .get("https://api.github.com/repos/astral-sh/python-build-standalone/releases?per_page=5")
            .header("User-Agent", "agent-runtime-manager/1.0")
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                if let Ok(releases) = response.json::<Vec<GitHubRelease>>().await {
                    if let Some(latest) = releases.first() {
                        let pairs = self.parse_versions_from_release(latest);
                        return Ok(self.build_versions(pairs));
                    }
                }
            }
            Ok(response) => {
                log::warn!(
                    "GitHub API returned {} for Python versions, using fallback",
                    response.status()
                );
            }
            Err(e) => {
                log::warn!("Failed to fetch Python versions from GitHub: {}, using fallback", e);
            }
        }

        let default_tag = "20260510";
        let pairs: Vec<(String, String)> = FALLBACK_VERSIONS
            .iter()
            .map(|v| (v.to_string(), default_tag.to_string()))
            .collect();
        Ok(self.build_versions(pairs))
    }
}
