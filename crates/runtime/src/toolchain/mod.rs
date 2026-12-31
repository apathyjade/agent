pub mod alias;
mod detector;
pub mod http_client;
mod installer;
pub mod lifecycle;
pub mod manager;
pub mod manager_detector;
pub mod manager_executor;
mod manifest;
pub mod node_integration;
pub mod node_toolchain;
pub mod platform;
pub mod registry;
pub mod resolver;
pub mod services;
pub mod sources;
mod upgrade;
pub mod version;

pub use alias::AliasManager;
pub use detector::RuntimeDetector;
pub use installer::RuntimeInstaller;
pub use lifecycle::VersionLifecycle;
pub use manager::{DiskUsageItem, RuntimeManager};
pub use manifest::{read_manifest, write_manifest, RuntimeManifest};
pub use registry::{CachedVersions, RuntimeRegistry, RuntimeVersion, VersionSource};
pub use resolver::VersionResolver;
pub use services::{external_manager, RuntimeOptions, RuntimeServices};
pub use upgrade::{check_updates, VersionUpdate};

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeType {
    Node,
    Python,
    Docker,
    Uv,
    Go,
    Rust,
    Java,
    Deno,
    Bun,
    Ruby,
}

impl std::fmt::Display for RuntimeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RuntimeType::Node => write!(f, "node"),
            RuntimeType::Python => write!(f, "python"),
            RuntimeType::Docker => write!(f, "docker"),
            RuntimeType::Uv => write!(f, "uv"),
            RuntimeType::Go => write!(f, "go"),
            RuntimeType::Rust => write!(f, "rust"),
            RuntimeType::Java => write!(f, "java"),
            RuntimeType::Deno => write!(f, "deno"),
            RuntimeType::Bun => write!(f, "bun"),
            RuntimeType::Ruby => write!(f, "ruby"),
        }
    }
}

impl std::str::FromStr for RuntimeType {
    type Err = agent_core::error::AppError;

    fn from_str(s: &str) -> agent_core::error::Result<Self> {
        let normalized = s.trim().to_lowercase();
        let runtime = match normalized.as_str() {
            "node" | "nodejs" | "npx" | "npm" => RuntimeType::Node,
            "python" | "python3" | "py" | "pip" | "pip3" => RuntimeType::Python,
            "docker" => RuntimeType::Docker,
            "uv" | "uvx" => RuntimeType::Uv,
            "go" | "golang" => RuntimeType::Go,
            "rust" | "rustc" | "cargo" | "rustup" => RuntimeType::Rust,
            "java" | "jdk" | "jre" | "javac" => RuntimeType::Java,
            "deno" => RuntimeType::Deno,
            "bun" => RuntimeType::Bun,
            "ruby" | "irb" | "gem" | "bundler" => RuntimeType::Ruby,
            _ => {
                return Err(agent_core::error::AppError::InvalidInput(format!(
                "未知运行时: {}. 支持: node, python, docker, uv, go, rust, java, deno, bun, ruby",
                s
            )))
            }
        };
        Ok(runtime)
    }
}

impl RuntimeType {
    pub fn display_name(&self) -> &'static str {
        match self {
            RuntimeType::Node => "Node.js",
            RuntimeType::Python => "Python",
            RuntimeType::Docker => "Docker",
            RuntimeType::Uv => "uv",
            RuntimeType::Go => "Go",
            RuntimeType::Rust => "Rust",
            RuntimeType::Java => "Java (JDK)",
            RuntimeType::Deno => "Deno",
            RuntimeType::Bun => "Bun",
            RuntimeType::Ruby => "Ruby",
        }
    }

    pub fn commands(&self) -> &[&'static str] {
        match self {
            RuntimeType::Node => &["node", "npx"],
            RuntimeType::Python => &["python3", "python"],
            RuntimeType::Docker => &["docker"],
            RuntimeType::Uv => &["uv", "uvx"],
            RuntimeType::Go => &["go"],
            RuntimeType::Rust => &["rustc", "cargo"],
            RuntimeType::Java => &["java", "javac"],
            RuntimeType::Deno => &["deno"],
            RuntimeType::Bun => &["bun"],
            RuntimeType::Ruby => &["ruby", "irb"],
        }
    }

    pub fn primary_command(&self) -> &'static str {
        self.commands()[0]
    }

    pub fn version_args(&self) -> &'static [&'static str] {
        match self {
            RuntimeType::Go => &["version"],
            RuntimeType::Java => &["-version"],
            _ => &["--version"],
        }
    }

    pub fn infer_from_command(cmd: &str) -> Option<Self> {
        let executable = cmd.split_whitespace().next()?;
        let base = std::path::Path::new(executable)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(executable);
        base.parse().ok()
    }

    pub fn all() -> &'static [RuntimeType] {
        &[
            RuntimeType::Node,
            RuntimeType::Python,
            RuntimeType::Docker,
            RuntimeType::Uv,
            RuntimeType::Go,
            RuntimeType::Rust,
            RuntimeType::Java,
            RuntimeType::Deno,
            RuntimeType::Bun,
            RuntimeType::Ruby,
        ]
    }

    pub fn dir_name(&self) -> &'static str {
        match self {
            RuntimeType::Node => "node",
            RuntimeType::Python => "python",
            RuntimeType::Docker => "docker",
            RuntimeType::Uv => "uv",
            RuntimeType::Go => "go",
            RuntimeType::Rust => "rust",
            RuntimeType::Java => "java",
            RuntimeType::Deno => "deno",
            RuntimeType::Bun => "bun",
            RuntimeType::Ruby => "ruby",
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSource {
    System,
    BuiltIn,
    #[serde(rename = "none")]
    Unavailable,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InstalledVersion {
    pub version: String,
    pub path: String,
    pub installed_at: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RuntimeInfo {
    pub runtime_type: RuntimeType,
    pub display_name: String,
    pub source: RuntimeSource,
    pub version: Option<String>,
    pub installed_versions: Vec<InstalledVersion>,
    pub executable_path: Option<String>,
    pub error: Option<String>,
    pub available: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FoundExecutable {
    pub path: String,
    pub version: Option<String>,
    #[serde(default)]
    pub is_active: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PathConflict {
    pub runtime_type: RuntimeType,
    pub executables: Vec<FoundExecutable>,
    pub conflict: bool,
    #[serde(default)]
    pub fix_steps: Vec<String>,
    #[serde(default)]
    pub fix_command: Option<String>,
}

impl PathConflict {
    pub fn from_executables(
        runtime_type: RuntimeType,
        mut executables: Vec<FoundExecutable>,
    ) -> Self {
        if let Some(first) = executables.first_mut() {
            first.is_active = true;
        }
        let conflict = executables.len() > 1;
        let mut fix_steps = Vec::new();
        let mut fix_command = None;

        if conflict {
            let active_path = executables[0].path.clone();
            let active_dir = std::path::Path::new(&active_path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| active_path.clone());
            let conflict_paths: Vec<String> =
                executables[1..].iter().map(|e| e.path.clone()).collect();
            let conflict_dirs: Vec<String> = executables[1..]
                .iter()
                .map(|e| {
                    std::path::Path::new(&e.path)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .filter(|p| !p.is_empty())
                        .unwrap_or_else(|| e.path.clone())
                })
                .collect();

            fix_steps.push(format!(
                "当前生效的 {} 位于 {}",
                runtime_type.display_name(),
                active_path
            ));
            fix_steps.push(format!("冲突的可执行文件: {}", conflict_paths.join(", ")));
            fix_steps.push(format!(
                "将 {} 调整到 PATH 最前面，或从 PATH 中移除冲突目录: {}",
                active_dir,
                conflict_dirs.join(", ")
            ));

            let command = if cfg!(target_os = "windows") {
                let excluded = conflict_dirs
                    .iter()
                    .map(|d| format!("'{}'", d.replace('\'', "''")))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "$env:Path = \"{};\" + (($env:Path -split ';' | Where-Object {{ $_ -notin @({}) }}) -join ';')",
                    active_dir, excluded
                )
            } else {
                format!(
                    "export PATH=\"{active_dir}:$PATH\"  # 并移除冲突目录: {}",
                    conflict_dirs.join(", ")
                )
            };
            fix_command = Some(command);
        }

        Self {
            runtime_type,
            executables,
            conflict,
            fix_steps,
            fix_command,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct InstallProgress {
    pub runtime_type: RuntimeType,
    pub stage: String,
    pub progress: f64,
    pub message: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AvailableVersion {
    pub version: String,
    pub display_name: String,
    pub url: String,
}
