use std::path::PathBuf;
use std::process::Stdio;

use tokio::process::Command;

use agent_core::error::Result;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ExternalManager {
    Fnm,
    Volta,
    Nvm,
    NvmWindows,
}

impl ExternalManager {
    pub fn name(&self) -> &'static str {
        match self {
            ExternalManager::Fnm => "fnm",
            ExternalManager::Volta => "volta",
            ExternalManager::Nvm => "nvm",
            ExternalManager::NvmWindows => "nvm-windows",
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub enum NodeIntegrationStrategy {
    Standalone,
    WrapExisting,
    #[default]
    Hybrid,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ExternalManagerStatus {
    pub available: Vec<ExternalManager>,
    pub path: Option<String>,
    pub version: Option<String>,
    pub managed_versions: Vec<String>,
}

pub struct ExternalNodeManager {
    pub strategy: NodeIntegrationStrategy,
}

impl ExternalNodeManager {
    pub fn new(strategy: NodeIntegrationStrategy) -> Self {
        Self { strategy }
    }

    pub async fn detect_all() -> Vec<(ExternalManager, bool)> {
        let mut results = Vec::new();

        let fnm_ok = Self::check_command("fnm", &["--version"]).await;
        results.push((ExternalManager::Fnm, fnm_ok));

        let volta_ok = Self::check_command("volta", &["--version"]).await;
        results.push((ExternalManager::Volta, volta_ok));

        let nvm_ok = Self::detect_nvm().await;
        results.push((ExternalManager::Nvm, nvm_ok));

        let nvmw_ok = Self::check_command("nvm", &["version"]).await;
        if nvmw_ok && !fnm_ok {
            results.push((ExternalManager::NvmWindows, nvmw_ok));
        }

        results
    }

    async fn check_command(cmd: &str, args: &[&str]) -> bool {
        Command::new(cmd)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .await
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    async fn detect_nvm() -> bool {
        if std::env::var("NVM_DIR").is_ok() {
            return true;
        }
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        let candidate_paths = [
            PathBuf::from(&home).join(".nvm").join("nvm.sh"),
            PathBuf::from(&home).join(".nvm").join("nvm-exec"),
            PathBuf::from(&home)
                .join(".config")
                .join("nvm")
                .join("nvm.sh"),
        ];
        candidate_paths.iter().any(|p| p.exists())
    }

    pub async fn get_manager_node_version(manager: &ExternalManager) -> Option<String> {
        match manager {
            ExternalManager::Fnm => {
                let out = Command::new("fnm")
                    .args(["current"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .output()
                    .await
                    .ok()?;
                if out.status.success() {
                    let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !ver.is_empty() {
                        Some(ver)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            ExternalManager::Volta => {
                let out = Command::new("volta")
                    .args(["list", "node", "--format", "plain"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .output()
                    .await
                    .ok()?;
                if out.status.success() {
                    let output = String::from_utf8_lossy(&out.stdout);
                    output.lines().next().and_then(|line| {
                        line.split_whitespace()
                            .nth(1)
                            .map(|s| s.trim_start_matches('v').to_string())
                    })
                } else {
                    None
                }
            }
            ExternalManager::Nvm => {
                let out = Command::new("bash")
                    .args(["-lc", "nvm current 2>/dev/null"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .output()
                    .await
                    .ok()?;
                if out.status.success() {
                    let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !ver.is_empty() {
                        Some(ver)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            ExternalManager::NvmWindows => {
                let out = Command::new("nvm")
                    .args(["list"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .output()
                    .await
                    .ok()?;
                if out.status.success() {
                    let output = String::from_utf8_lossy(&out.stdout);
                    output.lines().find(|l| l.contains('*')).and_then(|l| {
                        l.split_whitespace()
                            .find(|w| w.contains('.'))
                            .map(|s| s.to_string())
                    })
                } else {
                    None
                }
            }
        }
    }

    pub async fn list_manager_versions(manager: &ExternalManager) -> Vec<String> {
        let result = match manager {
            ExternalManager::Fnm => {
                Self::run_cmd_parse_lines("fnm", &["list"], |line| {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        return None;
                    }
                    let ver = trimmed
                        .trim_start_matches('→')
                        .trim()
                        .trim_start_matches('v');
                    if ver.is_empty() {
                        None
                    } else {
                        Some(ver.to_string())
                    }
                })
                .await
            }
            ExternalManager::Volta => {
                Self::run_cmd_parse_lines("volta", &["list", "node", "--format", "plain"], |line| {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with("Node.js") {
                        return None;
                    }
                    let ver = trimmed.split_whitespace().next()?;
                    let ver = ver.trim_start_matches('v');
                    if ver.is_empty() {
                        None
                    } else {
                        Some(ver.to_string())
                    }
                })
                .await
            }
            ExternalManager::Nvm => {
                Self::run_cmd_parse_lines(
                    "bash",
                    &["-lc", "nvm list --no-alias 2>/dev/null"],
                    |line| {
                        let trimmed = line.trim();
                        if trimmed.is_empty() || trimmed == "->" {
                            return None;
                        }
                        let ver = trimmed
                            .trim_start_matches("->")
                            .trim()
                            .trim_start_matches('v');
                        if ver.is_empty() {
                            None
                        } else {
                            Some(ver.to_string())
                        }
                    },
                )
                .await
            }
            ExternalManager::NvmWindows => {
                Self::run_cmd_parse_lines("nvm", &["list"], |line| {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.contains("---") || trimmed.contains("Current")
                    {
                        return None;
                    }
                    let ver = trimmed.split_whitespace().find(|w| w.contains('.'))?;
                    Some(ver.to_string())
                })
                .await
            }
        };
        result.unwrap_or_default()
    }

    async fn run_cmd_parse_lines<F>(cmd: &str, args: &[&str], parser: F) -> Option<Vec<String>>
    where
        F: Fn(&str) -> Option<String>,
    {
        let out = Command::new(cmd)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .await
            .ok()?;
        if out.status.success() {
            let output = String::from_utf8_lossy(&out.stdout);
            Some(output.lines().filter_map(parser).collect())
        } else {
            None
        }
    }

    pub async fn install_via_manager(manager: &ExternalManager, version: &str) -> Result<()> {
        match manager {
            ExternalManager::Fnm => {
                let status = Command::new("fnm")
                    .args(["install", version])
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .status()
                    .await
                    .map_err(|e| {
                        agent_core::error::AppError::InvalidInput(format!(
                            "fnm install 失败: {}",
                            e
                        ))
                    })?;
                if !status.success() {
                    return Err(agent_core::error::AppError::InvalidInput(
                        "fnm install 返回非零退出码".into(),
                    ));
                }
            }
            ExternalManager::Volta => {
                let install_arg = format!("node@{}", version);
                let status = Command::new("volta")
                    .args(["install", &install_arg])
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .status()
                    .await
                    .map_err(|e| {
                        agent_core::error::AppError::InvalidInput(format!(
                            "volta install 失败: {}",
                            e
                        ))
                    })?;
                if !status.success() {
                    return Err(agent_core::error::AppError::InvalidInput(
                        "volta install 返回非零退出码".into(),
                    ));
                }
            }
            ExternalManager::Nvm => {
                let status = Command::new("bash")
                    .args(["-lc", &format!("nvm install {} 2>/dev/null", version)])
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .status()
                    .await
                    .map_err(|e| {
                        agent_core::error::AppError::InvalidInput(format!(
                            "nvm install 失败: {}",
                            e
                        ))
                    })?;
                if !status.success() {
                    return Err(agent_core::error::AppError::InvalidInput(
                        "nvm install 返回非零退出码".into(),
                    ));
                }
            }
            ExternalManager::NvmWindows => {
                let status = Command::new("nvm")
                    .args(["install", version])
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .status()
                    .await
                    .map_err(|e| {
                        agent_core::error::AppError::InvalidInput(format!(
                            "nvm install 失败: {}",
                            e
                        ))
                    })?;
                if !status.success() {
                    return Err(agent_core::error::AppError::InvalidInput(
                        "nvm install 返回非零退出码".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub async fn switch_via_manager(manager: &ExternalManager, version: &str) -> Result<()> {
        match manager {
            ExternalManager::Fnm => {
                let status = Command::new("fnm")
                    .args(["use", version])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await
                    .map_err(|e| {
                        agent_core::error::AppError::InvalidInput(format!("fnm use 失败: {}", e))
                    })?;
                if !status.success() {
                    return Err(agent_core::error::AppError::InvalidInput(format!(
                        "fnm use {} 失败",
                        version
                    )));
                }
            }
            ExternalManager::Volta => {
                let pin_arg = format!("node@{}", version);
                let _ = Command::new("volta")
                    .args(["pin", &pin_arg])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
            }
            ExternalManager::Nvm => {
                let status = Command::new("bash")
                    .args(["-lc", &format!("nvm use {} 2>/dev/null", version)])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await
                    .map_err(|e| {
                        agent_core::error::AppError::InvalidInput(format!("nvm use 失败: {}", e))
                    })?;
                if !status.success() {
                    return Err(agent_core::error::AppError::InvalidInput(format!(
                        "nvm use {} 失败",
                        version
                    )));
                }
            }
            ExternalManager::NvmWindows => {
                let status = Command::new("nvm")
                    .args(["use", version])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await
                    .map_err(|e| {
                        agent_core::error::AppError::InvalidInput(format!("nvm use 失败: {}", e))
                    })?;
                if !status.success() {
                    return Err(agent_core::error::AppError::InvalidInput(format!(
                        "nvm use {} 失败",
                        version
                    )));
                }
            }
        }
        Ok(())
    }
}
