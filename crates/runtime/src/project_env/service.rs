use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::toolchain::RuntimeServices;
use agent_core::db::models::BoundProjectModel;
use agent_core::db::repository::Database;
use agent_core::error::{AppError, Result};

use super::detector::{
    BoundProject, ProjectDetector, ProjectRuntimeRequirement, RuntimeVersionFile, SyncAction,
    SyncResult,
};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WriteVersionFileResult {
    pub path: String,
    pub created: bool,
    pub runtimes: HashMap<String, String>,
    pub content: String,
}

pub fn write_version_file(dir: &Path) -> Result<WriteVersionFileResult> {
    let path = dir.join(".runtime-version");
    let (mut file, created) = if path.exists() {
        let content = std::fs::read_to_string(&path)?;
        (RuntimeVersionFile::parse(&content)?, false)
    } else {
        (RuntimeVersionFile::default(), true)
    };

    let local = ProjectDetector::detect_local_requirements(dir);
    let mut seen = HashSet::new();
    for requirement in local {
        let key = requirement.runtime_type.to_string();
        if seen.insert(key.clone()) {
            file.runtimes.insert(key, requirement.version_spec);
        }
    }

    let content = file.to_yaml()?;
    std::fs::write(&path, &content)?;
    Ok(WriteVersionFileResult {
        path: path.to_string_lossy().to_string(),
        created,
        runtimes: file.runtimes,
        content,
    })
}

pub async fn list(db: &Arc<Mutex<Database>>) -> Result<Vec<BoundProject>> {
    let db = db.lock().await;
    let models = db.list_bound_projects()?;
    Ok(models.into_iter().map(bound_project_from_model).collect())
}

pub async fn bind(db: &Arc<Mutex<Database>>, path: &str) -> Result<BoundProject> {
    let project_path = std::path::PathBuf::from(path);
    let name = project_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    let scan = ProjectDetector::scan(&project_path).await?;

    let db = db.lock().await;
    let model = db.add_bound_project(path, &name)?;
    if scan.requirements.is_empty() {
        return Ok(bound_project_from_model(model));
    }

    let updated = BoundProjectModel {
        requirements: Some(serde_json::to_string(&scan.requirements)?),
        ..model
    };
    db.update_bound_project(&updated)?;
    Ok(BoundProject {
        id: updated.id,
        path: updated.path,
        name: updated.name,
        auto_sync: updated.auto_sync,
        last_scan: updated.last_scan,
        requirements: scan.requirements,
        created_at: updated.created_at,
        updated_at: updated.updated_at,
    })
}

pub async fn remove(db: &Arc<Mutex<Database>>, id: &str) -> Result<()> {
    let db = db.lock().await;
    db.remove_bound_project(id)
}

pub async fn sync(
    services: &RuntimeServices,
    db: &Arc<Mutex<Database>>,
    id: &str,
    active_managers: &HashMap<String, String>,
) -> Result<SyncResult> {
    let model = {
        let db = db.lock().await;
        db.get_bound_project(id)?
            .ok_or_else(|| AppError::NotFound(format!("项目 {} 未找到", id)))?
    };
    let requirements = decode_requirements(model.requirements.as_deref());

    let mut actions = Vec::new();
    let mut all_success = true;

    for requirement in requirements {
        let rt = requirement.runtime_type.clone();
        let active_manager = active_managers.get(&rt.to_string()).map(String::as_str);
        let current = services.detect(&rt).await.version.unwrap_or_default();

        let target = match services.resolve(&rt, &requirement.version_spec).await {
            Ok(target) => target,
            Err(_) => {
                all_success = false;
                actions.push(skipped(
                    &requirement,
                    current,
                    requirement.version_spec.clone(),
                ));
                continue;
            }
        };

        if current == target {
            actions.push(SyncAction {
                runtime_type: rt,
                action: "already_matched".into(),
                from_version: Some(current),
                to_version: target,
                success: true,
            });
            continue;
        }

        match services.switch(&rt, &target, active_manager).await {
            Ok(_) => actions.push(SyncAction {
                runtime_type: rt,
                action: "switch".into(),
                from_version: Some(current),
                to_version: target,
                success: true,
            }),
            Err(_) => {
                match services
                    .install(&rt, Some(target.clone()), active_manager, |_| {})
                    .await
                {
                    Ok(_) => match services.switch(&rt, &target, active_manager).await {
                        Ok(_) => actions.push(SyncAction {
                            runtime_type: rt,
                            action: "install".into(),
                            from_version: Some(current),
                            to_version: target,
                            success: true,
                        }),
                        Err(_) => {
                            all_success = false;
                            actions.push(skipped(&requirement, current, target));
                        }
                    },
                    Err(_) => {
                        all_success = false;
                        actions.push(skipped(&requirement, current, target));
                    }
                }
            }
        }
    }

    {
        let db = db.lock().await;
        let updated = BoundProjectModel {
            last_scan: Some(chrono::Utc::now().to_rfc3339()),
            ..model
        };
        db.update_bound_project(&updated)?;
    }

    Ok(SyncResult {
        project_id: id.to_string(),
        actions,
        success: all_success,
        error: if all_success {
            None
        } else {
            Some("部分运行时未能同步".into())
        },
    })
}

fn skipped(requirement: &ProjectRuntimeRequirement, current: String, target: String) -> SyncAction {
    SyncAction {
        runtime_type: requirement.runtime_type.clone(),
        action: "skipped".into(),
        from_version: Some(current),
        to_version: target,
        success: false,
    }
}

fn bound_project_from_model(model: BoundProjectModel) -> BoundProject {
    BoundProject {
        id: model.id,
        path: model.path,
        name: model.name,
        auto_sync: model.auto_sync,
        last_scan: model.last_scan,
        requirements: decode_requirements(model.requirements.as_deref()),
        created_at: model.created_at,
        updated_at: model.updated_at,
    }
}

pub fn decode_requirements(raw: Option<&str>) -> Vec<ProjectRuntimeRequirement> {
    raw.and_then(|value| serde_json::from_str(value).ok())
        .unwrap_or_default()
}
