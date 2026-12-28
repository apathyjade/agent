use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::oneshot;

use agent_core::events::{emit_serde, EventSink};
use agent_core::ipc::StreamChunk;
use agent_llm::provider::{ApprovalGate, ToolPolicy};

pub const APPROVAL_TIMEOUT_SECS: u64 = 120;

#[derive(Debug, Clone, Serialize)]
pub struct ToolApprovalRequest {
    pub id: String,
    pub tool_name: String,
    pub arguments: Value,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

pub struct ToolApprovalService {
    events: Arc<dyn EventSink>,
    policy: ToolPolicy,
    pending: Mutex<HashMap<String, oneshot::Sender<bool>>>,
}

impl ToolApprovalService {
    pub fn new(events: Arc<dyn EventSink>, policy: ToolPolicy) -> Self {
        Self {
            events,
            policy,
            pending: Mutex::new(HashMap::new()),
        }
    }

    pub fn respond(&self, id: &str, approved: bool) -> bool {
        let sender = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(id);
        match sender {
            Some(sender) => sender.send(approved).is_ok(),
            None => false,
        }
    }
}

#[async_trait]
impl ApprovalGate for ToolApprovalService {
    fn policy(&self) -> &ToolPolicy {
        &self.policy
    }

    async fn request(
        &self,
        call_id: &str,
        tool_name: &str,
        arguments: &Value,
        reason: &str,
    ) -> bool {
        self.request_in_session(None, call_id, tool_name, arguments, reason)
            .await
    }
}

impl ToolApprovalService {
    async fn request_in_session(
        &self,
        session_id: Option<&str>,
        call_id: &str,
        tool_name: &str,
        arguments: &Value,
        reason: &str,
    ) -> bool {
        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            pending.insert(call_id.to_string(), tx);
        }

        emit_serde(
            self.events.as_ref(),
            "tool_approval_request",
            session_id,
            None,
            &ToolApprovalRequest {
                id: call_id.to_string(),
                tool_name: tool_name.to_string(),
                arguments: arguments.clone(),
                reason: reason.to_string(),
                session_id: session_id.map(str::to_string),
            },
        );
        emit_phase(self.events.as_ref(), "waiting_confirmation");

        let approved = if tool_name == "shell" {
            rx.await.unwrap_or_default()
        } else {
            match tokio::time::timeout(Duration::from_secs(APPROVAL_TIMEOUT_SECS), rx).await {
                Ok(Ok(approved)) => approved,
                Ok(Err(_)) => false,
                Err(_) => {
                    log::warn!(
                        "tool approval for '{}' timed out after {}s",
                        call_id,
                        APPROVAL_TIMEOUT_SECS
                    );
                    false
                }
            }
        };
        emit_phase(self.events.as_ref(), "thinking");

        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(call_id);

        approved
    }
}

pub struct SessionApprovalGate {
    inner: Arc<ToolApprovalService>,
    session_id: String,
}

impl SessionApprovalGate {
    pub fn new(inner: Arc<ToolApprovalService>, session_id: impl Into<String>) -> Self {
        Self {
            inner,
            session_id: session_id.into(),
        }
    }
}

#[async_trait]
impl ApprovalGate for SessionApprovalGate {
    fn policy(&self) -> &ToolPolicy {
        self.inner.policy()
    }

    async fn request(
        &self,
        call_id: &str,
        tool_name: &str,
        arguments: &Value,
        reason: &str,
    ) -> bool {
        self.inner
            .request_in_session(
                Some(&self.session_id),
                call_id,
                tool_name,
                arguments,
                reason,
            )
            .await
    }
}

fn emit_phase(events: &dyn EventSink, phase: &str) {
    emit_serde(
        events,
        "stream_chunk",
        None,
        None,
        &StreamChunk {
            content: String::new(),
            done: false,
            tool_calls: None,
            phase: Some(phase.to_string()),
            session_id: None,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::events::RecordingSink;

    fn approval_payload(sink: &RecordingSink) -> Value {
        sink.events()
            .into_iter()
            .find(|event| event.0 == "tool_approval_request")
            .map(|event| event.3)
            .expect("审批事件必须发出")
    }

    async fn until_event(sink: &RecordingSink) -> Value {
        for _ in 0..50 {
            if sink
                .events()
                .iter()
                .any(|event| event.0 == "tool_approval_request")
            {
                return approval_payload(sink);
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("审批事件未在预期时间内发出");
    }

    #[tokio::test]
    async fn session_gate_tags_the_request_with_its_session() {
        let sink = Arc::new(RecordingSink::default());
        let service = Arc::new(ToolApprovalService::new(
            sink.clone(),
            ToolPolicy::default(),
        ));
        let gate = Arc::new(SessionApprovalGate::new(service.clone(), "child-1"));

        let pending = tokio::spawn(async move {
            gate.request("call-1", "write", &Value::Null, "需要确认")
                .await
        });

        let payload = until_event(&sink).await;
        assert_eq!(payload["session_id"], Value::String("child-1".to_string()));
        assert!(service.respond("call-1", true));
        assert!(pending.await.expect("审批任务必须正常结束"));
    }

    #[tokio::test]
    async fn requests_without_session_omit_the_field() {
        let sink = Arc::new(RecordingSink::default());
        let service = Arc::new(ToolApprovalService::new(
            sink.clone(),
            ToolPolicy::default(),
        ));

        let pending = tokio::spawn({
            let service = service.clone();
            async move {
                service
                    .request("call-2", "write", &Value::Null, "需要确认")
                    .await
            }
        });

        let payload = until_event(&sink).await;
        assert!(
            payload.get("session_id").is_none(),
            "没有会话上下文时不应编造 session_id"
        );
        assert!(service.respond("call-2", false));
        assert!(!pending.await.expect("审批任务必须正常结束"));
    }
}
