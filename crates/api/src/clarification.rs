//! 澄清回合的轮次状态机。
//!
//! 这里只保留纯判定：还要不要问、这一问是不是「直接做」、用户是不是换了话题。
//! 落库与事件由 `session` 的回合层负责，因此本模块可以脱离数据库单测。

use crate::turn_intent::{ClarifyReason, IntentDecision};

/// 单次澄清最多提几轮问题。
pub const MAX_CLARIFY_ROUNDS: u32 = 3;

/// 用户表达「别再问了」的短语。
pub const DIRECT_EXECUTE_PATTERNS: [&str; 4] = ["直接做", "就这样", "按你说的", "直接开始"];

/// 本轮该继续问，还是停止提问。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundAction {
    /// 再提一个问题。
    Ask,
    /// 停止提问，按现有信息继续。
    Resolve,
}

/// 用户是否说了「别再问了」。
pub fn wants_direct_execute(content: &str) -> bool {
    let content = content.trim();
    DIRECT_EXECUTE_PATTERNS
        .iter()
        .any(|pattern| content.contains(pattern))
}

/// 已问 `prev_round` 轮时，下一步是继续问还是停止。
pub fn next_round(prev_round: u32, max_rounds: u32) -> RoundAction {
    if prev_round >= max_rounds {
        RoundAction::Resolve
    } else {
        RoundAction::Ask
    }
}

/// 先判「直接做」，再判轮次上限。
pub fn next_round_for(content: &str, prev_round: u32, max_rounds: u32) -> RoundAction {
    if wants_direct_execute(content) {
        RoundAction::Resolve
    } else {
        next_round(prev_round, max_rounds)
    }
}

/// 一轮澄清之后该怎么走。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundOutcome {
    /// 不走澄清流程，直接按普通回合执行。
    Proceed,
    /// 用户在回答旧问题时换了话题：作废旧会话，按新意图继续。
    CancelStale,
    /// 继续提问（`1` 起），参数是这一问的轮次。
    Ask(u32),
    /// 到轮次上限或用户要求「直接做」：结束会话，按现有信息继续。
    StopAsking,
}

/// 综合意图判定、旧会话轮次与用户措辞，决定本轮是问、是停还是照常执行。
pub fn decide_round(
    decision: &IntentDecision,
    has_pending: bool,
    prev_round: u32,
    content: &str,
) -> RoundOutcome {
    decide_round_with_limit(decision, has_pending, prev_round, MAX_CLARIFY_ROUNDS, content)
}

/// 与 [`decide_round`] 相同，但轮次上限由调用方给出（配置项可调）。
pub fn decide_round_with_limit(
    decision: &IntentDecision,
    has_pending: bool,
    prev_round: u32,
    max_rounds: u32,
    content: &str,
) -> RoundOutcome {
    if has_pending && is_topic_switch(decision) {
        return RoundOutcome::CancelStale;
    }
    if !matches!(decision, IntentDecision::Clarify { .. }) {
        return RoundOutcome::Proceed;
    }
    if next_round_for(content, prev_round, max_rounds) == RoundAction::Resolve {
        return RoundOutcome::StopAsking;
    }
    RoundOutcome::Ask(prev_round + 1)
}

/// 当前消息是否已经换到另一个话题（有明确工程意图或明确闲聊）。
///
/// 仍在「信息不足」时视为在回答上一轮问题，不算换话题。
pub fn is_topic_switch(decision: &IntentDecision) -> bool {
    match decision {
        IntentDecision::Task { .. } | IntentDecision::Chat => true,
        IntentDecision::Clarify { reason } => {
            // 显式澄清与空结果更像「还在同一件事上」；只有旧会话里出现全新
            // 低置信工程意图时才可能是换话题，但无法确定，保守地不切换。
            let _ = reason;
            false
        }
        IntentDecision::Unavailable => false,
    }
}

/// 第 `round` 轮（1 起）的固定追问模板；模型生成留给后续迭代。
pub fn template_question(round: u32) -> String {
    match round {
        1 => "你想让我处理哪一部分？可以说说模块或文件。".to_string(),
        2 => "能补充一下范围吗？比如只改一个函数，还是整条链路都要动。".to_string(),
        _ => "最后一问：怎样算完成？有没有可验证的验收标准。".to_string(),
    }
}

/// 显式澄清意图是否命中。
pub fn is_explicit_clarify(reason: ClarifyReason) -> bool {
    reason == ClarifyReason::Explicit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turn_intent::{IntentDecision, IntentSignal};
    use agent_llm::intent::{DecisionSource, Decomposition};

    #[test]
    fn stops_asking_at_max_rounds() {
        assert_eq!(next_round(2, 3), RoundAction::Ask);
        assert_eq!(next_round(3, 3), RoundAction::Resolve);
        assert_eq!(next_round(4, 3), RoundAction::Resolve);
    }

    #[test]
    fn direct_execute_overrides_rounds() {
        assert!(wants_direct_execute("别问了，直接做"));
        assert_eq!(next_round_for("直接做", 0, 3), RoundAction::Resolve);
        assert_eq!(next_round_for("直接开始吧", 0, MAX_CLARIFY_ROUNDS), RoundAction::Resolve);
        assert_eq!(next_round_for("路由模块", 0, 3), RoundAction::Ask);
    }

    #[test]
    fn confident_task_switches_topic() {
        let decision = IntentDecision::Task {
            signals: vec![IntentSignal {
                id: "custom.implement".to_string(),
                confidence: 0.9,
                uncertain: false,
            }],
            confidence: 0.9,
        };
        assert!(is_topic_switch(&decision));
    }

    #[test]
    fn plain_answer_is_not_topic_switch() {
        assert!(!is_topic_switch(&IntentDecision::Clarify {
            reason: ClarifyReason::LowConfidence
        }));
        assert!(!is_topic_switch(&IntentDecision::Clarify {
            reason: ClarifyReason::Empty
        }));
        assert!(!is_topic_switch(&IntentDecision::Unavailable));
    }

    #[test]
    fn unavailable_is_never_a_topic_switch() {
        let decomposition = Decomposition::zero_intent(
            DecisionSource::Unavailable,
            Vec::new(),
            Default::default(),
        );
        let decision = crate::turn_intent::classify_outcome(&decomposition);
        assert!(!is_topic_switch(&decision));
    }

    #[test]
    fn template_questions_cover_three_rounds() {
        assert!(template_question(1).contains("哪一部分"));
        assert!(template_question(2).contains("范围"));
        assert!(template_question(3).contains("验收"));
    }

    fn low_confidence() -> IntentDecision {
        IntentDecision::Clarify {
            reason: ClarifyReason::LowConfidence,
        }
    }

    #[test]
    fn low_confidence_asks_until_the_cap() {
        assert_eq!(decide_round(&low_confidence(), false, 0, "帮我弄一下"), RoundOutcome::Ask(1));
        assert_eq!(decide_round(&low_confidence(), true, 1, "路由模块"), RoundOutcome::Ask(2));
        assert_eq!(decide_round(&low_confidence(), true, 2, "只改函数"), RoundOutcome::Ask(3));
        assert_eq!(
            decide_round(&low_confidence(), true, MAX_CLARIFY_ROUNDS, "就这样"),
            RoundOutcome::StopAsking
        );
    }

    #[test]
    fn direct_execute_stops_asking_early() {
        assert_eq!(
            decide_round(&low_confidence(), true, 1, "别问了，直接做"),
            RoundOutcome::StopAsking
        );
    }

    #[test]
    fn a_confident_task_closes_the_pending_session() {
        let decision = IntentDecision::Task {
            signals: vec![IntentSignal {
                id: "custom.implement".to_string(),
                confidence: 0.9,
                uncertain: false,
            }],
            confidence: 0.9,
        };
        assert_eq!(
            decide_round(&decision, true, 1, "改成实现登录"),
            RoundOutcome::CancelStale
        );
        assert_eq!(decide_round(&decision, false, 0, "实现登录"), RoundOutcome::Proceed);
    }

    #[test]
    fn unavailable_never_asks() {
        assert_eq!(
            decide_round(&IntentDecision::Unavailable, true, 1, "随便"),
            RoundOutcome::Proceed
        );
    }
}
