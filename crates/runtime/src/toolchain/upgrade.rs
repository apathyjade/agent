use crate::toolchain::lifecycle;
use crate::toolchain::registry::RuntimeRegistry;
use crate::toolchain::version::compare_versions;
use crate::toolchain::{RuntimeManager, RuntimeType};
use agent_core::error::Result;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VersionUpdate {
    pub runtime_type: RuntimeType,
    pub current_version: String,
    pub latest_version: String,
    pub reason: String,
}

pub async fn check_updates(
    runtime_manager: &RuntimeManager,
    registry: &RuntimeRegistry,
) -> Result<Vec<VersionUpdate>> {
    let mut updates = Vec::new();

    for rt in RuntimeType::all() {
        let info = runtime_manager.detect(rt).await;

        if let Some(ref current) = info.version {
            let lc = lifecycle::for_runtime(rt, current, None);

            if !matches!(
                lc,
                lifecycle::VersionLifecycle::Eol { .. }
                    | lifecycle::VersionLifecycle::Maintenance { .. }
            ) {
                continue;
            }

            let versions = registry.get_versions(rt).await;
            let versions = match versions {
                Ok(v) => v,
                Err(_) => continue,
            };

            let newest = versions
                .iter()
                .filter(|v| v.is_stable)
                .max_by(|a, b| compare_versions(&a.version, &b.version));

            if let Some(nv) = newest {
                if nv.version != *current {
                    updates.push(VersionUpdate {
                        runtime_type: rt.clone(),
                        current_version: current.clone(),
                        latest_version: nv.version.clone(),
                        reason: format!(
                            "{} {}（当前: {}，最新: {}）",
                            rt.display_name(),
                            lc.label(),
                            current,
                            nv.version
                        ),
                    });
                }
            }
        }
    }

    Ok(updates)
}
