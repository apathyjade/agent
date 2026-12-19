//! 人工确认闸门。
//!
//! 审批是**同步等待**的：工具调用在 dispatch 边界暂停，直到前端弹窗给出
//! 允许 / 拒绝，或 120 秒超时。服务本身只负责通道与排队，判定逻辑在
//! [`agent_llm::provider::decide`]。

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

/// 等待用户响应的上限。
pub const APPROVAL_TIMEOUT_SECS: u64 = 120;

/// 发给前端的一次审批请求。
#[derive(Debug, Clone, Serialize)]
pub struct ToolApprovalRequest {
    /// 审批 id（即工具调用 id）。
    pub id: String,
    /// 工具名。
    pub tool_name: String,
    /// 本次调用的参数。
    pub arguments: Value,
    /// 为什么需要确认。
    pub reason: String,
    /// 发起请求的会话；`None` 表示只能确定是本机某个回合。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

/// 持有待确认请求的审批服务。
pub struct ToolApprovalService {
    events: Arc<dyn EventSink>,
    policy: ToolPolicy,
    pending: Mutex<HashMap<String, oneshot::Sender<bool>>>,
}

impl ToolApprovalService {
    /// 创建服务。
    pub fn new(events: Arc<dyn EventSink>, policy: ToolPolicy) -> Self {
        Self {
            events,
            policy,
            pending: Mutex::new(HashMap::new()),
        }
    }

    /// 前端回复审批；找不到对应请求时返回 `false`（可能已超时）。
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
    /// 带会话归属的审批请求；`session_id` 会随事件发给前端。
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
            // shell 没有超时：用户没看到提示不等于拒绝。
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

        // 超时 / 取消后清掉残留；`respond` 已经移除时这里是空操作。
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(call_id);

        approved
    }
}

/// 给审批请求补上会话归属的包装网关。
///
/// 审批通道本身是进程级单例（按调用 id 路由回复），因此只能在每次工具运行时
/// 包一层，让事件带上发起请求的会话；判定逻辑仍完全委托给底层服务。
pub struct SessionApprovalGate {
    inner: Arc<ToolApprovalService>,
    session_id: String,
}

impl SessionApprovalGate {
    /// 包一层底层审批服务，并记录请求所属会话。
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

/// 上报审批阶段，让前端在弹窗之外也有状态提示。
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
