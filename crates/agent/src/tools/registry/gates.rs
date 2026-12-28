use std::sync::Arc;

use agent_core::tool_names;
use agent_llm::provider::ApprovalGate;

use super::ToolRegistry;

impl ToolRegistry {
    pub fn set_gate(&mut self, gate: Arc<dyn ApprovalGate>) {
        self.gate = Some(gate);
    }

    pub fn set_approval_service(
        &mut self,
        service: Arc<crate::tools::approval::ToolApprovalService>,
    ) {
        self.approval_service = Some(service);
    }

    pub(super) fn session_gate(&self, session_id: Option<&str>) -> Option<Arc<dyn ApprovalGate>> {
        match (session_id, &self.approval_service) {
            (Some(session_id), Some(service)) => Some(Arc::new(
                crate::tools::approval::SessionApprovalGate::new(service.clone(), session_id),
            )),
            _ => self.gate.clone(),
        }
    }
}

pub(super) fn bypasses_approval(name: &str) -> bool {
    name == tool_names::ASK_USER
}
