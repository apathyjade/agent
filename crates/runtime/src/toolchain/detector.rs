use std::process::Stdio;

use crate::toolchain::{FoundExecutable, PathConflict, RuntimeInfo, RuntimeSource, RuntimeType};

pub struct RuntimeDetector;

impl Default for RuntimeDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeDetector {
    pub fn new() -> Self {
        Self
    }

    pub async fn detect_system(&self, rt: &RuntimeType) -> Option<RuntimeInfo> {
        for cmd in rt.commands() {
            if let Some(info) = self.try_command(rt, cmd).await {
                return Some(info);
            }
        }
        None
    }

    async fn try_command(&self, rt: &RuntimeType, cmd: &str) -> Option<RuntimeInfo> {
        let exec_path = self.resolve_path(cmd).await?;

        let args = rt.version_args();
        let version = self.get_version_with_args(cmd, args).await;

        let available = version.is_some();

        Some(RuntimeInfo {
            runtime_type: rt.clone(),
            display_name: rt.display_name().to_string(),
            source: RuntimeSource::System,
            version: version.clone(),
            installed_versions: Vec::new(),
            executable_path: Some(exec_path),
            error: if available {
                None
            } else {
                Some("版本检测失败".to_string())
            },
            available,
        })
    }

    async fn resolve_path(&self, cmd: &str) -> Option<String> {
        let which_cmd = if cfg!(target_os = "windows") {
            "where"
        } else {
            "which"
        };

        let output = tokio::process::Command::new(which_cmd)
            .arg(cmd)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .await
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let path = String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;

        Some(path)
    }

    async fn get_version_with_args(&self, cmd: &str, args: &[&str]) -> Option<String> {
        let output = tokio::process::Command::new(cmd)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .ok()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if !stderr.is_empty() && stderr.contains(|c: char| c.is_ascii_digit()) {
                return Some(stderr);
            }
            return None;
        }

        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();

        if version.is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if !stderr.is_empty() {
                return Some(stderr);
            }
            return None;
        }

        Some(version)
    }

    pub async fn detect_path_conflicts(&self, rt: &RuntimeType) -> Vec<PathConflict> {
        let mut all_exes = Vec::new();
        for cmd in rt.commands() {
            let paths = self.resolve_all_paths(cmd).await;
            for path in paths {
                let version = self.get_version_for_exe(&path, rt).await;
                all_exes.push(FoundExecutable {
                    path,
                    version,
                    is_active: false,
                });
            }
        }
        if all_exes.is_empty() {
            return vec![];
        }
        all_exes[0].is_active = true;
        let conflict = all_exes.len() > 1;
        vec![PathConflict {
            runtime_type: rt.clone(),
            executables: all_exes,
            conflict,
        }]
    }

    async fn resolve_all_paths(&self, cmd: &str) -> Vec<String> {
        let (which_cmd, which_args) = if cfg!(target_os = "windows") {
            ("where", vec![cmd])
        } else {
            ("which", vec!["-a", cmd])
        };
        let output = tokio::process::Command::new(which_cmd)
            .args(&which_args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .await
            .ok();

        match output {
            Some(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            _ => vec![],
        }
    }

    async fn get_version_for_exe(&self, exe_path: &str, rt: &RuntimeType) -> Option<String> {
        let args = rt.version_args();
        let output = tokio::process::Command::new(exe_path)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .ok()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if !stderr.is_empty() && stderr.contains(|c: char| c.is_ascii_digit()) {
                return Some(stderr);
            }
            return None;
        }

        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if version.is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if !stderr.is_empty() {
                return Some(stderr);
            }
            return None;
        }
        Some(version)
    }
}
