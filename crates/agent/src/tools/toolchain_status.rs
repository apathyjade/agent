use schemars::JsonSchema;
use serde::Deserialize;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};

use agent_runtime::toolchain::{RuntimeDetector, RuntimeInfo, RuntimeType};

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
pub struct ToolchainStatusArgs {}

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
        None => "未安装".to_string(),
    }
}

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

#[derive(Clone, Copy, Debug, Default)]
pub struct ToolchainStatus;

impl Tool for ToolchainStatus {
    const NAME: &'static str = "toolchain_status";
    type Args = ToolchainStatusArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "检查已安装的运行时及其版本（node、python、docker 等）；只读，探测本地 PATH".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<ToolchainStatusArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("工具链状态")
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
