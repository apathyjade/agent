use std::sync::Arc;

use semver::{Version, VersionReq};

use crate::toolchain::registry::RuntimeRegistry;
use crate::toolchain::version::compare_versions;
use crate::toolchain::RuntimeType;
use agent_core::error::{AppError, Result};

pub struct VersionResolver {
    registry: Arc<RuntimeRegistry>,
}

impl VersionResolver {
    pub fn new(registry: Arc<RuntimeRegistry>) -> Self {
        Self { registry }
    }

    pub async fn resolve(&self, rt: &RuntimeType, spec: &str) -> Result<String> {
        let spec = spec.trim();

        if spec.is_empty() {
            return Err(AppError::InvalidInput("版本规格不能为空".into()));
        }

        if is_exact_version(spec) {
            return Ok(spec.to_string());
        }

        let versions = self.registry.get_versions(rt).await?;
        if versions.is_empty() {
            return Err(AppError::NotFound(format!(
                "没有可用的 {} 版本信息",
                rt.display_name()
            )));
        }

        match spec.to_lowercase().as_str() {
            "latest" => {
                return versions
                    .iter()
                    .filter(|v| v.is_stable)
                    .max_by(|a, b| compare_versions(&a.version, &b.version))
                    .map(|v| v.version.clone())
                    .ok_or_else(|| AppError::NotFound("未找到最新版本".into()));
            }
            "lts" => {
                return versions
                    .iter()
                    .filter(|v| v.lts.is_some())
                    .max_by(|a, b| compare_versions(&a.version, &b.version))
                    .map(|v| v.version.clone())
                    .ok_or_else(|| AppError::NotFound("未找到 LTS 版本".into()));
            }
            "stable" => {
                return versions
                    .iter()
                    .filter(|v| v.is_stable)
                    .max_by(|a, b| compare_versions(&a.version, &b.version))
                    .map(|v| v.version.clone())
                    .ok_or_else(|| AppError::NotFound("未找到稳定版本".into()));
            }
            _ => {}
        }

        if let Ok(major) = spec.parse::<u64>() {
            if let Some(found) = versions
                .iter()
                .filter(|v| {
                    v.version
                        .split('.')
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                        .is_some_and(|m| m == major)
                })
                .max_by(|a, b| compare_versions(&a.version, &b.version))
            {
                return Ok(found.version.clone());
            }
        }

        if let Ok(req) = VersionReq::parse(spec) {
            let matching: Vec<&crate::toolchain::registry::RuntimeVersion> = versions
                .iter()
                .filter(|v| {
                    Version::parse(&v.version)
                        .map(|parsed| req.matches(&parsed))
                        .unwrap_or(false)
                })
                .collect();

            if let Some(best) = matching
                .iter()
                .max_by(|a, b| compare_versions(&a.version, &b.version))
            {
                return Ok(best.version.clone());
            }
        }

        Ok(spec.to_string())
    }

    pub async fn matches(&self, rt: &RuntimeType, spec: &str, version: &str) -> Result<bool> {
        let spec = spec.trim();
        let version = version.trim();

        if spec == version {
            return Ok(true);
        }

        match spec.to_lowercase().as_str() {
            "latest" | "stable" => {
                let resolved = self.resolve(rt, spec).await?;
                return Ok(resolved == version);
            }
            "lts" => {
                let versions = self.registry.get_versions(rt).await?;
                return Ok(versions
                    .iter()
                    .any(|v| v.version == version && v.lts.is_some()));
            }
            _ => {}
        }

        if let Ok(major) = spec.parse::<u64>() {
            if let Some(v_major) = version
                .split('.')
                .next()
                .and_then(|s| s.parse::<u64>().ok())
            {
                if v_major == major {
                    return Ok(true);
                }
            }
        }

        if let Ok(req) = VersionReq::parse(spec) {
            if let Ok(parsed) = Version::parse(version) {
                return Ok(req.matches(&parsed));
            }
        }

        if version.starts_with(spec) && !spec.ends_with('.') {
            let next = version.chars().nth(spec.len());
            if next == Some('.') || next.is_none() {
                return Ok(true);
            }
        }

        Ok(false)
    }

    pub async fn suggest_upgrade(&self, rt: &RuntimeType, current: &str) -> Result<Option<String>> {
        let versions = self.registry.get_versions(rt).await?;
        if versions.is_empty() {
            return Ok(None);
        }

        let newest = versions
            .iter()
            .filter(|v| v.is_stable)
            .max_by(|a, b| compare_versions(&a.version, &b.version));

        match newest {
            Some(nv) => {
                if compare_versions(&nv.version, current).is_gt() {
                    Ok(Some(nv.version.clone()))
                } else {
                    Ok(None)
                }
            }
            None => Ok(None),
        }
    }
}

fn is_exact_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return false;
    }
    parts.iter().all(|p| p.parse::<u64>().is_ok())
}
