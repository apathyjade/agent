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
            per_segment_turns: 12,
            max_segments: 4,
            total_turns: 40,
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
}

impl From<SegmentResult> for SegmentSummary {
    fn from(result: SegmentResult) -> Self {
        Self {
            end: result.end,
            turns_used: 0,
            text: result.output,
            failed_tools: 0,
            pending_todos: Vec::new(),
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

    /// 消费一段摘要并给出下一决策。
    pub fn on_segment(&mut self, summary: &SegmentSummary, elapsed_secs: u64) -> HarnessDecision {
        self.segment_no += 1;
        self.turns_used += summary.turns_used;

        let note = truncate_chars(summary.text.trim(), 200).trim().to_string();
        if !note.is_empty() {
            self.completed_notes.push(note);
        }

        // 硬错误优先于预算判断：provider 失败/取消必须失败而非收尾完成。
        if let SegmentEnd::Failed(message) = &summary.end {
            return HarnessDecision::Abort {
                error: message.clone(),
            };
        }

        let budget_exhausted = self.turns_used >= self.budget.total_turns
            || self.segment_no >= self.budget.max_segments
            || (self.budget.wall_time_limit_secs > 0
                && elapsed_secs >= self.budget.wall_time_limit_secs);

        if budget_exhausted {
            let remaining = if summary.pending_todos.is_empty() {
                vec!["任务未完全验证".to_string()]
            } else {
                summary.pending_todos.clone()
            };
            let text = build_finish_text(
                &self.goal,
                &self.completed_notes,
                &remaining,
                "回合或时间预算已耗尽",
            );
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
        if (!summary.pending_todos.is_empty() || summary.failed_tools > 0) && !self.closure_used {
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

        HarnessDecision::Finish {
            text: summary.text.clone(),
            completed: true,
        }
    }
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
    let last_failure = if summary.failed_tools > 0 {
        format!("本段有 {} 次工具调用失败", summary.failed_tools)
    } else {
        "无".to_string()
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

/// 拼装预算耗尽/未完成时的收尾文本（含已完成与未完成清单）。
pub fn build_finish_text(goal: &str, completed: &[String], remaining: &[String], reason: &str) -> String {
    let render = |items: &[String]| {
        if items.is_empty() {
            "（无）".to_string()
        } else {
            items
                .iter()
                .map(|item| format!("- {item}"))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    format!(
        "目标：{goal}\n\n已完成：\n{}\n\n未完成：\n{}\n\n原因：{reason}",
        render(completed),
        render(remaining)
    )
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
        };
        assert!(matches!(t.on_segment(&summary, 1), HarnessDecision::Abort { .. }));
    }

    #[test]
    fn pending_todos_trigger_single_closure_segment() {
        let mut t = HarnessTracker::new("目标", HarnessBudget::default());
        let summary = SegmentSummary {
            end: SegmentEnd::Completed,
            turns_used: 3,
            text: "做完了".into(),
            failed_tools: 0,
            pending_todos: vec!["检查测试".into()],
        };
        assert!(matches!(
            t.on_segment(&summary, 1),
            HarnessDecision::Closure { .. }
        ));
        let second = SegmentSummary {
            pending_todos: vec!["检查测试".into()],
            ..summary
        };
        assert!(matches!(
            t.on_segment(&second, 2),
            HarnessDecision::Finish { .. }
        ));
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
        };
        match t.on_segment(&summary, 10) {
            HarnessDecision::Finish { completed, text } => {
                assert!(!completed);
                assert!(text.contains("任务未完全验证"));
            }
            _ => panic!("expected finish"),
        }
    }
}
