use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

use agent_core::clarify::{ClarificationOutcome, ClarificationQuestion, ClarificationRequestEvent};
use agent_core::events::{emit_serde, EventSink};

pub type ClarificationCallback = Box<dyn FnOnce(ClarificationOutcome) + Send>;

pub struct ClarificationPrompt {
    pub session_id: Option<String>,
    pub title: Option<String>,
    pub questions: Vec<ClarificationQuestion>,
}

enum Resolver {
    Wait(oneshot::Sender<ClarificationOutcome>),
    Callback(ClarificationCallback),
}

impl Resolver {
    fn resolve(self, outcome: ClarificationOutcome) {
        match self {
            Resolver::Wait(sender) => {
                let _ = sender.send(outcome);
            }
            Resolver::Callback(callback) => callback(outcome),
        }
    }
}

struct Pending {
    session_id: Option<String>,
    event: ClarificationRequestEvent,
    resolver: Resolver,
}

pub struct ClarificationBroker {
    events: Arc<dyn EventSink>,
    pending: Mutex<HashMap<String, Pending>>,
}

impl ClarificationBroker {
    pub fn new(events: Arc<dyn EventSink>) -> Self {
        Self {
            events,
            pending: Mutex::new(HashMap::new()),
        }
    }

    pub async fn ask(&self, prompt: ClarificationPrompt) -> ClarificationOutcome {
        let (tx, rx) = oneshot::channel();
        let id = self.register(prompt, Resolver::Wait(tx));
        let _guard = PendingGuard {
            pending: &self.pending,
            id: id.clone(),
        };
        rx.await.unwrap_or(ClarificationOutcome::Cancelled)
    }

    pub fn ask_with(&self, prompt: ClarificationPrompt, callback: ClarificationCallback) -> String {
        self.register(prompt, Resolver::Callback(callback))
    }

    pub fn pending_for(&self, session_id: &str) -> Vec<ClarificationRequestEvent> {
        let pending = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending
            .values()
            .filter(|entry| entry.session_id.as_deref() == Some(session_id))
            .map(|entry| entry.event.clone())
            .collect()
    }

    pub fn respond(&self, id: &str, outcome: ClarificationOutcome) -> bool {
        let removed = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(id);
        match removed {
            Some(pending) => {
                pending.resolver.resolve(outcome);
                true
            }
            None => false,
        }
    }

    pub fn cancel_turn(&self, session_id: &str) -> usize {
        let removed: Vec<Pending> = {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let matching: Vec<String> = pending
                .iter()
                .filter(|(_, entry)| entry.session_id.as_deref() == Some(session_id))
                .map(|(id, _)| id.clone())
                .collect();
            matching
                .into_iter()
                .filter_map(|id| pending.remove(&id))
                .collect()
        };
        let count = removed.len();
        for entry in removed {
            entry.resolver.resolve(ClarificationOutcome::Cancelled);
        }
        count
    }

    fn register(&self, prompt: ClarificationPrompt, resolver: Resolver) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let session_id = prompt.session_id.clone();
        let event = ClarificationRequestEvent {
            id: id.clone(),
            session_id: session_id.clone(),
            title: prompt.title,
            questions: prompt.questions,
        };
        {
            let mut pending = self
                .pending
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            pending.insert(
                id.clone(),
                Pending {
                    session_id: session_id.clone(),
                    event: event.clone(),
                    resolver,
                },
            );
        }
        emit_serde(
            self.events.as_ref(),
            "clarification_request",
            session_id.as_deref(),
            None,
            &event,
        );
        id
    }
}

struct PendingGuard<'a> {
    pending: &'a Mutex<HashMap<String, Pending>>,
    id: String,
}

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use agent_core::clarify::{ClarificationAnswer, ClarificationOption};
    use agent_core::events::RecordingSink;

    use super::*;

    fn prompt_one_question(session_id: Option<&str>) -> ClarificationPrompt {
        ClarificationPrompt {
            session_id: session_id.map(str::to_string),
            title: None,
            questions: vec![ClarificationQuestion {
                id: "q1".into(),
                header: Some("粒度".into()),
                prompt: "拆多细？".into(),
                options: vec![ClarificationOption {
                    label: "粗粒度".into(),
                    description: None,
                }],
                multi: false,
                allow_freeform: true,
            }],
        }
    }

    fn answered_one(label: &str) -> ClarificationOutcome {
        ClarificationOutcome::Answered {
            answers: vec![ClarificationAnswer {
                question_id: "q1".into(),
                selected: vec![label.to_string()],
                freeform: None,
            }],
        }
    }

    async fn first_event_id(sink: &RecordingSink) -> String {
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
    async fn ask_then_respond_returns_answers() {
        let sink = Arc::new(RecordingSink::default());
        let broker = Arc::new(ClarificationBroker::new(sink.clone()));
        let waiting = tokio::spawn({
            let broker = broker.clone();
            async move { broker.ask(prompt_one_question(None)).await }
        });
        let id = first_event_id(&sink).await;
        assert!(broker.respond(&id, answered_one("粗粒度")));
        assert_eq!(waiting.await.expect("不 panic"), answered_one("粗粒度"));
    }

    #[tokio::test]
    async fn respond_unknown_id_is_false() {
        let broker = ClarificationBroker::new(Arc::new(RecordingSink::default()));
        assert!(!broker.respond("nope", ClarificationOutcome::Skipped));
    }

    #[tokio::test]
    async fn concurrent_pending_requests_route_by_id() {
        let sink = Arc::new(RecordingSink::default());
        let broker = Arc::new(ClarificationBroker::new(sink.clone()));

        let first = tokio::spawn({
            let broker = broker.clone();
            async move { broker.ask(prompt_one_question(Some("sess-1"))).await }
        });
        let first_id = first_event_id(&sink).await;

        let second = tokio::spawn({
            let broker = broker.clone();
            async move { broker.ask(prompt_one_question(Some("sess-2"))).await }
        });
        let second_id = {
            let mut found = None;
            for _ in 0..100 {
                if let Some(event) = sink.events().into_iter().find(|event| {
                    event.0 == "clarification_request" && event.3["id"] != first_id.as_str()
                }) {
                    found = Some(event.3["id"].as_str().expect("id").to_string());
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            found.expect("第二个澄清事件必须发出")
        };

        assert!(broker.respond(&second_id, answered_one("粗粒度")));
        assert_eq!(second.await.expect("不 panic"), answered_one("粗粒度"));
        assert!(broker.respond(&first_id, answered_one("细粒度")));
        assert_eq!(first.await.expect("不 panic"), answered_one("细粒度"));
    }

    #[tokio::test]
    async fn cancel_session_resolves_every_pending_of_that_session() {
        let sink = Arc::new(RecordingSink::default());
        let broker = Arc::new(ClarificationBroker::new(sink.clone()));

        let first = tokio::spawn({
            let broker = broker.clone();
            async move { broker.ask(prompt_one_question(Some("sess-1"))).await }
        });
        let _first_id = first_event_id(&sink).await;

        let second = tokio::spawn({
            let broker = broker.clone();
            async move { broker.ask(prompt_one_question(Some("sess-2"))).await }
        });
        let second_id = {
            let mut found = None;
            for _ in 0..100 {
                if let Some(event) = sink.events().into_iter().find(|event| {
                    event.0 == "clarification_request" && event.3["session_id"] == "sess-2"
                }) {
                    found = Some(event.3["id"].as_str().expect("id").to_string());
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            found.expect("sess-2 的澄清事件必须发出")
        };

        assert_eq!(broker.cancel_turn("sess-1"), 1);
        assert_eq!(
            first.await.expect("不 panic"),
            ClarificationOutcome::Cancelled
        );

        assert!(broker.respond(&second_id, ClarificationOutcome::Skipped));
        assert_eq!(
            second.await.expect("不 panic"),
            ClarificationOutcome::Skipped
        );
    }

    #[tokio::test]
    async fn dropped_ask_cleans_pending() {
        let sink = Arc::new(RecordingSink::default());
        let broker = Arc::new(ClarificationBroker::new(sink.clone()));
        let waiting = tokio::spawn({
            let broker = broker.clone();
            async move { broker.ask(prompt_one_question(Some("sess-1"))).await }
        });
        let id = first_event_id(&sink).await;
        waiting.abort();
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!broker.respond(&id, ClarificationOutcome::Skipped));
    }

    #[tokio::test]
    async fn ask_with_runs_callback_on_respond() {
        let sink = Arc::new(RecordingSink::default());
        let broker = ClarificationBroker::new(sink.clone());
        let seen: Arc<Mutex<Option<ClarificationOutcome>>> = Arc::new(Mutex::new(None));
        let seen_for_callback = seen.clone();
        let id = broker.ask_with(
            prompt_one_question(Some("sess-1")),
            Box::new(move |outcome| {
                *seen_for_callback
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(outcome);
            }),
        );
        assert!(broker.respond(&id, ClarificationOutcome::Skipped));
        let recorded = seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        assert_eq!(recorded, Some(ClarificationOutcome::Skipped));
    }

    #[tokio::test]
    async fn pending_for_returns_matching_events_without_removing() {
        let sink = Arc::new(RecordingSink::default());
        let broker = ClarificationBroker::new(sink.clone());
        let id_one = broker.ask_with(prompt_one_question(Some("sess-1")), Box::new(|_| {}));
        let _id_two = broker.ask_with(prompt_one_question(Some("sess-2")), Box::new(|_| {}));

        let replay = broker.pending_for("sess-1");
        assert_eq!(replay.len(), 1);
        assert_eq!(replay[0].id, id_one);
        assert_eq!(replay[0].questions.len(), 1);
        assert!(broker.pending_for("sess-2").len() == 1);
        assert!(broker.pending_for("sess-3").is_empty());
        assert!(broker.respond(&id_one, ClarificationOutcome::Skipped));
        assert!(broker.pending_for("sess-1").is_empty());
    }

    #[tokio::test]
    async fn cancel_turn_resolves_callback_style_pending() {
        let sink = Arc::new(RecordingSink::default());
        let broker = ClarificationBroker::new(sink.clone());
        let seen: Arc<Mutex<Option<ClarificationOutcome>>> = Arc::new(Mutex::new(None));
        let seen_for_callback = seen.clone();
        let _id = broker.ask_with(
            prompt_one_question(Some("sess-1")),
            Box::new(move |outcome| {
                *seen_for_callback
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(outcome);
            }),
        );

        assert_eq!(broker.cancel_turn("sess-1"), 1);
        let recorded = seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        assert_eq!(recorded, Some(ClarificationOutcome::Cancelled));
        assert!(broker.pending_for("sess-1").is_empty());
    }
}
