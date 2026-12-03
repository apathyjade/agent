//! 运行时探测结果工具。
//!
//! 把 [`RuntimeDetector`] 的本地探测结果（已安装运行时 + 版本 + 路径）转成文本，
//! 供模型在决策构建前先确认环境支持（node/python/go 等）。只读，不访问网络。

use schemars::JsonSchema;
use serde::Deserialize;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};

use agent_runtime::toolchain::{RuntimeDetector, RuntimeInfo, RuntimeType};

/// `toolchain_status` 的参数（空，保留以便未来扩展）。
#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
pub struct ToolchainStatusArgs {}

/// 探测所有受支持运行时类型。
const ALL_TYPES: &[RuntimeType] = &[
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
];

/// 探测运行时列表的可读文本。
fn format_info(info: Option<RuntimeInfo>) -> String {
    match info {
        Some(info) => {
            let version = info
                .version
                .as_deref()
                .map(|v| format!(" version={v}"))
                .unwrap_or_default();
            let path = info
                .executable_path
                .as_deref()
                .map(|p| format!(" path={p}"))
                .unwrap_or_default();
            format!(
                "{}: available={}{}{}",
                info.display_name, info.available, version, path
            )
        }
        None => "not installed".to_string(),
    }
}

/// 探测运行时列表（`display_name` 默认为 snake_case 类型名）。
async fn collect_status() -> String {
    let detector = RuntimeDetector::new();
    let mut lines = Vec::new();
    for rt in ALL_TYPES {
        lines.push(format!(
            "{}: {}",
            rt.display_name(),
            format_info(detector.detect_system(rt).await)
        ));
    }
    lines.join("\n")
}

/// 运行时探测结果工具。
#[derive(Clone, Copy, Debug, Default)]
pub struct ToolchainStatus;

impl Tool for ToolchainStatus {
    const NAME: &'static str = "toolchain_status";
    type Args = ToolchainStatusArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "Check which runtimes are installed and their versions (node, python, docker, etc.); read-only, local PATH probe".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<ToolchainStatusArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Toolchain Status")
            .with_read_only(true)
            .with_destructive(false)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        _args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        Ok(collect_status().await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn status_outputs_all_runtime_names() {
        let out = ToolchainStatus
            .call(&mut ToolContext::new(), ToolchainStatusArgs {})
            .await
            .expect("应成功");
        for rt in ALL_TYPES {
            assert!(
                out.contains(rt.display_name()),
                "缺少: {}",
                rt.display_name()
            );
        }
    }
}
