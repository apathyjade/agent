//! 澄清请求与回答的共享数据契约。

use serde::{Deserialize, Serialize};

/// 单个澄清选项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarificationOption {
    /// 选项标签，展示给用户并可被选择。
    pub label: String,
    /// 选项的补充说明。
    pub description: Option<String>,
}

/// 一条澄清问题。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarificationQuestion {
    /// 问题标识，回答通过该 id 关联。
    pub id: String,
    /// 问题的短标题。
    pub header: Option<String>,
    /// 问题的完整提问文本。
    pub prompt: String,
    /// 预设选项列表。
    pub options: Vec<ClarificationOption>,
    /// 是否允许多选。
    pub multi: bool,
    /// 是否允许自由文本补充。
    pub allow_freeform: bool,
}

/// 针对单个问题的回答。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarificationAnswer {
    /// 被回答的问题 id。
    pub question_id: String,
    /// 选中的选项标签列表。
    pub selected: Vec<String>,
    /// 自由文本补充内容。
    pub freeform: Option<String>,
}

/// 一次澄清请求的最终结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClarificationOutcome {
    /// 用户已提交回答。
    Answered {
        /// 每个问题的回答。
        answers: Vec<ClarificationAnswer>,
    },
    /// 用户跳过了本次澄清。
    Skipped,
    /// 本次澄清被取消。
    Cancelled,
}

/// 向前端/上层发出的澄清请求事件。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClarificationRequestEvent {
    /// 请求标识。
    pub id: String,
    /// 关联的会话 id。
    pub session_id: Option<String>,
    /// 请求标题。
    pub title: Option<String>,
    /// 待回答的问题列表。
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
