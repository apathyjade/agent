//! 澄清回复入口。
//!
//! 前端通过 RPC 回复一次澄清请求，本入口把结果路由回进程内的
//! [`ClarificationBroker`]。只依赖 broker 而不是整个 `AppState`，便于单测。

use serde::Serialize;

use agent_core::clarify::{ClarificationOutcome, ClarificationRequestEvent};
use agent_core::error::{AppError, Result};
use agent_engine::clarify::ClarificationBroker;

use crate::state::AppState;

/// 待答澄清的查询结果，字段与既有 `clarification.get_pending` 返回形状一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingClarification {
    pub question: String,
    pub round: u32,
    pub max_rounds: u32,
}

/// 读取会话最近一条仍在澄清中的记录并提取最近一次提问。
///
/// 没有待答记录时返回 `Ok(None)`；数据库读取在阻塞线程池执行。
pub async fn get_pending(
    state: &AppState,
    session_id: &str,
) -> Result<Option<PendingClarification>> {
    let session = crate::blocking::run_db(&state.db, {
        let session_id = session_id.to_string();
        move |db| db.latest_pending_clarification(&session_id)
    })
    .await?;
    let Some(session) = session else {
        return Ok(None);
    };
    let question = serde_json::from_str::<Vec<serde_json::Value>>(&session.answers_json)
        .ok()
        .and_then(|entries| {
            entries
                .last()
                .and_then(|entry| entry.get("question"))
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    Ok(Some(PendingClarification {
        question,
        round: session.round,
        max_rounds: session.max_rounds,
    }))
}

/// 列出某会话下尚未回答的澄清请求，供前端刷新/重连后重放。
pub fn list_pending(
    clarification: &ClarificationBroker,
    session_id: &str,
) -> Vec<ClarificationRequestEvent> {
    clarification.pending_for(session_id)
}

/// 回复一次澄清请求。
///
/// 找不到对应请求（已回复或已取消）时返回 `NotFound`，前端据此收起弹窗。
pub fn respond(
    clarification: &ClarificationBroker,
    id: String,
    outcome: ClarificationOutcome,
) -> Result<()> {
    if clarification.respond(&id, outcome) {
        Ok(())
    } else {
        Err(AppError::NotFound(format!(
            "Clarification request '{}' not found or already answered",
            id
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use agent_core::clarify::ClarificationOutcome;
    use agent_core::events::RecordingSink;
    use agent_engine::clarify::{ClarificationBroker, ClarificationPrompt};

    use super::{list_pending, respond};

    /// 轮询事件出口直到出现第一条 `clarification_request`，返回其请求 id。
    async fn first_request_id(sink: &RecordingSink) -> String {
        for _ in 0..100 {
            if let Some(event) = sink
                .events()
                .into_iter()
                .find(|event| event.0 == "clarification_request")
            {
                return event.3["id"]
                    .as_str()
                    .expect("澄清事件载荷必须带 id")
                    .to_string();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("澄清事件未在预期时间内发出");
    }

    #[tokio::test]
    async fn respond_unknown_id_is_not_found() {
        let broker = ClarificationBroker::new(Arc::new(RecordingSink::default()));
        let err = respond(&broker, "nope".into(), ClarificationOutcome::Skipped)
            .expect_err("未知 id 必须报错");
        assert!(err.to_string().contains("not found"));
    }

    #[tokio::test]
    async fn respond_resolves_waiting_ask() {
        let sink = Arc::new(RecordingSink::default());
        let broker = Arc::new(ClarificationBroker::new(sink.clone()));
        let waiting = tokio::spawn({
            let broker = broker.clone();
            async move {
                broker
                    .ask(ClarificationPrompt {
                        session_id: Some("sess-1".into()),
                        title: None,
                        questions: Vec::new(),
                    })
                    .await
            }
        });
        let id = first_request_id(&sink).await;

        respond(&broker, id, ClarificationOutcome::Skipped).expect("已知 id 必须成功");

        // 这里只是测试侧防挂起保护；生产路径没有任何超时。
        let outcome = tokio::time::timeout(Duration::from_secs(1), waiting)
            .await
            .expect("等待中的 ask 必须被结算")
            .expect("任务不 panic");
        assert_eq!(outcome, ClarificationOutcome::Skipped);
    }

    #[tokio::test]
    async fn list_pending_replays_unanswered_requests_for_session() {
        let sink = Arc::new(RecordingSink::default());
        let broker = ClarificationBroker::new(sink.clone());
        let id = broker.ask_with(
            ClarificationPrompt {
                session_id: Some("sess-1".into()),
                title: Some("需要更多信息".into()),
                questions: Vec::new(),
            },
            Box::new(|_| {}),
        );
        let _other = broker.ask_with(
            ClarificationPrompt {
                session_id: Some("sess-2".into()),
                title: None,
                questions: Vec::new(),
            },
            Box::new(|_| {}),
        );

        let pending = list_pending(&broker, "sess-1");
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, id);
        assert_eq!(pending[0].title.as_deref(), Some("需要更多信息"));
        assert!(list_pending(&broker, "sess-2").len() == 1);
        assert!(list_pending(&broker, "sess-3").is_empty());

        respond(&broker, id, ClarificationOutcome::Skipped).expect("已知 id 必须成功");
        assert!(list_pending(&broker, "sess-1").is_empty());
    }
}
