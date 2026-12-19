//! `ask_user` 工具：向用户发起澄清提问并等待回答。

use std::collections::HashSet;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use agent_core::clarify::{
    ClarificationAnswer, ClarificationOption, ClarificationOutcome, ClarificationQuestion,
};
use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::clarify::{ClarificationBroker, ClarificationPrompt};

/// 单回合最多澄清次数。
const MAX_ASKS_PER_TURN: u8 = 3;
/// 单次澄清最多问题数。
const MAX_QUESTIONS: usize = 6;
/// 单题最多选项数。
const MAX_OPTIONS: usize = 8;
/// 自由输入最大字符数。
const MAX_FREEFORM_CHARS: usize = 2000;

/// `allow_freeform` 缺省为 `true`。
fn default_true() -> bool {
    true
}

/// `ask_user` 参数：一次向用户提出 1-6 道澄清题。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskUserArgs {
    /// 本次澄清的标题（可选，展示给用户）。
    pub title: Option<String>,
    /// 待回答的问题列表，1-6 题。
    pub questions: Vec<AskUserQuestion>,
}

/// 单道澄清问题。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskUserQuestion {
    /// 问题短标题（可选）。
    pub header: Option<String>,
    /// 完整提问文本。
    pub prompt: String,
    /// 是否允许多选，缺省 `false`。
    #[serde(default)]
    pub multi: bool,
    /// 是否允许自由文本补充，缺省 `true`。
    #[serde(default = "default_true")]
    pub allow_freeform: bool,
    /// 预设选项，至多 8 个；为空时仅当允许自由输入才合法。
    #[serde(default)]
    pub options: Vec<AskUserOption>,
}

/// 单个预设选项。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskUserOption {
    /// 选项标签，同题内唯一。
    pub label: String,
    /// 选项补充说明（可选）。
    pub description: Option<String>,
}

/// 绑定会话与 broker 的 `ask_user` 工具。
#[derive(Clone)]
pub struct AskUser {
    /// 进程级澄清 broker。
    broker: Arc<ClarificationBroker>,
    /// 发起请求的会话 id。
    session_id: Option<String>,
    /// 本回合已澄清次数。
    asks: Arc<AtomicU8>,
}

impl AskUser {
    /// 用 broker 与会话 id 构造；每个实例单独计数一个回合的澄清次数。
    pub fn new(broker: Arc<ClarificationBroker>, session_id: Option<String>) -> Self {
        Self {
            broker,
            session_id,
            asks: Arc::new(AtomicU8::new(0)),
        }
    }
}

/// 校验模型参数并转换为 core 澄清问题（题 id 依次 `q1..q6`，选项值即 label）。
pub(crate) fn validate_args(args: &AskUserArgs) -> Result<Vec<ClarificationQuestion>, String> {
    if args.questions.is_empty() {
        return Err("至少一道题：questions 不能为空".to_string());
    }
    if args.questions.len() > MAX_QUESTIONS {
        return Err(format!(
            "一次最多 {MAX_QUESTIONS} 道题，当前 {} 道",
            args.questions.len()
        ));
    }
    let mut questions = Vec::with_capacity(args.questions.len());
    for (index, item) in args.questions.iter().enumerate() {
        let ordinal = index + 1;
        if item.prompt.trim().is_empty() {
            return Err(format!("第 {ordinal} 题的 prompt 不能为空"));
        }
        if item.options.len() > MAX_OPTIONS {
            return Err(format!(
                "第 {ordinal} 题最多 {MAX_OPTIONS} 个选项，当前 {} 个",
                item.options.len()
            ));
        }
        if item.options.is_empty() && !item.allow_freeform {
            return Err(format!(
                "第 {ordinal} 题没有选项时必须允许自由输入（allow_freeform = true）"
            ));
        }
        let mut labels = HashSet::new();
        for option in &item.options {
            if option.label.trim().is_empty() {
                return Err(format!("第 {ordinal} 题存在空 label 的选项"));
            }
            if !labels.insert(option.label.as_str()) {
                return Err(format!(
                    "第 {ordinal} 题存在重复的选项 label '{}'",
                    option.label
                ));
            }
        }
        questions.push(ClarificationQuestion {
            id: format!("q{ordinal}"),
            header: item.header.clone(),
            prompt: item.prompt.clone(),
            options: item
                .options
                .iter()
                .map(|option| ClarificationOption {
                    label: option.label.clone(),
                    description: option.description.clone(),
                })
                .collect(),
            multi: item.multi,
            allow_freeform: item.allow_freeform,
        });
    }
    Ok(questions)
}

/// 校验用户回答：每题必须有选中项或非空自由输入，自由输入不超过 2000 字符。
pub(crate) fn validate_answers(answers: &[ClarificationAnswer]) -> Result<(), String> {
    for answer in answers {
        let has_selection = !answer.selected.is_empty();
        let freeform = answer.freeform.as_deref().unwrap_or("");
        if let Some(text) = answer.freeform.as_deref() {
            if text.chars().count() > MAX_FREEFORM_CHARS {
                return Err(format!(
                    "问题 '{}' 的自由输入超过 {MAX_FREEFORM_CHARS} 字符上限",
                    answer.question_id
                ));
            }
        }
        if !has_selection && freeform.trim().is_empty() {
            return Err(format!("问题 '{}' 未作答", answer.question_id));
        }
    }
    Ok(())
}

/// 把澄清结果格式化为模型可读的文本。
pub(crate) fn format_outcome(
    outcome: &ClarificationOutcome,
    questions: &[ClarificationQuestion],
) -> String {
    match outcome {
        ClarificationOutcome::Answered { answers } => {
            let mut lines = Vec::with_capacity(questions.len());
            for (index, question) in questions.iter().enumerate() {
                let ordinal = index + 1;
                let head = match question.header.as_deref() {
                    Some(header) if !header.trim().is_empty() => format!("Q{ordinal} {header}"),
                    _ => format!("Q{ordinal}"),
                };
                let answer = answers
                    .iter()
                    .find(|answer| answer.question_id == question.id);
                match answer {
                    Some(answer) => {
                        let selected = if answer.selected.is_empty() {
                            "（无）".to_string()
                        } else {
                            answer.selected.join("、")
                        };
                        let mut line = format!("{head}：{} → 选中：{selected}", question.prompt);
                        if let Some(freeform) = answer.freeform.as_deref() {
                            if !freeform.trim().is_empty() {
                                line.push_str(&format!("；补充：{freeform}"));
                            }
                        }
                        lines.push(line);
                    }
                    None => lines.push(format!("{head}：{} → 未作答", question.prompt)),
                }
            }
            if lines.is_empty() {
                "用户已提交回答。".to_string()
            } else {
                lines.join("\n")
            }
        }
        ClarificationOutcome::Skipped => "用户跳过澄清，请按最合理的默认方案继续。".to_string(),
        ClarificationOutcome::Cancelled => "澄清已取消。".to_string(),
    }
}

impl Tool for AskUser {
    const NAME: &'static str = "ask_user";
    type Args = AskUserArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "向用户发起澄清提问并等待其回答。\n\
         适用于需求存在关键歧义、且必须由用户决策的场合；单次 1-6 题，每题至多 8 个选项。\n\
         单回合最多调用 3 次；等待没有超时，用户可能跳过或取消。\n\
         不要把能自行合理决策的问题拿去问用户。"
            .to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<AskUserArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("向用户澄清")
            .with_read_only(false)
            .with_destructive(false)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let questions = validate_args(&args).map_err(ToolExecutionError::other)?;
        let prior = self.asks.fetch_add(1, Ordering::SeqCst);
        if prior >= MAX_ASKS_PER_TURN {
            return Err(ToolExecutionError::other(format!(
                "本回合已澄清 {MAX_ASKS_PER_TURN} 次，请自行决策并继续。"
            )));
        }
        let outcome = self
            .broker
            .ask(ClarificationPrompt {
                session_id: self.session_id.clone(),
                title: args.title,
                questions: questions.clone(),
            })
            .await;
        if let ClarificationOutcome::Answered { answers } = &outcome {
            validate_answers(answers).map_err(ToolExecutionError::other)?;
        }
        Ok(format_outcome(&outcome, &questions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Arc;
    use std::time::Duration;

    use agent_core::clarify::{ClarificationAnswer, ClarificationOutcome};
    use agent_core::events::RecordingSink;
    use rig::tool::{Tool, ToolContext};

    use crate::clarify::ClarificationBroker;

    fn opt(label: &str) -> AskUserOption {
        AskUserOption {
            label: label.to_string(),
            description: None,
        }
    }

    fn question(
        prompt: &str,
        options: Vec<AskUserOption>,
        allow_freeform: bool,
    ) -> AskUserQuestion {
        AskUserQuestion {
            header: None,
            prompt: prompt.to_string(),
            multi: false,
            allow_freeform,
            options,
        }
    }

    fn args(questions: Vec<AskUserQuestion>) -> AskUserArgs {
        AskUserArgs {
            title: None,
            questions,
        }
    }

    #[test]
    fn rejects_empty_questions() {
        let error = validate_args(&args(Vec::new())).expect_err("空问题列表必须被拒绝");
        assert!(
            error.contains("至少一道题"),
            "错误信息应说明至少一道题：{error}"
        );
    }

    #[test]
    fn rejects_more_than_six_questions() {
        let questions = (0..7)
            .map(|index| question(&format!("问题 {index}"), vec![opt("A")], false))
            .collect();
        let error = validate_args(&args(questions)).expect_err("超过 6 题必须被拒绝");
        assert!(error.contains("6"), "错误信息应包含上限 6：{error}");
    }

    #[test]
    fn rejects_duplicate_labels() {
        let questions = vec![question("拆多细？", vec![opt("A"), opt("A")], false)];
        let error = validate_args(&args(questions)).expect_err("同题重复 label 必须被拒绝");
        assert!(error.contains("重复"), "错误信息应说明重复：{error}");
    }

    #[test]
    fn empty_options_only_allowed_with_freeform() {
        let rejected = validate_args(&args(vec![question("怎么办？", Vec::new(), false)]))
            .expect_err("空选项且不允许自由输入必须被拒绝");
        assert!(!rejected.is_empty());

        let ok = validate_args(&args(vec![question("怎么办？", Vec::new(), true)]))
            .expect("空选项但允许自由输入应合法");
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].id, "q1");
    }

    #[test]
    fn rejects_unanswered_question() {
        let answers = vec![ClarificationAnswer {
            question_id: "q1".to_string(),
            selected: Vec::new(),
            freeform: Some("   ".to_string()),
        }];
        let error = validate_answers(&answers).expect_err("未作答必须被拒绝");
        assert!(error.contains("未作答"), "错误信息应说明未作答：{error}");
    }

    #[test]
    fn rejects_oversized_freeform() {
        let answers = vec![ClarificationAnswer {
            question_id: "q1".to_string(),
            selected: vec!["A".to_string()],
            freeform: Some("字".repeat(2001)),
        }];
        let error = validate_answers(&answers).expect_err("超长自由输入必须被拒绝");
        assert!(error.contains("2000"), "错误信息应包含上限 2000：{error}");
    }

    #[test]
    fn formats_answered_with_selection_and_freeform() {
        let questions = vec![ClarificationQuestion {
            id: "q1".to_string(),
            header: Some("粒度".to_string()),
            prompt: "拆多细？".to_string(),
            options: vec![agent_core::clarify::ClarificationOption {
                label: "粗粒度".to_string(),
                description: None,
            }],
            multi: false,
            allow_freeform: true,
        }];
        let outcome = ClarificationOutcome::Answered {
            answers: vec![ClarificationAnswer {
                question_id: "q1".to_string(),
                selected: vec!["粗粒度".to_string()],
                freeform: Some("再加一个文档任务".to_string()),
            }],
        };
        let text = format_outcome(&outcome, &questions);
        assert!(text.contains("粗粒度"), "应包含选中项：{text}");
        assert!(text.contains("再加一个文档任务"), "应包含补充内容：{text}");
    }

    #[test]
    fn formats_skipped_with_default_instruction() {
        let text = format_outcome(&ClarificationOutcome::Skipped, &[]);
        assert!(text.contains("跳过"), "应说明用户跳过：{text}");
        assert!(text.contains("默认"), "应提示按默认方案继续：{text}");
    }

    async fn next_request_id(sink: &RecordingSink, skip: usize) -> String {
        for _ in 0..200 {
            let ids: Vec<String> = sink
                .events()
                .into_iter()
                .filter(|event| event.0 == "clarification_request")
                .map(|event| {
                    event.3["id"]
                        .as_str()
                        .expect("澄清事件载荷必须带 id")
                        .to_string()
                })
                .collect();
            if let Some(id) = ids.into_iter().nth(skip) {
                return id;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("澄清事件未在预期时间内发出");
    }

    fn answered_one() -> ClarificationOutcome {
        ClarificationOutcome::Answered {
            answers: vec![ClarificationAnswer {
                question_id: "q1".to_string(),
                selected: vec!["粗粒度".to_string()],
                freeform: None,
            }],
        }
    }

    #[tokio::test]
    async fn caps_asks_per_turn_at_three() {
        let sink = Arc::new(RecordingSink::default());
        let broker = Arc::new(ClarificationBroker::new(sink.clone()));
        let tool = AskUser::new(broker.clone(), Some("sess-1".to_string()));
        let make_args = || args(vec![question("拆多细？", vec![opt("粗粒度")], true)]);

        for index in 0..3 {
            let calling = tool.clone();
            let handle =
                tokio::spawn(
                    async move { calling.call(&mut ToolContext::new(), make_args()).await },
                );
            let id = next_request_id(&sink, index).await;
            assert!(broker.respond(&id, answered_one()));
            let out = handle
                .await
                .expect("任务不应 panic")
                .expect("前 3 次调用应成功");
            assert!(out.contains("粗粒度"), "应回显用户选择：{out}");
        }

        let error = tool
            .call(&mut ToolContext::new(), make_args())
            .await
            .expect_err("第 4 次调用必须被拒绝");
        assert!(
            error.to_string().contains("3 次"),
            "错误信息应说明已澄清 3 次：{}",
            error
        );
    }
}
