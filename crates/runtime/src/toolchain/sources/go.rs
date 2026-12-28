use async_trait::async_trait;
use serde::Deserialize;

use crate::toolchain::http_client::get_http_client;
use crate::toolchain::platform;
use crate::toolchain::registry::{RuntimeVersion, VersionSource};
use crate::toolchain::version::sort_versions_desc;
use crate::toolchain::RuntimeType;
use agent_core::error::Result;

#[derive(Debug, Deserialize)]
struct GoDistEntry {
    version: String,
    stable: bool,
    files: Vec<GoFile>,
}

#[derive(Debug, Deserialize)]
struct GoFile {
    filename: String,
    os: String,
    arch: String,
    #[allow(dead_code)]
    sha256: String,
    size: Option<u64>,
}

pub struct GoVersionSource;

impl GoVersionSource {
    fn strip_go_prefix(version: &str) -> String {
        version.strip_prefix("go").unwrap_or(version).to_string()
    }
}

#[async_trait]
impl VersionSource for GoVersionSource {
    fn runtime_type(&self) -> RuntimeType {
        RuntimeType::Go
    }

    async fn fetch_versions(&self) -> Result<Vec<RuntimeVersion>> {
        let current_os = platform::go_platform_os();
        let current_arch = platform::go_platform_arch();

        let client = get_http_client();
        let response = client
            .get("https://go.dev/dl/?mode=json")
            .send()
            .await
            .map_err(agent_core::error::AppError::Http)?;

        let entries: Vec<GoDistEntry> = response
            .json()
            .await
            .map_err(agent_core::error::AppError::Http)?;

        let mut versions: Vec<RuntimeVersion> = entries
            .into_iter()
            .filter(|e| e.stable)
            .filter_map(|e| {
                let version = Self::strip_go_prefix(&e.version);

                let matching_file = e
                    .files
                    .iter()
                    .find(|f| f.os == current_os && f.arch == current_arch)?;

                let url = format!("https://dl.google.com/go/{}", matching_file.filename);

                Some(RuntimeVersion {
                    runtime_type: RuntimeType::Go,
                    version: version.clone(),
                    display_name: format!("Go {}", version),
                    url,
                    lts: None,
                    is_stable: true,
                    release_date: None,
                    file_size: matching_file.size,
                })
            })
            .collect();

        sort_versions_desc(&mut versions);

        Ok(versions)
    }
}
