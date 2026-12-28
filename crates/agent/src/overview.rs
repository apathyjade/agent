use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverviewRequest {
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub refresh: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewResponse {
    pub stale: bool,
    pub sections: BTreeMap<String, String>,
    pub facts: serde_json::Value,
    pub generated_at: Option<String>,
    pub generated_from_branch: Option<String>,
    pub generated_from_commit: Option<String>,
    pub notice: Option<String>,
}

#[async_trait::async_trait]
pub trait ProjectOverviewProvider: Send + Sync {
    async fn overview(
        &self,
        workspace_root: std::path::PathBuf,
        trigger_session_id: Option<String>,
        gate: Option<Arc<dyn agent_llm::provider::ApprovalGate>>,
        request: OverviewRequest,
    ) -> Result<OverviewResponse, String>;
}
