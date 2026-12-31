use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tokio::sync::Mutex;

use crate::toolchain::RuntimeType;
use agent_core::error::Result;

use super::sources;

#[derive(Debug, Clone, serde::Deserialize)]
pub struct RuntimeVersion {
    pub runtime_type: RuntimeType,
    pub version: String,
    pub display_name: String,
    pub url: String,
    pub lts: Option<String>,
    pub is_stable: bool,
    pub release_date: Option<String>,
    pub file_size: Option<u64>,
}

impl serde::Serialize for RuntimeVersion {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use crate::toolchain::lifecycle::VersionLifecycle;
        use serde::ser::SerializeStruct;

        let lifecycle = crate::toolchain::lifecycle::for_runtime(
            &self.runtime_type,
            &self.version,
            self.lts.as_deref(),
        );
        let (codename, eol_date): (Option<&str>, Option<&str>) = match &lifecycle {
            VersionLifecycle::Lts { codename } => (Some(codename.as_str()), None),
            VersionLifecycle::Maintenance { eol_date } => (None, eol_date.as_deref()),
            VersionLifecycle::Eol { eol_date } => (None, Some(eol_date.as_str())),
            VersionLifecycle::Latest | VersionLifecycle::Active => (None, None),
        };
        let mut state = serializer.serialize_struct("RuntimeVersion", 11)?;
        state.serialize_field("runtime_type", &self.runtime_type)?;
        state.serialize_field("version", &self.version)?;
        state.serialize_field("display_name", &self.display_name)?;
        state.serialize_field("url", &self.url)?;
        state.serialize_field("lts", &self.lts)?;
        state.serialize_field("is_stable", &self.is_stable)?;
        state.serialize_field("release_date", &self.release_date)?;
        state.serialize_field("file_size", &self.file_size)?;
        state.serialize_field("lifecycle", lifecycle.tag())?;
        state.serialize_field("lifecycle_codename", &codename)?;
        state.serialize_field("lifecycle_eol_date", &eol_date)?;
        state.end()
    }
}

#[async_trait]
pub trait VersionSource: Send + Sync {
    async fn fetch_versions(&self) -> Result<Vec<RuntimeVersion>>;
    fn runtime_type(&self) -> RuntimeType;
}

#[derive(Debug, Clone)]
pub struct CachedVersions {
    pub fetched_at: Instant,
    pub versions: Vec<RuntimeVersion>,
    pub ttl_secs: u64,
}

pub struct RuntimeRegistry {
    sources: HashMap<RuntimeType, Box<dyn VersionSource>>,
    cache: Arc<Mutex<HashMap<RuntimeType, CachedVersions>>>,
}

impl Default for RuntimeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeRegistry {
    pub fn new() -> Self {
        let mut sources: HashMap<RuntimeType, Box<dyn VersionSource>> = HashMap::new();

        sources.insert(
            RuntimeType::Node,
            Box::new(sources::node::NodeVersionSource::new()),
        );
        sources.insert(
            RuntimeType::Python,
            Box::new(sources::python::PythonVersionSource),
        );
        sources.insert(RuntimeType::Go, Box::new(sources::go::GoVersionSource));
        sources.insert(
            RuntimeType::Rust,
            Box::new(sources::rust::RustupVersionSource),
        );
        sources.insert(
            RuntimeType::Java,
            Box::new(sources::java::JavaVersionSource),
        );
        sources.insert(
            RuntimeType::Deno,
            Box::new(sources::deno::DenoVersionSource),
        );
        sources.insert(RuntimeType::Bun, Box::new(sources::bun::BunVersionSource));
        sources.insert(
            RuntimeType::Ruby,
            Box::new(sources::ruby::RubyVersionSource),
        );

        Self {
            sources,
            cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn get_versions(&self, rt: &RuntimeType) -> Result<Vec<RuntimeVersion>> {
        {
            let cache = self.cache.lock().await;
            if let Some(cached) = cache.get(rt) {
                if cached.fetched_at.elapsed().as_secs() < cached.ttl_secs {
                    return Ok(cached.versions.clone());
                }
            }
        }

        self.fetch_and_cache(rt).await
    }

    pub async fn force_refresh(&self, rt: &RuntimeType) -> Result<Vec<RuntimeVersion>> {
        self.fetch_and_cache(rt).await
    }

    async fn fetch_and_cache(&self, rt: &RuntimeType) -> Result<Vec<RuntimeVersion>> {
        let source = self.sources.get(rt).ok_or_else(|| {
            agent_core::error::AppError::NotFound(format!(
                "没有可用的版本源: {}",
                rt.display_name()
            ))
        })?;

        let versions = self.fetch_with_retry(source.as_ref(), rt).await?;

        {
            let mut cache = self.cache.lock().await;
            cache.insert(
                rt.clone(),
                CachedVersions {
                    fetched_at: Instant::now(),
                    versions: versions.clone(),
                    ttl_secs: 3600,
                },
            );
        }

        Ok(versions)
    }

    async fn fetch_with_retry(
        &self,
        source: &dyn VersionSource,
        rt: &RuntimeType,
    ) -> Result<Vec<RuntimeVersion>> {
        let mut last_err = None;
        for attempt in 0..2 {
            match source.fetch_versions().await {
                Ok(v) => return Ok(v),
                Err(e) => {
                    log::warn!(
                        "获取 {} 版本列表失败 (尝试 {}/2): {}",
                        rt.display_name(),
                        attempt + 1,
                        e
                    );
                    last_err = Some(e);
                    if attempt == 0 {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        }
        Err(last_err.unwrap_or_else(|| {
            agent_core::error::AppError::Provider("版本源暂时不可用，请稍后重试".to_string())
        }))
    }

    pub fn has_source(&self, rt: &RuntimeType) -> bool {
        self.sources.contains_key(rt)
    }

    pub fn register_source(&mut self, source: Box<dyn VersionSource>) {
        let rt = source.runtime_type();
        self.sources.insert(rt, source);
    }

    pub fn source_count(&self) -> usize {
        self.sources.len()
    }
}
