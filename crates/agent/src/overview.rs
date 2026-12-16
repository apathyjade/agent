//! 项目概况的依赖倒置接口：引擎只认 trait，实现在上层 `api` 服务层。

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// `project_overview` 工具请求参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverviewRequest {
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub refresh: bool,
}

/// `project_overview` 工具返回给模型的投影。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewResponse {
    pub stale: bool,
    /// 返回的投影分节：`section=Some` 时只有该节文本，否则全部节。
    pub sections: BTreeMap<String, String>,
    /// L1 事实（features 的 Facts 序列化后的 JSON）。
    pub facts: serde_json::Value,
    pub generated_at: Option<String>,
    pub generated_from_branch: Option<String>,
    pub generated_from_commit: Option<String>,
    /// 给调用方的提示（审批被拒、冷却中、首次生成失败等）。
    pub notice: Option<String>,
}

/// 项目概况提供者：查询 / 刷新一个工作区分支的概况快照。
#[async_trait::async_trait]
pub trait ProjectOverviewProvider: Send + Sync {
    /// 查询 / 刷新一个工作区分支的概况快照。
    ///
    /// - `workspace_root`：会话 worktree 或项目根（由注册表绑定）。
    /// - `trigger_session_id`：触发会话，仅用于审批归属与会话分支解析。
    /// - `gate`：审批通道；`None` 表示无法确认（按未确认处理）。
    async fn overview(
        &self,
        workspace_root: std::path::PathBuf,
        trigger_session_id: Option<String>,
        gate: Option<Arc<dyn agent_llm::provider::ApprovalGate>>,
        request: OverviewRequest,
    ) -> Result<OverviewResponse, String>;
}
