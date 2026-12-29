use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarificationOption {
    pub label: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarificationQuestion {
    pub id: String,
    pub header: Option<String>,
    pub prompt: String,
    pub options: Vec<ClarificationOption>,
    pub multi: bool,
    pub allow_freeform: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarificationAnswer {
    pub question_id: String,
    pub selected: Vec<String>,
    pub freeform: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClarificationOutcome {
    Answered { answers: Vec<ClarificationAnswer> },
    Skipped,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarificationRequestEvent {
    pub id: String,
    pub session_id: Option<String>,
    pub title: Option<String>,
    pub questions: Vec<ClarificationQuestion>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_serializes_with_kind_tag() {
        let answered = ClarificationOutcome::Answered {
            answers: vec![ClarificationAnswer {
                question_id: "q1".into(),
                selected: vec!["粗粒度".into()],
                freeform: Some("再加一个文档任务".into()),
            }],
        };
        let value = serde_json::to_value(&answered).expect("outcome 必须可序列化");
        assert_eq!(value["kind"], "answered");
        assert_eq!(value["answers"][0]["freeform"], "再加一个文档任务");
        assert_eq!(
            serde_json::to_value(ClarificationOutcome::Skipped)
                .expect("skipped")
                .to_string(),
            r#"{"kind":"skipped"}"#
        );
    }

    #[test]
    fn request_event_carries_questions() {
        let event = ClarificationRequestEvent {
            id: "req-1".into(),
            session_id: Some("sess-1".into()),
            title: None,
            questions: vec![ClarificationQuestion {
                id: "q1".into(),
                header: Some("粒度".into()),
                prompt: "拆多细？".into(),
                options: vec![ClarificationOption {
                    label: "粗".into(),
                    description: None,
                }],
                multi: false,
                allow_freeform: true,
            }],
        };
        let value = serde_json::to_value(&event).expect("event 必须可序列化");
        assert_eq!(value["questions"][0]["id"], "q1");
        assert_eq!(value["questions"][0]["allow_freeform"], true);
    }
}
