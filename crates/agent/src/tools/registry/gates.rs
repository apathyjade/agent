//! 审批/会话门控与策略接线。

use std::sync::Arc;

use agent_core::tool_names;
use agent_llm::provider::ApprovalGate;

use super::ToolRegistry;

impl ToolRegistry {
    pub fn set_gate(&mut self, gate: Arc<dyn ApprovalGate>) {
        self.gate = Some(gate);
    }

    /// 注入具体审批服务；设置后每次工具运行会包一层补上会话归属。
    pub fn set_approval_service(
        &mut self,
        service: Arc<crate::tools::approval::ToolApprovalService>,
    ) {
        self.approval_service = Some(service);
    }

    /// 本次运行使用的审批网关：能拿到会话时包一层，让事件带 `session_id`。
    pub(super) fn session_gate(&self, session_id: Option<&str>) -> Option<Arc<dyn ApprovalGate>> {
        match (session_id, &self.approval_service) {
            (Some(session_id), Some(service)) => Some(Arc::new(
                crate::tools::approval::SessionApprovalGate::new(service.clone(), session_id),
            )),
            _ => self.gate.clone(),
        }
    }
}

/// 该工具是否自带用户交互通道、无需工具审批（目前仅 `ask_user`）。
pub(super) fn bypasses_approval(name: &str) -> bool {
    name == tool_names::ASK_USER
}
