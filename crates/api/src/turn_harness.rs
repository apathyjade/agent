//! 统一回合执行器（TurnHarness）的纯决策内核。
//!
//! 这里不触碰 IPC、数据库与模型调用：只根据每段的 [`SegmentSummary`] 与预算
//! 给出续跑 / 验收 / 收尾 / 中止决策，并提供续跑简报与收尾文本的拼装函数，
//! 便于在单测里完整覆盖预算边界。

use agent_core::util::truncate_chars;
use agent_engine::fast_loop::{SegmentEnd, SegmentResult};
use rig::completion::Message;

/// 未提供续跑模板时使用的内置简报模板。
const DEFAULT_CONTINUATION_TEMPLATE: &str = "继续执行目标：{{goal}}
已完成进展：
{{completed}}
待完成事项：
{{pending}}
最近失败：{{last_failure}}
当前为第 {{segment_no}}/{{max_segments}} 段，剩余回合预算 {{remaining_turns}} 回合。请基于以上进展继续，不要重复已完成的工作。";

/// 未提供重试模板时使用的内置瞬时错误重试简报模板。
const DEFAULT_RETRY_TEMPLATE: &str = "重试简报：
目标：{{goal}}
已完成进展：
{{completed}}
待完成事项：
{{pending}}
最近失败：{{last_failure}}
当前为第 {{segment_no}}/{{max_segments}} 段，剩余回合预算 {{remaining_turns}} 回合。上一段因可重试的瞬时错误中断，请先确认当前工作区与已完成进度，再从未完成事项继续，不要重复已完成的工作。";

/// 回合执行预算（纯值类型，来自 `HarnessAppConfig`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarnessBudget {
    /// 单段工具循环允许的最大回合数。
    pub per_segment_turns: usize,
    /// 单次用户请求最多执行的段数。
    pub max_segments: usize,
    /// 单次用户请求累计的最大回合数。
    pub total_turns: usize,
    /// 墙钟总预算（秒）；0 表示不限制。
    pub wall_time_limit_secs: u64,
}

impl Default for HarnessBudget {
    fn default() -> Self {
        Self {
            per_segment_turns: 40,
            max_segments: 5,
            total_turns: 200,
            wall_time_limit_secs: 0,
        }
    }
}

/// 一段执行结果的摘要，供 [`HarnessTracker::on_segment`] 决策。
#[derive(Debug, Clone)]
pub struct SegmentSummary {
    /// 段结束原因。
    pub end: SegmentEnd,
    /// 本段实际消耗的回合数。
    pub turns_used: usize,
    /// 本段产出的文本。
    pub text: String,
    /// 本段失败的工具调用次数。
    pub failed_tools: usize,
    /// 仍处于未完成状态的待办内容。
    pub pending_todos: Vec<String>,
    /// 最近一次失败摘要（失败工具名与结果，或段失败消息）。
    pub last_failure: Option<String>,
}

impl From<SegmentResult> for SegmentSummary {
    fn from(result: SegmentResult) -> Self {
        Self {
            end: result.end,
            turns_used: 0,
            text: result.output,
            failed_tools: 0,
            pending_todos: Vec::new(),
            last_failure: None,
        }
    }
}

/// 一段结束后的决策。
#[derive(Debug, Clone)]
pub enum HarnessDecision {
    /// 达到段上限但预算未耗尽：追加续跑简报继续下一段。
    Continue {
        /// 续跑简报文本。
        briefing: String,
    },
    /// 模型声称完成但仍有待办或失败工具：追加一次核对段。
    Closure {
        /// 核对简报文本。
        briefing: String,
    },
    /// 段因可重试的瞬时错误失败：注入重试简报并重跑本段（每回合至多一次）。
    Retry {
        /// 重试简报文本。
        briefing: String,
    },
    /// 收尾：返回最终文本及是否真正完成。
    Finish {
        /// 最终文本。
        text: String,
        /// 是否判定目标已完成。
        completed: bool,
    },
    /// 硬错误中止。
    Abort {
        /// 错误信息。
        error: String,
    },
}

/// 跨段累计的预算与进度追踪器。
#[derive(Debug, Clone)]
pub struct HarnessTracker {
    goal: String,
    budget: HarnessBudget,
    segment_no: usize,
    turns_used: usize,
    closure_used: bool,
    transient_retry_used: bool,
    completed_notes: Vec<String>,
}

impl HarnessTracker {
    /// 以目标与预算创建追踪器。
    pub fn new(goal: impl Into<String>, budget: HarnessBudget) -> Self {
        Self {
            goal: goal.into(),
            budget,
            segment_no: 0,
            turns_used: 0,
            closure_used: false,
            transient_retry_used: false,
            completed_notes: Vec::new(),
        }
    }

    /// 已处理（含当前）的段数。
    pub fn segment_no(&self) -> usize {
        self.segment_no
    }

    /// 累计已消耗的回合数。
    pub fn turns_used(&self) -> usize {
        self.turns_used
    }

    /// 下一段可用的回合上限：单段预算与剩余总回合预算取较小值。
    pub fn next_segment_turns(&self) -> usize {
        let remaining_turns = self.budget.total_turns.saturating_sub(self.turns_used);
        self.budget.per_segment_turns.min(remaining_turns).max(1)
    }

    /// 消费一段摘要并给出下一决策。
    pub fn on_segment(&mut self, summary: &SegmentSummary, elapsed_secs: u64) -> HarnessDecision {
        self.segment_no += 1;
        self.turns_used += summary.turns_used;

        let note = truncate_chars(summary.text.trim(), 200).trim().to_string();
        if !note.is_empty() {
            self.completed_notes.push(note);
        }

        let budget_exhausted = self.turns_used >= self.budget.total_turns
            || self.segment_no >= self.budget.max_segments
            || (self.budget.wall_time_limit_secs > 0
                && elapsed_secs >= self.budget.wall_time_limit_secs);

        // 硬错误优先于预算判断：仅可识别的瞬时 provider 错误允许一次段级重试，
        // 其余（鉴权、参数、取消等）以及重试用尽/预算耗尽都必须失败而非收尾完成。
        if let SegmentEnd::Failed(message) = &summary.end {
            if !budget_exhausted
                && !self.transient_retry_used
                && is_transient_provider_error(message)
            {
                self.transient_retry_used = true;
                let remaining_turns = self.budget.total_turns.saturating_sub(self.turns_used);
                let briefing = build_continuation_briefing(
                    DEFAULT_RETRY_TEMPLATE,
                    &self.goal,
                    summary,
                    remaining_turns,
                    self.segment_no,
                    self.budget.max_segments,
                );
                return HarnessDecision::Retry { briefing };
            }
            return HarnessDecision::Abort {
                error: message.clone(),
            };
        }

        let remaining = remaining_items(summary);
        // 正常完成（无剩余待办与失败工具）优先于预算边界：恰好用尽段数或回合预算
        // 的本段若已完成目标，必须按完成收尾，不能被误报为未完成。
        let completed_cleanly =
            matches!(summary.end, SegmentEnd::Completed) && remaining.is_empty();

        if budget_exhausted && !completed_cleanly {
            let text = build_finish_text(&remaining, true);
            return HarnessDecision::Finish {
                text,
                completed: false,
            };
        }

        let remaining_turns = self.budget.total_turns.saturating_sub(self.turns_used);

        if matches!(summary.end, SegmentEnd::HitTurnLimit) {
            let briefing = build_continuation_briefing(
                DEFAULT_CONTINUATION_TEMPLATE,
                &self.goal,
                summary,
                remaining_turns,
                self.segment_no,
                self.budget.max_segments,
            );
            return HarnessDecision::Continue { briefing };
        }

        // 待办未清或存在失败工具时，最多追加一次核对段。
        if !remaining.is_empty() && !self.closure_used {
            self.closure_used = true;
            let briefing = build_continuation_briefing(
                DEFAULT_CONTINUATION_TEMPLATE,
                &self.goal,
                summary,
                remaining_turns,
                self.segment_no,
                self.budget.max_segments,
            );
            return HarnessDecision::Closure { briefing };
        }

        // 核对段之后仍有剩余项：预算未耗尽就自动续跑，直到预算耗尽再诚实收尾。
        if !remaining.is_empty() {
            let briefing = build_continuation_briefing(
                DEFAULT_CONTINUATION_TEMPLATE,
                &self.goal,
                summary,
                remaining_turns,
                self.segment_no,
                self.budget.max_segments,
            );
            return HarnessDecision::Continue { briefing };
        }

        let text = if summary.text.trim().is_empty() {
            "任务已完成。".to_string()
        } else {
            summary.text.clone()
        };
        HarnessDecision::Finish {
            text,
            completed: true,
        }
    }
}

/// 汇总当前段仍待处理的事项：未完成待办 + 失败工具摘要。
fn remaining_items(summary: &SegmentSummary) -> Vec<String> {
    let mut remaining = summary.pending_todos.clone();
    if summary.failed_tools > 0 {
        let detail = summary
            .last_failure
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty());
        remaining.push(match detail {
            Some(detail) => format!("修复失败的工具调用：{detail}"),
            None => format!("仍有 {} 次工具调用失败未处理", summary.failed_tools),
        });
    }
    remaining
}

/// 判断错误消息是否属于可重试的瞬时 provider 故障。
///
/// 仅识别明确的瞬时信号：408/429/5xx 状态码、限流/过载/服务不可用、
/// 超时与连接中断类文本。鉴权失败（401/403）、参数非法与取消一律不重试。
pub fn is_transient_provider_error(message: &str) -> bool {
    let lower = message.to_lowercase();
    let status_denied = ["401", "403"]
        .iter()
        .any(|code| contains_status_token(&lower, code));
    let phrase_denied = [
        "unauthorized",
        "forbidden",
        "invalid api key",
        "invalid_api_key",
        "authentication",
        "cancel",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if status_denied || phrase_denied {
        return false;
    }
    ["408", "429", "500", "502", "503", "504"]
        .iter()
        .any(|code| contains_status_token(&lower, code))
        || [
            "rate limit",
            "too many requests",
            "internal server error",
            "bad gateway",
            "service unavailable",
            "gateway timeout",
            "overloaded",
            "timed out",
            "timeout",
            "connection reset",
            "connection refused",
            "connection closed",
            "temporarily unavailable",
            "error sending request",
            "error decoding response body",
            "unexpected eof",
            "broken pipe",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
}

/// 按非字母数字边界匹配数字状态码，避免 500 命中 5000 之类的普通数字。
fn contains_status_token(lower: &str, token: &str) -> bool {
    lower.match_indices(token).any(|(index, _)| {
        let before = lower[..index].chars().next_back();
        let after = lower[index + token.len()..].chars().next();
        let bounded = |c: Option<char>| !c.is_some_and(|ch| ch.is_ascii_alphanumeric());
        bounded(before) && bounded(after)
    })
}

/// 按模板拼装续跑简报，替换 `{{goal}}` 等占位符。
pub fn build_continuation_briefing(
    template: &str,
    goal: &str,
    summary: &SegmentSummary,
    remaining_turns: usize,
    segment_no: usize,
    max_segments: usize,
) -> String {
    let completed = {
        let text = truncate_chars(summary.text.trim(), 200);
        if text.trim().is_empty() {
            "（暂无）".to_string()
        } else {
            text.trim().to_string()
        }
    };
    let pending = if summary.pending_todos.is_empty() {
        "（无）".to_string()
    } else {
        summary
            .pending_todos
            .iter()
            .map(|item| format!("- {item}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let last_failure = match summary
        .last_failure
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(detail) if summary.failed_tools > 0 => {
            format!("{detail}（本段累计 {} 次工具调用失败）", summary.failed_tools)
        }
        Some(detail) => detail.to_string(),
        None if summary.failed_tools > 0 => {
            format!("本段有 {} 次工具调用失败", summary.failed_tools)
        }
        None => match &summary.end {
            SegmentEnd::Failed(message) if !message.trim().is_empty() => {
                format!("段执行失败：{}", truncate_chars(message, 200))
            }
            _ => "无".to_string(),
        },
    };

    template
        .replace("{{goal}}", goal)
        .replace("{{completed}}", &completed)
        .replace("{{pending}}", &pending)
        .replace("{{last_failure}}", &last_failure)
        .replace("{{remaining_turns}}", &remaining_turns.to_string())
        .replace("{{segment_no}}", &segment_no.to_string())
        .replace("{{max_segments}}", &max_segments.to_string())
}

/// 拼装未完成收尾的用户提示文本（不回显内部预算字段与诊断格式）。
pub fn build_finish_text(remaining: &[String], budget_exhausted: bool) -> String {
    let mut text = if budget_exhausted {
        "本次执行已达到步数上限，任务尚未完成。可回复「继续」接着处理。".to_string()
    } else {
        "任务尚未完成，仍有未处理事项。可回复「继续」接着处理。".to_string()
    };
    if !remaining.is_empty() {
        text.push_str("\n\n未完成事项：");
        for item in remaining {
            text.push_str(&format!("\n- {item}"));
        }
    }
    text
}

/// 在基础消息后追加续跑简报（作为最后一条 user 消息），保留原有系统提示。
pub fn next_segment_messages(base: &[Message], briefing: &str) -> Vec<Message> {
    let mut next = base.to_vec();
    next.push(Message::user(briefing.to_string()));
    next
}

/// 从 todo 工具 payload 解析待办项内容。
///
/// 格式为 `{"kind":"todo","todos":[{"id","content","status"}]}`，仅返回
/// `status` 为 `pending` 或 `in_progress` 的 `content`；解析失败返回空列表。
pub fn pending_todo_items(payload: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(payload) else {
        return Vec::new();
    };
    if value.get("kind").and_then(serde_json::Value::as_str) != Some("todo") {
        return Vec::new();
    }
    value
        .get("todos")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let status = item.get("status").and_then(serde_json::Value::as_str)?;
                    if status != "pending" && status != "in_progress" {
                        return None;
                    }
                    item.get("content")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_turn_limit_continues_with_briefing() {
        let budget = HarnessBudget {
            per_segment_turns: 12,
            max_segments: 4,
            total_turns: 40,
            wall_time_limit_secs: 0,
        };
        let mut t = HarnessTracker::new("使项目运行起来", budget);
        let summary = SegmentSummary {
            end: SegmentEnd::HitTurnLimit,
            turns_used: 12,
            text: "构建中".into(),
            failed_tools: 1,
            pending_todos: vec!["运行测试".into()],
            last_failure: Some("cargo_test 失败: exit code 1".into()),
        };
        match t.on_segment(&summary, 10) {
            HarnessDecision::Continue { briefing } => {
                assert!(briefing.contains("使项目运行起来"));
                assert!(briefing.contains("运行测试"));
            }
            _ => panic!("expected continue"),
        }
    }

    #[test]
    fn budget_exhausted_finishes_with_remaining_list() {
        let budget = HarnessBudget {
            per_segment_turns: 1,
            max_segments: 1,
            total_turns: 1,
            wall_time_limit_secs: 0,
        };
        let mut t = HarnessTracker::new("目标", budget);
        let summary = SegmentSummary {
            end: SegmentEnd::HitTurnLimit,
            turns_used: 1,
            text: "做了一半".into(),
            failed_tools: 0,
            pending_todos: vec!["验证端点".into()],
            last_failure: None,
        };
        match t.on_segment(&summary, 5) {
            HarnessDecision::Finish { text, completed } => {
                assert!(!completed);
                assert!(text.contains("未完成"));
                assert!(text.contains("验证端点"));
            }
            _ => panic!("expected finish"),
        }
    }

    #[test]
    fn failed_segment_aborts() {
        let mut t = HarnessTracker::new("目标", HarnessBudget::default());
        let summary = SegmentSummary {
            end: SegmentEnd::Failed("provider 401".into()),
            turns_used: 1,
            text: String::new(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        assert!(matches!(t.on_segment(&summary, 1), HarnessDecision::Abort { .. }));
    }

    #[test]
    fn pending_todos_after_closure_continue_until_budget_exhausted() {
        let mut t = HarnessTracker::new("目标", HarnessBudget::default());
        let summary = SegmentSummary {
            end: SegmentEnd::Completed,
            turns_used: 3,
            text: "做完了".into(),
            failed_tools: 0,
            pending_todos: vec!["检查测试".into()],
            last_failure: None,
        };
        assert!(matches!(
            t.on_segment(&summary, 1),
            HarnessDecision::Closure { .. }
        ));
        let second = SegmentSummary {
            turns_used: 1,
            pending_todos: vec!["检查测试".into()],
            ..summary
        };
        // 第 2、3、4 段仍未清完待办：继续自动续跑而不是停下。
        for elapsed in [2u64, 3, 4] {
            match t.on_segment(&second, elapsed) {
                HarnessDecision::Continue { briefing } => {
                    assert!(briefing.contains("检查测试"));
                }
                other => panic!("expected continue, got {other:?}"),
            }
        }
        // 第 5 段触及 max_segments：诚实收尾并列出未完成项。
        match t.on_segment(&second, 5) {
            HarnessDecision::Finish { completed, text } => {
                assert!(!completed);
                assert!(text.contains("未完成"));
                assert!(text.contains("检查测试"));
            }
            other => panic!("expected finish, got {other:?}"),
        }
    }

    #[test]
    fn closure_failed_tools_continue_then_finish_incomplete() {
        let mut t = HarnessTracker::new("目标", HarnessBudget::default());
        let summary = SegmentSummary {
            end: SegmentEnd::Completed,
            turns_used: 2,
            text: "尝试修复".into(),
            failed_tools: 1,
            pending_todos: vec![],
            last_failure: Some("shell 失败: permission denied".into()),
        };
        assert!(matches!(
            t.on_segment(&summary, 1),
            HarnessDecision::Closure { .. }
        ));
        let second = SegmentSummary {
            turns_used: 1,
            failed_tools: 1,
            last_failure: Some("shell 失败: permission denied".into()),
            ..summary
        };
        assert!(matches!(
            t.on_segment(&second, 2),
            HarnessDecision::Continue { .. }
        ));
        assert!(matches!(
            t.on_segment(&second, 3),
            HarnessDecision::Continue { .. }
        ));
        assert!(matches!(
            t.on_segment(&second, 4),
            HarnessDecision::Continue { .. }
        ));
        match t.on_segment(&second, 5) {
            HarnessDecision::Finish { completed, text } => {
                assert!(!completed);
                assert!(text.contains("shell 失败: permission denied"));
                assert!(text.contains("未完成"));
            }
            other => panic!("expected finish, got {other:?}"),
        }
    }

    #[test]
    fn transient_error_retries_at_most_once() {
        let mut t = HarnessTracker::new("目标", HarnessBudget::default());
        let summary = SegmentSummary {
            end: SegmentEnd::Failed("Provider error: 429 Too Many Requests".into()),
            turns_used: 1,
            text: String::new(),
            failed_tools: 0,
            pending_todos: vec!["继续".into()],
            last_failure: None,
        };
        match t.on_segment(&summary, 1) {
            HarnessDecision::Retry { briefing } => {
                assert!(briefing.contains("429 Too Many Requests"));
            }
            _ => panic!("expected retry"),
        }
        assert!(matches!(
            t.on_segment(&summary, 2),
            HarnessDecision::Abort { .. }
        ));
    }

    #[test]
    fn auth_error_does_not_retry() {
        let mut t = HarnessTracker::new("目标", HarnessBudget::default());
        let summary = SegmentSummary {
            end: SegmentEnd::Failed("Provider error: 401 Unauthorized".into()),
            turns_used: 1,
            text: String::new(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        assert!(matches!(
            t.on_segment(&summary, 1),
            HarnessDecision::Abort { .. }
        ));
    }

    #[test]
    fn transient_error_does_not_retry_when_budget_exhausted() {
        let budget = HarnessBudget {
            per_segment_turns: 1,
            max_segments: 1,
            total_turns: 1,
            wall_time_limit_secs: 0,
        };
        let mut t = HarnessTracker::new("目标", budget);
        let summary = SegmentSummary {
            end: SegmentEnd::Failed("Provider error: 503 Service Unavailable".into()),
            turns_used: 1,
            text: String::new(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        assert!(matches!(
            t.on_segment(&summary, 1),
            HarnessDecision::Abort { .. }
        ));
    }

    #[test]
    fn transient_provider_error_classification() {
        assert!(is_transient_provider_error(
            "Provider error: HTTP 429 Too Many Requests"
        ));
        assert!(is_transient_provider_error("error sending request"));
        assert!(is_transient_provider_error("request timed out"));
        assert!(!is_transient_provider_error("Provider error: 401 Unauthorized"));
        assert!(!is_transient_provider_error("Provider error: 403 Forbidden"));
        assert!(!is_transient_provider_error("Provider error: invalid model id"));
        assert!(!is_transient_provider_error("cancelled by user"));
        assert!(!is_transient_provider_error("exit code 5000"));
    }

    #[test]
    fn next_segment_messages_keeps_system_and_appends_user_briefing() {
        let base = vec![
            Message::system("系统提示".to_string()),
            Message::user("原始问题".to_string()),
        ];
        let next = next_segment_messages(&base, "续跑简报");
        assert_eq!(next.len(), 3);
        assert!(matches!(next.first(), Some(Message::System { .. })));
        assert!(matches!(
            next.last(),
            Some(Message::User { content })
                if matches!(content.first(), Some(rig::message::UserContent::Text(t)) if t.text == "续跑简报")
        ));
    }

    #[test]
    fn pending_todo_items_returns_pending_and_in_progress() {
        let payload = r#"{"kind":"todo","todos":[{"id":"1","content":"跑测试","status":"pending"},{"id":"2","content":"改代码","status":"completed"},{"id":"3","content":"写文档","status":"in_progress"}]}"#;
        assert_eq!(pending_todo_items(payload), vec!["跑测试", "写文档"]);
        assert!(pending_todo_items("not json").is_empty());
    }

    #[test]
    fn completed_segment_wins_over_segment_budget() {
        let budget = HarnessBudget {
            per_segment_turns: 12,
            max_segments: 1,
            total_turns: 40,
            wall_time_limit_secs: 0,
        };
        let mut t = HarnessTracker::new("目标", budget);
        let summary = SegmentSummary {
            end: SegmentEnd::Completed,
            turns_used: 3,
            text: "已完成全部验证".into(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        match t.on_segment(&summary, 5) {
            HarnessDecision::Finish { completed, text } => {
                assert!(completed);
                assert_eq!(text, "已完成全部验证");
            }
            _ => panic!("expected finish"),
        }
    }

    #[test]
    fn completed_segment_wins_over_turn_budget() {
        let budget = HarnessBudget {
            per_segment_turns: 12,
            max_segments: 4,
            total_turns: 40,
            wall_time_limit_secs: 0,
        };
        let mut t = HarnessTracker::new("目标", budget);
        let limit = SegmentSummary {
            end: SegmentEnd::HitTurnLimit,
            turns_used: 12,
            text: "阶段进展".into(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        assert!(matches!(
            t.on_segment(&limit, 1),
            HarnessDecision::Continue { .. }
        ));
        assert!(matches!(
            t.on_segment(&limit, 2),
            HarnessDecision::Continue { .. }
        ));
        assert!(matches!(
            t.on_segment(&limit, 3),
            HarnessDecision::Continue { .. }
        ));
        let done = SegmentSummary {
            end: SegmentEnd::Completed,
            turns_used: 5,
            text: "全部完成".into(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        match t.on_segment(&done, 4) {
            HarnessDecision::Finish { completed, text } => {
                assert!(completed);
                assert_eq!(text, "全部完成");
            }
            _ => panic!("expected finish"),
        }
    }

    #[test]
    fn next_segment_turns_is_clamped_to_remaining_total_budget() {
        let t = HarnessTracker::new("目标", HarnessBudget::default());
        assert_eq!(t.next_segment_turns(), 40);

        // 剩余总回合不足一个单段预算时按剩余量收紧。
        let budget = HarnessBudget {
            per_segment_turns: 12,
            max_segments: 4,
            total_turns: 40,
            wall_time_limit_secs: 0,
        };
        let mut t = HarnessTracker::new("目标", budget);
        assert_eq!(t.next_segment_turns(), 12);

        let limit = SegmentSummary {
            end: SegmentEnd::HitTurnLimit,
            turns_used: 12,
            text: "进展".into(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        t.on_segment(&limit, 1);
        t.on_segment(&limit, 2);
        t.on_segment(&limit, 3);
        assert_eq!(t.turns_used(), 36);
        assert_eq!(t.next_segment_turns(), 4);
    }

    #[test]
    fn harness_budget_defaults_are_raised() {
        let budget = HarnessBudget::default();
        assert_eq!(budget.per_segment_turns, 40);
        assert_eq!(budget.max_segments, 5);
        assert_eq!(budget.total_turns, 200);
        assert_eq!(budget.wall_time_limit_secs, 0);
        let tracker = HarnessTracker::new("目标", budget);
        assert_eq!(tracker.next_segment_turns(), 40);
    }

    #[test]
    fn wall_time_limit_exhaustion_finishes() {
        let budget = HarnessBudget {
            per_segment_turns: 12,
            max_segments: 4,
            total_turns: 40,
            wall_time_limit_secs: 10,
        };
        let mut t = HarnessTracker::new("目标", budget);
        let summary = SegmentSummary {
            end: SegmentEnd::HitTurnLimit,
            turns_used: 2,
            text: "进展".into(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        match t.on_segment(&summary, 10) {
            HarnessDecision::Finish { completed, text } => {
                assert!(!completed);
                assert!(!text.contains("任务未完全验证"));
                assert!(!text.contains("回合或时间预算已耗尽"));
                assert!(!text.contains("原因："));
                assert!(text.contains("继续"));
            }
            _ => panic!("expected finish"),
        }
    }

    #[test]
    fn budget_exhausted_without_remaining_items_has_no_placeholder() {
        let budget = HarnessBudget {
            per_segment_turns: 1,
            max_segments: 1,
            total_turns: 1,
            wall_time_limit_secs: 0,
        };
        let mut t = HarnessTracker::new("目标", budget);
        let summary = SegmentSummary {
            end: SegmentEnd::HitTurnLimit,
            turns_used: 1,
            text: "做了一半".into(),
            failed_tools: 0,
            pending_todos: vec![],
            last_failure: None,
        };
        match t.on_segment(&summary, 5) {
            HarnessDecision::Finish { completed, text } => {
                assert!(!completed);
                assert!(text.contains("继续"));
                assert!(!text.contains("未完成事项"));
                assert!(!text.contains("任务未完全验证"));
                assert!(!text.contains("回合或时间预算已耗尽"));
            }
            _ => panic!("expected finish"),
        }
    }
}
