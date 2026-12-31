use std::collections::HashMap;
use std::path::Path;

use crate::toolchain::RuntimeType;
use agent_core::error::{AppError, Result};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BoundProject {
    pub id: String,
    pub path: String,
    pub name: String,
    pub auto_sync: bool,
    pub last_scan: Option<String>,
    pub requirements: Vec<ProjectRuntimeRequirement>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectRuntimeRequirement {
    pub runtime_type: RuntimeType,
    pub version_spec: String,
    pub source_file: String,
    pub resolved_version: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectScanResult {
    pub project_path: String,
    pub project_name: String,
    pub requirements: Vec<ProjectRuntimeRequirement>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SyncResult {
    pub project_id: String,
    pub actions: Vec<SyncAction>,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SyncAction {
    pub runtime_type: RuntimeType,
    pub action: String,
    pub from_version: Option<String>,
    pub to_version: String,
    pub success: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Hooks {
    #[serde(default)]
    pub post_checkout: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RuntimeVersionFile {
    pub version: u32,
    #[serde(default)]
    pub runtimes: HashMap<String, String>,
    #[serde(default)]
    pub aliases: HashMap<String, String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub hooks: Hooks,
}

impl Default for RuntimeVersionFile {
    fn default() -> Self {
        Self {
            version: 1,
            runtimes: HashMap::new(),
            aliases: HashMap::new(),
            env: HashMap::new(),
            hooks: Hooks::default(),
        }
    }
}

impl RuntimeVersionFile {
    pub fn parse(content: &str) -> Result<Self> {
        let file: RuntimeVersionFile = serde_yaml::from_str(content)
            .map_err(|e| AppError::InvalidInput(format!("无法解析 .runtime-version: {e}")))?;
        if file.version != 1 {
            return Err(AppError::InvalidInput(format!(
                "不支持的 .runtime-version 版本: {}",
                file.version
            )));
        }
        Ok(file)
    }

    pub fn to_yaml(&self) -> Result<String> {
        serde_yaml::to_string(self)
            .map_err(|e| AppError::InvalidInput(format!("无法序列化 .runtime-version: {e}")))
    }

    pub fn to_requirements(&self) -> Vec<ProjectRuntimeRequirement> {
        let mut keys: Vec<&String> = self.runtimes.keys().collect();
        keys.sort();
        let mut requirements = Vec::new();
        for key in keys {
            if let Ok(rt) = key.parse::<RuntimeType>() {
                requirements.push(ProjectRuntimeRequirement {
                    runtime_type: rt,
                    version_spec: self.runtimes[key].clone(),
                    source_file: ".runtime-version".into(),
                    resolved_version: None,
                });
            }
        }
        requirements
    }
}

pub struct ProjectDetector;

impl ProjectDetector {
    pub async fn scan(path: &Path) -> Result<ProjectScanResult> {
        let project_name = Self::project_name_from_path(path);
        let mut requirements = Vec::new();
        let mut errors = Vec::new();

        let runtime_version_path = path.join(".runtime-version");
        if runtime_version_path.exists() {
            match Self::parse_runtime_version(&runtime_version_path) {
                Some(reqs) => {
                    requirements = reqs;
                    return Ok(ProjectScanResult {
                        project_path: path.to_string_lossy().to_string(),
                        project_name,
                        requirements,
                        errors,
                    });
                }
                None => {
                    errors.push(format!("无法解析 {} 中的 .runtime-version", path.display()));
                }
            }
        }

        requirements.extend(Self::detect_local_requirements(path));

        Ok(ProjectScanResult {
            project_path: path.to_string_lossy().to_string(),
            project_name,
            requirements,
            errors,
        })
    }

    pub fn detect_local_requirements(path: &Path) -> Vec<ProjectRuntimeRequirement> {
        let mut requirements = Vec::new();

        let nvmrc_path = path.join(".nvmrc");
        if nvmrc_path.exists() {
            if let Some(spec) = Self::parse_nvmrc(&nvmrc_path) {
                requirements.push(ProjectRuntimeRequirement {
                    runtime_type: RuntimeType::Node,
                    version_spec: spec,
                    source_file: ".nvmrc".into(),
                    resolved_version: None,
                });
            }
        }

        let python_version_path = path.join(".python-version");
        if python_version_path.exists() {
            if let Some(spec) = Self::parse_python_version(&python_version_path) {
                requirements.push(ProjectRuntimeRequirement {
                    runtime_type: RuntimeType::Python,
                    version_spec: spec,
                    source_file: ".python-version".into(),
                    resolved_version: None,
                });
            }
        }

        let go_mod_path = path.join("go.mod");
        if go_mod_path.exists() {
            if let Some(spec) = Self::parse_go_mod(&go_mod_path) {
                requirements.push(ProjectRuntimeRequirement {
                    runtime_type: RuntimeType::Go,
                    version_spec: spec,
                    source_file: "go.mod".into(),
                    resolved_version: None,
                });
            }
        }

        let package_json_path = path.join("package.json");
        if package_json_path.exists() {
            if let Some(spec) = Self::parse_package_json_engines(&package_json_path) {
                requirements.push(ProjectRuntimeRequirement {
                    runtime_type: RuntimeType::Node,
                    version_spec: spec,
                    source_file: "package.json".into(),
                    resolved_version: None,
                });
            }
        }

        if Self::has_cargo_toml(path) {
            requirements.push(ProjectRuntimeRequirement {
                runtime_type: RuntimeType::Rust,
                version_spec: "stable".into(),
                source_file: "Cargo.toml".into(),
                resolved_version: None,
            });
        }

        requirements
    }

    fn parse_runtime_version(path: &Path) -> Option<Vec<ProjectRuntimeRequirement>> {
        let content = std::fs::read_to_string(path).ok()?;
        let file = RuntimeVersionFile::parse(&content).ok()?;
        Some(file.to_requirements())
    }

    fn parse_nvmrc(path: &Path) -> Option<String> {
        let content = std::fs::read_to_string(path).ok()?;
        let spec = content.trim().to_string();
        if spec.is_empty() {
            None
        } else {
            Some(spec)
        }
    }

    fn parse_python_version(path: &Path) -> Option<String> {
        let content = std::fs::read_to_string(path).ok()?;
        let spec = content.trim().to_string();
        if spec.is_empty() {
            None
        } else {
            Some(spec)
        }
    }

    fn parse_go_mod(path: &Path) -> Option<String> {
        let content = std::fs::read_to_string(path).ok()?;
        let re = regex::Regex::new(r"(?m)^go\s+(\d+\.\d+(?:\.\d+)?)").ok()?;
        let cap = re.captures(&content)?;
        Some(cap.get(1)?.as_str().to_string())
    }

    fn parse_package_json_engines(path: &Path) -> Option<String> {
        let content = std::fs::read_to_string(path).ok()?;
        let json: serde_json::Value = serde_json::from_str(&content).ok()?;
        let engines = json.get("engines")?;
        let node = engines.get("node")?;
        node.as_str().map(|s| s.to_string())
    }

    fn has_cargo_toml(path: &Path) -> bool {
        path.join("Cargo.toml").exists()
    }

    fn project_name_from_path(path: &Path) -> String {
        path.file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "unknown".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_go_mod() {
        let dir = std::env::temp_dir().join("test_go_mod");
        std::fs::create_dir_all(&dir).ok();
        let path = dir.join("go.mod");
        std::fs::write(&path, "module example.com/foo\ngo 1.22.4\n").ok();
        assert_eq!(ProjectDetector::parse_go_mod(&path), Some("1.22.4".into()));
        std::fs::remove_dir_all(&dir).ok();
    }
}
