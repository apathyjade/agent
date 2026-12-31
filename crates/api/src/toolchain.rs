use crate::state::AppState;
use crate::ui::Ui;
use agent_core::error::{AppError, Result};
use agent_runtime::toolchain::lifecycle::for_runtime;
use agent_runtime::toolchain::manager_detector::{self, VersionManager};
use agent_runtime::toolchain::registry::RuntimeVersion;
use agent_runtime::toolchain::{
    DiskUsageItem, InstallProgress, InstalledVersion, PathConflict, RuntimeDetector, RuntimeInfo,
    RuntimeType, VersionLifecycle, VersionUpdate,
};

pub async fn list_runtimes(state: &AppState) -> Result<Vec<RuntimeInfo>> {
    Ok(state.toolchain.manager.detect_all().await)
}

pub async fn get_cached_runtimes(state: &AppState) -> Result<Vec<RuntimeInfo>> {
    Ok(state.toolchain.manager.get_all_cached().await)
}

pub async fn refresh_runtime(state: &AppState, runtime_type: String) -> Result<RuntimeInfo> {
    let rt: RuntimeType = runtime_type.parse()?;
    Ok(state.toolchain.manager.detect(&rt).await)
}

pub async fn install_runtime(
    state: &AppState,
    runtime_type: String,
    version: Option<String>,
) -> Result<RuntimeInfo> {
    let rt: RuntimeType = runtime_type.parse()?;
    let manager = current_active_manager(state, &rt).await;

    let ui = Ui::from_state(state);
    let on_progress = move |progress: InstallProgress| {
        ui.emit("install_progress", &progress);
    };

    state
        .toolchain
        .install(&rt, version, manager.as_deref(), on_progress)
        .await
}

pub async fn list_available_versions(
    state: &AppState,
    runtime_type: String,
) -> Result<Vec<RuntimeVersion>> {
    let rt: RuntimeType = runtime_type.parse()?;
    state.toolchain.registry.get_versions(&rt).await
}

pub async fn refresh_version_cache(
    state: &AppState,
    runtime_type: String,
) -> Result<Vec<RuntimeVersion>> {
    let rt: RuntimeType = runtime_type.parse()?;
    state.toolchain.registry.force_refresh(&rt).await
}

pub async fn list_installed_versions(
    state: &AppState,
    runtime_type: String,
) -> Result<Vec<InstalledVersion>> {
    let rt: RuntimeType = runtime_type.parse()?;
    Ok(state.toolchain.manager.list_installed_versions(&rt).await)
}

pub async fn switch_runtime_version(
    state: &AppState,
    runtime_type: String,
    version: String,
) -> Result<RuntimeInfo> {
    let rt: RuntimeType = runtime_type.parse()?;
    let manager = current_active_manager(state, &rt).await;
    state
        .toolchain
        .switch(&rt, &version, manager.as_deref())
        .await
}

pub async fn uninstall_runtime_version(
    state: &AppState,
    runtime_type: String,
    version: String,
) -> Result<RuntimeInfo> {
    let rt: RuntimeType = runtime_type.parse()?;
    let manager = current_active_manager(state, &rt).await;
    state
        .toolchain
        .uninstall(&rt, &version, manager.as_deref())
        .await
}

pub async fn open_version_directory(
    state: &AppState,
    runtime_type: String,
    version: String,
) -> Result<String> {
    let rt: RuntimeType = runtime_type.parse()?;
    let install_dir = state.toolchain.manager.get_install_dir().await;
    let version_dir = install_dir.join(rt.dir_name()).join(&version);

    if !version_dir.exists() {
        return Err(AppError::NotFound(format!(
            "版本目录不存在: {}",
            version_dir.display()
        )));
    }

    let path_str = version_dir.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&path_str)
            .spawn()
            .map_err(|e| AppError::InvalidInput(format!("打开目录失败: {}", e)))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path_str)
            .spawn()
            .map_err(|e| AppError::InvalidInput(format!("打开目录失败: {}", e)))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path_str)
            .spawn()
            .map_err(|e| AppError::InvalidInput(format!("打开目录失败: {}", e)))?;
    }

    log::info!("已打开版本目录: {}", path_str);
    Ok(path_str)
}

pub async fn get_runtime_install_dir(state: &AppState) -> Result<String> {
    let path = state.toolchain.manager.get_install_dir().await;
    Ok(path.to_string_lossy().to_string())
}

pub async fn set_runtime_install_dir(state: &AppState, dir: String) -> Result<String> {
    let new_dir = std::path::PathBuf::from(&dir);
    state
        .toolchain
        .manager
        .set_install_dir(new_dir.clone())
        .await;
    {
        let mut config = state.config.lock().await;
        config.runtime_install_dir = Some(dir);
        config.save()?;
    }
    let path = state.toolchain.manager.get_install_dir().await;
    Ok(path.to_string_lossy().to_string())
}

pub async fn validate_runtime(state: &AppState, runtime_type: String) -> Result<String> {
    let rt: RuntimeType = runtime_type.parse()?;
    match state.toolchain.manager.validate_runtime(&rt).await {
        Ok(()) => Ok(format!("✅ {} 可用", rt.display_name())),
        Err(msg) => Ok(msg),
    }
}

pub async fn get_version_managers(runtime_type: String) -> Result<Vec<VersionManager>> {
    let rt: RuntimeType = runtime_type.parse()?;
    Ok(manager_detector::detect_managers(&rt))
}

pub async fn set_active_manager(
    state: &AppState,
    runtime_type: String,
    manager_id: String,
) -> Result<()> {
    let rt: RuntimeType = runtime_type.parse()?;
    let mut config = state.config.lock().await;
    config.active_managers.insert(rt.to_string(), manager_id);
    config.save()?;
    Ok(())
}

pub async fn get_active_manager(state: &AppState, runtime_type: String) -> Result<Option<String>> {
    let rt: RuntimeType = runtime_type.parse()?;
    let config = state.config.lock().await;
    Ok(config.active_managers.get(&rt.to_string()).cloned())
}

pub async fn install_manager_tool(manager_id: String, download_url: String) -> Result<String> {
    let temp_dir = std::env::temp_dir().join(format!("manager_install_{}", manager_id));
    reset_temp_dir(&temp_dir)?;

    let filename = download_url
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}.tar.gz", manager_id));
    let dest = temp_dir.join(&filename);

    download_to(&download_url, &dest).await?;
    extract_archive(&dest, &temp_dir, &filename)?;

    let Some(binary) = find_manager_binary(&temp_dir, &manager_id, 1) else {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(invalid_input(format!(
            "无法在下载文件中找到 {} 可执行文件",
            manager_id
        )));
    };

    let result = install_binary(&binary, &manager_id);
    let _ = std::fs::remove_dir_all(&temp_dir);
    result
}

#[allow(clippy::disallowed_methods)]
pub async fn suggest_runtime_for_command(
    state: &AppState,
    command: String,
) -> Result<serde_json::Value> {
    if let Some(runtime_type) = RuntimeType::infer_from_command(&command) {
        let info = state.toolchain.manager.detect(&runtime_type).await;
        Ok(serde_json::json!({
            "runtime_type": runtime_type,
            "available": info.available,
            "version": info.version,
            "source": info.source,
            "display_name": runtime_type.display_name(),
        }))
    } else {
        Ok(serde_json::json!({
            "runtime_type": null,
            "available": false,
            "display_name": null,
            "error": format!("无法从命令 '{}' 推断运行时类型", command),
        }))
    }
}

pub async fn set_runtime_default(
    state: &AppState,
    runtime_type: String,
    version: String,
) -> Result<()> {
    let rt: RuntimeType = runtime_type.parse()?;
    state
        .toolchain
        .aliases
        .set_default(&rt, version.clone())
        .await;
    let mut config = state.config.lock().await;
    config.runtime_defaults.insert(rt.to_string(), version);
    config.save()?;
    Ok(())
}

pub async fn get_runtime_default(state: &AppState, runtime_type: String) -> Result<Option<String>> {
    let rt: RuntimeType = runtime_type.parse()?;
    Ok(state.toolchain.aliases.get_default(&rt).await)
}

pub async fn resolve_version(
    state: &AppState,
    runtime_type: String,
    version_spec: String,
) -> Result<String> {
    let rt: RuntimeType = runtime_type.parse()?;
    state.toolchain.resolver.resolve(&rt, &version_spec).await
}

pub async fn check_runtime_updates(state: &AppState) -> Result<Vec<VersionUpdate>> {
    state.toolchain.check_updates().await
}

pub async fn detect_path_conflicts(_state: &AppState) -> Result<Vec<PathConflict>> {
    let mut conflicts = Vec::new();
    for rt in RuntimeType::all() {
        let detector = RuntimeDetector::new();
        let result = detector.detect_path_conflicts(rt).await;
        conflicts.extend(result);
    }
    Ok(conflicts)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HealthCheckItem {
    pub runtime_type: RuntimeType,
    pub status: String,
    pub message: String,
    pub detail: Option<String>,
}

pub async fn runtime_health_check(state: &AppState) -> Result<Vec<HealthCheckItem>> {
    let runtimes = state.toolchain.manager.detect_all().await;
    Ok(runtimes.into_iter().map(health_item).collect())
}

fn health_item(info: RuntimeInfo) -> HealthCheckItem {
    let display_name = info.display_name.clone();
    if !info.available {
        return HealthCheckItem {
            runtime_type: info.runtime_type,
            status: "warning".into(),
            message: format!("未检测到 {}", display_name),
            detail: info.error,
        };
    }
    let version = info.version.clone().unwrap_or_default();
    let lifecycle = for_runtime(&info.runtime_type, &version, None);
    let (status, message) = match &lifecycle {
        VersionLifecycle::Eol { eol_date } => (
            "error",
            format!(
                "{} {} 已停止维护 (EOL: {})",
                display_name, version, eol_date
            ),
        ),
        VersionLifecycle::Maintenance { eol_date } => (
            "warning",
            match eol_date {
                Some(date) => format!("{} {} 处于维护期 (EOL: {})", display_name, version, date),
                None => format!("{} {} 处于维护期", display_name, version),
            },
        ),
        _ => ("healthy", format!("{} {} 运行正常", display_name, version)),
    };
    HealthCheckItem {
        runtime_type: info.runtime_type,
        status: status.into(),
        message,
        detail: info.executable_path,
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BatchInstallItem {
    pub runtime_type: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BatchInstallResult {
    pub runtime_type: String,
    pub version: String,
    pub success: bool,
    pub error: Option<String>,
}

pub async fn batch_install_runtimes(
    state: &AppState,
    installs: Vec<BatchInstallItem>,
) -> Result<Vec<BatchInstallResult>> {
    let mut results = Vec::new();
    for item in installs {
        let rt = item.runtime_type.parse()?;
        let manager = current_active_manager(state, &rt).await;

        let ui = Ui::from_state(state);
        let on_progress = move |progress: InstallProgress| {
            ui.emit("install_progress", &progress);
        };

        match state
            .toolchain
            .install(&rt, item.version.clone(), manager.as_deref(), on_progress)
            .await
        {
            Ok(info) => {
                results.push(BatchInstallResult {
                    runtime_type: item.runtime_type,
                    version: info.version.unwrap_or_default(),
                    success: info.available,
                    error: info.error,
                });
            }
            Err(error) => {
                results.push(BatchInstallResult {
                    runtime_type: item.runtime_type,
                    version: item.version.unwrap_or_default(),
                    success: false,
                    error: Some(error.to_string()),
                });
            }
        }
    }
    Ok(results)
}

pub async fn get_runtime_disk_usage(state: &AppState) -> Result<Vec<DiskUsageItem>> {
    Ok(state.toolchain.manager.get_all_disk_usage().await)
}

async fn current_active_manager(state: &AppState, rt: &RuntimeType) -> Option<String> {
    let config = state.config.lock().await;
    config.active_managers.get(&rt.to_string()).cloned()
}

fn invalid_input(error: impl std::fmt::Display) -> AppError {
    AppError::InvalidInput(error.to_string())
}

fn reset_temp_dir(dir: &std::path::Path) -> Result<()> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(invalid_input)?;
    }
    std::fs::create_dir_all(dir).map_err(invalid_input)?;
    Ok(())
}

async fn download_to(url: &str, dest: &std::path::Path) -> Result<()> {
    let client = reqwest::Client::new();
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| invalid_input(format!("下载失败: {}", e)))?;

    let content = response
        .bytes()
        .await
        .map_err(|e| invalid_input(format!("读取响应失败: {}", e)))?;

    std::fs::write(dest, &content).map_err(invalid_input)
}

fn extract_archive(
    dest: &std::path::Path,
    temp_dir: &std::path::Path,
    filename: &str,
) -> Result<()> {
    let extension = filename.to_lowercase();

    if extension.ends_with(".tar.gz") || extension.ends_with(".tgz") {
        let file = std::fs::File::open(dest).map_err(invalid_input)?;
        let decoder = flate2::read::GzDecoder::new(file);
        let mut archive = tar::Archive::new(decoder);
        archive
            .unpack(temp_dir)
            .map_err(|e| invalid_input(format!("解压失败: {}", e)))?;
    } else if extension.ends_with(".zip") {
        let file = std::fs::File::open(dest).map_err(invalid_input)?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| invalid_input(format!("解压 zip 失败: {}", e)))?;
        archive
            .extract(temp_dir)
            .map_err(|e| invalid_input(format!("解压 zip 失败: {}", e)))?;
    } else if extension.ends_with(".gz") {
        let file = std::fs::File::open(dest).map_err(invalid_input)?;
        let mut decoder = flate2::read::GzDecoder::new(file);
        let mut out = std::fs::File::create(temp_dir.join("output")).map_err(invalid_input)?;
        std::io::copy(&mut decoder, &mut out).map_err(invalid_input)?;
    }

    Ok(())
}

fn find_manager_binary(
    dir: &std::path::Path,
    manager_id: &str,
    depth: usize,
) -> Option<std::path::PathBuf> {
    let wanted = manager_id.to_lowercase();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_file() {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if stem == manager_id || stem.to_lowercase() == wanted {
                return Some(path);
            }
        } else if path.is_dir() && depth > 0 {
            if let Some(found) = find_manager_binary(&path, manager_id, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn install_binary(binary: &std::path::Path, manager_id: &str) -> Result<String> {
    let install_dir = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("agent")
        .join("bin");
    std::fs::create_dir_all(&install_dir).map_err(invalid_input)?;

    let target_name = if cfg!(target_os = "windows") {
        format!("{}.exe", manager_id)
    } else {
        manager_id.to_string()
    };
    let target = install_dir.join(&target_name);

    std::fs::copy(binary, &target)
        .map_err(|e| invalid_input(format!("复制可执行文件失败: {}", e)))?;

    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))
            .map_err(invalid_input)?;
    }

    Ok(format!("{} 已安装到 {}", manager_id, target.display()))
}
