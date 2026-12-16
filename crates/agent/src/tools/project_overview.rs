//! 内置工具 `project_overview`：透传查询 / 刷新项目概况。

use std::sync::Arc;

use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::overview::{OverviewRequest, ProjectOverviewProvider};

/// 合法的 5 个概况分节名。
const SECTION_NAMES: [&str; 5] = [
    "overview",
    "structure",
    "entrypoints",
    "conventions",
    "docs",
];

/// `project_overview` 工具参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectOverviewArgs {
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub refresh: bool,
}

/// 项目概况工具；绑定工作区、会话与审批通道后由模型调用。
#[derive(Clone)]
pub struct ProjectOverview {
    pub provider: Option<Arc<dyn ProjectOverviewProvider>>,
    pub workspace_root: Option<std::path::PathBuf>,
    pub session_id: Option<String>,
    pub gate: Option<Arc<dyn agent_llm::provider::ApprovalGate>>,
}

impl ProjectOverview {
    /// 构造全 `None` 的占位实例，仅供注册表目录展示。
    pub fn unbound() -> Self {
        Self {
            provider: None,
            workspace_root: None,
            session_id: None,
            gate: None,
        }
    }
}

impl Tool for ProjectOverview {
    const NAME: &'static str = "project_overview";
    type Args = ProjectOverviewArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "返回项目的 L1 事实与 AI 语义概况；可用 section 取指定节（overview/structure/entrypoints/conventions/docs），refresh=true 强制同步刷新（刷新可能请求人工确认）。".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<ProjectOverviewArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Project Overview")
            .with_read_only(true)
            .with_destructive(false)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        if let Some(section) = &args.section {
            if !SECTION_NAMES.contains(&section.as_str()) {
                return Err(ToolExecutionError::invalid_args(format!(
                    "unknown section '{}'; expected one of: {}",
                    section,
                    SECTION_NAMES.join(", ")
                )));
            }
        }
        let (Some(provider), Some(workspace_root)) = (&self.provider, &self.workspace_root) else {
            return Err(ToolExecutionError::other(
                "project_overview requires a bound project workspace",
            ));
        };
        let response = provider
            .overview(
                workspace_root.clone(),
                self.session_id.clone(),
                self.gate.clone(),
                OverviewRequest {
                    section: args.section,
                    refresh: args.refresh,
                },
            )
            .await
            .map_err(ToolExecutionError::other)?;
        serde_json::to_string_pretty(&response)
            .map_err(|e| ToolExecutionError::other(format!("serialize overview failed: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overview::OverviewResponse;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Recorded {
        root: Option<PathBuf>,
        session_id: Option<String>,
        section: Option<String>,
        refresh: bool,
    }

    struct FakeProvider {
        recorded: Mutex<Recorded>,
    }

    impl FakeProvider {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                recorded: Mutex::new(Recorded::default()),
            })
        }
    }

    #[async_trait::async_trait]
    impl ProjectOverviewProvider for FakeProvider {
        async fn overview(
            &self,
            workspace_root: PathBuf,
            trigger_session_id: Option<String>,
            _gate: Option<Arc<dyn agent_llm::provider::ApprovalGate>>,
            request: OverviewRequest,
        ) -> Result<OverviewResponse, String> {
            let mut rec = self.recorded.lock().expect("lock");
            rec.root = Some(workspace_root);
            rec.session_id = trigger_session_id;
            rec.section = request.section;
            rec.refresh = request.refresh;
            let mut sections = BTreeMap::new();
            sections.insert("overview".to_string(), "fixed".to_string());
            Ok(OverviewResponse {
                stale: false,
                sections,
                facts: serde_json::json!({}),
                generated_at: None,
                generated_from_branch: None,
                generated_from_commit: None,
                notice: None,
            })
        }
    }

    fn bound(provider: Arc<FakeProvider>) -> ProjectOverview {
        ProjectOverview {
            provider: Some(provider),
            workspace_root: Some(PathBuf::from("C:/workspace")),
            session_id: Some("sess-1".to_string()),
            gate: None,
        }
    }

    #[tokio::test]
    async fn project_overview_passes_section_and_refresh() {
        let provider = FakeProvider::new();
        let tool = bound(provider.clone());
        let out = tool
            .call(
                &mut ToolContext::new(),
                ProjectOverviewArgs {
                    section: Some("structure".to_string()),
                    refresh: true,
                },
            )
            .await
            .expect("call ok");
        assert!(out.contains("\"stale\""));
        let rec = provider.recorded.lock().expect("lock");
        assert_eq!(rec.section.as_deref(), Some("structure"));
        assert!(rec.refresh);
        assert_eq!(rec.session_id.as_deref(), Some("sess-1"));
    }

    #[tokio::test]
    async fn project_overview_rejects_unknown_section() {
        let provider = FakeProvider::new();
        let tool = bound(provider);
        let err = tool
            .call(
                &mut ToolContext::new(),
                ProjectOverviewArgs {
                    section: Some("bogus".to_string()),
                    refresh: false,
                },
            )
            .await
            .expect_err("invalid section");
        assert!(err.to_string().contains("bogus"), "{err}");
    }

    #[tokio::test]
    async fn project_overview_requires_bound_workspace() {
        let tool = ProjectOverview::unbound();
        let err = tool
            .call(
                &mut ToolContext::new(),
                ProjectOverviewArgs {
                    section: None,
                    refresh: false,
                },
            )
            .await
            .expect_err("unbound");
        assert!(err.to_string().contains("bound project workspace"), "{err}");
    }
}
