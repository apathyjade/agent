//! 工具开关的纯 Rust 实现。
//!
//! 「已注册」与「已启用」是两件事：注册表里的工具始终存在，是否对模型
//! 可见由 `AppConfig::enabled_tools` 决定。

use agent_core::error::{AppError, Result};
use agent_engine::tools::base::ToolInfo;
use agent_engine::tools::shell_process::ProcessInfo;

use crate::state::AppState;

/// 列出所有已注册工具。
///
/// `enabled` 直接来自注册表——它在构造时已按配置初始化、在 `toggle_tool`
/// 时同步更新，这里再用配置覆盖只会引入两份真相。
pub async fn list_tools(state: &AppState) -> Result<Vec<ToolInfo>> {
    let tools = state.tools.lock().await;
    Ok(tools.catalog())
}

/// 启用或禁用某个工具，并同步到配置。
///
/// 工具未注册时返回 `NotFound`（禁用不存在的工具没有意义）。
pub async fn toggle_tool(state: &AppState, name: String, enabled: bool) -> Result<()> {
    let mut tools = state.tools.lock().await;
    let mut config = state.config.lock().await;

    // 先确认工具存在。
    if !tools.list().iter().any(|t| t.name == name) {
        return Err(AppError::NotFound(format!("Tool {} not found", name)));
    }

    tools.toggle(&name, enabled)?;

    if enabled {
        if !config.enabled_tools.contains(&name) {
            config.enabled_tools.push(name);
        }
    } else {
        config.enabled_tools.retain(|t| t != &name);
    }

    config.save()
}

/// 合并「恢复默认」后的启用列表：保留 MCP 等非内置条目，内置条目以出厂默认为准。
pub fn merge_reset_enabled(
    current: &[String],
    builtin_defaults: &[String],
    is_builtin: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut merged: Vec<String> = current
        .iter()
        .filter(|name| !is_builtin(name))
        .cloned()
        .collect();
    for name in builtin_defaults {
        if !merged.iter().any(|item| item == name) {
            merged.push(name.clone());
        }
    }
    merged
}

/// 把内置工具恢复到出厂启用状态；MCP 工具的配置条目原样保留。
pub async fn reset_tools(state: &AppState) -> Result<Vec<ToolInfo>> {
    let mut tools = state.tools.lock().await;
    let mut config = state.config.lock().await;

    let builtin_enabled = tools.reset_builtin_enabled();
    config.enabled_tools = merge_reset_enabled(&config.enabled_tools, &builtin_enabled, |name| {
        tools.is_builtin(name)
    });
    config.save()?;
    Ok(tools.catalog())
}

/// 列出全部后台 shell 进程（按启动时间倒序）。
pub fn list_shell_processes(state: &AppState) -> Result<Vec<ProcessInfo>> {
    Ok(state.shell_processes.list())
}

/// 结束一个后台 shell 进程；未知或已结束的 id 幂等返回 `false`。
pub async fn kill_shell_process(state: &AppState, id: String) -> Result<bool> {
    Ok(state.shell_processes.kill(&id).await)
}

/// 回复一次工具审批请求。
///
/// 找不到对应请求（已超时或已回复）时返回 `NotFound`，前端据此收起弹窗。
pub async fn respond_tool_approval(state: &AppState, id: String, approved: bool) -> Result<()> {
    if state.approval.respond(&id, approved) {
        Ok(())
    } else {
        Err(AppError::NotFound(format!(
            "Tool approval request '{}' not found or already answered",
            id
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::merge_reset_enabled;

    #[test]
    fn reset_restores_builtin_and_keeps_mcp() {
        let current = vec![
            "read".to_string(),
            "srv__foo".to_string(),
            "now".to_string(),
        ];
        let defaults = vec!["read".to_string(), "now".to_string()];
        let is_builtin = |name: &str| !name.contains("__");

        let merged = merge_reset_enabled(&current, &defaults, is_builtin);

        assert!(merged.contains(&"srv__foo".to_string()), "MCP 条目必须保留");
        assert!(merged.contains(&"read".to_string()));
        assert!(merged.contains(&"now".to_string()));
        let read_count = merged.iter().filter(|name| name.as_str() == "read").count();
        assert_eq!(read_count, 1, "不得出现重复条目");
    }

    /// 未知的后台进程 id 必须幂等返回 `false`，不能报错。
    #[tokio::test]
    async fn kill_unknown_process_returns_false() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = crate::state::Paths {
            data_dir: dir.path().join("data"),
            config_dir: dir.path().join("config"),
            resource_dir: dir.path().join("resource"),
        };
        let state = crate::state::AppState::new(
            std::sync::Arc::new(agent_core::events::RecordingSink::default()),
            paths,
        )
        .expect("AppState should build");

        let killed = super::kill_shell_process(&state, "bg-nope".to_string())
            .await
            .expect("kill_unknown_process_returns_false");
        assert!(!killed);
    }
}
