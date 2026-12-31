use agent_api::state::AppState;
use agent_api::toolchain::BatchInstallItem;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, optional_str, required_str, serialization_failure};

pub async fn list_runtimes(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let runtimes = agent_api::toolchain::list_runtimes(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(runtimes).map_err(|error| serialization_failure(&error))
}

pub async fn get_cached_runtimes(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let runtimes = agent_api::toolchain::get_cached_runtimes(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(runtimes).map_err(|error| serialization_failure(&error))
}

pub async fn refresh_runtime(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let info = agent_api::toolchain::refresh_runtime(state, required_str(params, "runtime_type")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(info).map_err(|error| serialization_failure(&error))
}

pub async fn install_runtime(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let info = agent_api::toolchain::install_runtime(
        state,
        required_str(params, "runtime_type")?,
        optional_str(params, "version")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(info).map_err(|error| serialization_failure(&error))
}

pub async fn list_available_versions(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let versions =
        agent_api::toolchain::list_available_versions(state, required_str(params, "runtime_type")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(versions).map_err(|error| serialization_failure(&error))
}

pub async fn refresh_version_cache(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let versions =
        agent_api::toolchain::refresh_version_cache(state, required_str(params, "runtime_type")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(versions).map_err(|error| serialization_failure(&error))
}

pub async fn list_installed_versions(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let versions =
        agent_api::toolchain::list_installed_versions(state, required_str(params, "runtime_type")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(versions).map_err(|error| serialization_failure(&error))
}

pub async fn switch_runtime_version(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let info = agent_api::toolchain::switch_runtime_version(
        state,
        required_str(params, "runtime_type")?,
        required_str(params, "version")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(info).map_err(|error| serialization_failure(&error))
}

pub async fn uninstall_runtime_version(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let info = agent_api::toolchain::uninstall_runtime_version(
        state,
        required_str(params, "runtime_type")?,
        required_str(params, "version")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(info).map_err(|error| serialization_failure(&error))
}

pub async fn open_version_directory(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let path = agent_api::toolchain::open_version_directory(
        state,
        required_str(params, "runtime_type")?,
        required_str(params, "version")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(path).map_err(|error| serialization_failure(&error))
}

pub async fn get_runtime_install_dir(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let path = agent_api::toolchain::get_runtime_install_dir(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(path).map_err(|error| serialization_failure(&error))
}

pub async fn set_runtime_install_dir(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let path = agent_api::toolchain::set_runtime_install_dir(state, required_str(params, "dir")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(path).map_err(|error| serialization_failure(&error))
}

pub async fn validate_runtime(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let status =
        agent_api::toolchain::validate_runtime(state, required_str(params, "runtime_type")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(status).map_err(|error| serialization_failure(&error))
}

pub async fn get_version_managers(_state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let managers =
        agent_api::toolchain::get_version_managers(required_str(params, "runtime_type")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(managers).map_err(|error| serialization_failure(&error))
}

pub async fn set_active_manager(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::toolchain::set_active_manager(
        state,
        required_str(params, "runtime_type")?,
        required_str(params, "manager_id")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn get_active_manager(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let manager =
        agent_api::toolchain::get_active_manager(state, required_str(params, "runtime_type")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(manager).map_err(|error| serialization_failure(&error))
}

pub async fn install_manager_tool(_state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let summary = agent_api::toolchain::install_manager_tool(
        required_str(params, "manager_id")?,
        required_str(params, "download_url")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(summary).map_err(|error| serialization_failure(&error))
}

pub async fn suggest_runtime_for_command(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let suggestion =
        agent_api::toolchain::suggest_runtime_for_command(state, required_str(params, "command")?)
            .await
            .map_err(internal)?;
    Ok(suggestion)
}

pub async fn set_runtime_default(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::toolchain::set_runtime_default(
        state,
        required_str(params, "runtime_type")?,
        required_str(params, "version")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn get_runtime_default(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let version =
        agent_api::toolchain::get_runtime_default(state, required_str(params, "runtime_type")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(version).map_err(|error| serialization_failure(&error))
}

pub async fn resolve_version(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let version = agent_api::toolchain::resolve_version(
        state,
        required_str(params, "runtime_type")?,
        required_str(params, "version_spec")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(version).map_err(|error| serialization_failure(&error))
}

pub async fn check_runtime_updates(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let updates = agent_api::toolchain::check_runtime_updates(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(updates).map_err(|error| serialization_failure(&error))
}

pub async fn detect_path_conflicts(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let conflicts = agent_api::toolchain::detect_path_conflicts(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(conflicts).map_err(|error| serialization_failure(&error))
}

pub async fn batch_install_runtimes(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let installs: Vec<BatchInstallItem> = serde_json::from_value(
        params
            .get("installs")
            .cloned()
            .ok_or_else(|| invalid_params("installs"))?,
    )
    .map_err(|_| invalid_params("installs"))?;
    let results = agent_api::toolchain::batch_install_runtimes(state, installs)
        .await
        .map_err(internal)?;
    serde_json::to_value(results).map_err(|error| serialization_failure(&error))
}

pub async fn get_runtime_disk_usage(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let usage = agent_api::toolchain::get_runtime_disk_usage(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(usage).map_err(|error| serialization_failure(&error))
}

pub async fn runtime_health_check(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let items = agent_api::toolchain::runtime_health_check(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(items).map_err(|error| serialization_failure(&error))
}
