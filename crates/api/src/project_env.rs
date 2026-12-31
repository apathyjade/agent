use agent_core::error::Result;
use agent_runtime::project_env::{
    service as project_service, BoundProject, ProjectDetector, ProjectScanResult, SyncResult,
    WriteVersionFileResult,
};

use crate::state::AppState;

pub async fn scan_project(_state: &AppState, path: String) -> Result<ProjectScanResult> {
    let path = std::path::PathBuf::from(&path);
    ProjectDetector::scan(&path).await
}

pub async fn add_bound_project(state: &AppState, path: String) -> Result<BoundProject> {
    project_service::bind(&state.db, &path).await
}

pub async fn list_bound_projects(state: &AppState) -> Result<Vec<BoundProject>> {
    project_service::list(&state.db).await
}

pub async fn remove_bound_project(state: &AppState, id: String) -> Result<()> {
    project_service::remove(&state.db, &id).await
}

pub async fn sync_project(state: &AppState, id: String) -> Result<SyncResult> {
    let active_managers = state.config.lock().await.active_managers.clone();
    project_service::sync(&state.toolchain, &state.db, &id, &active_managers).await
}

pub async fn write_runtime_version_file(
    _state: &AppState,
    path: String,
) -> Result<WriteVersionFileResult> {
    project_service::write_version_file(std::path::Path::new(&path))
}
