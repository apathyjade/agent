//! 回合级意图决策：把一次拆解结果映射成「聊天 / 澄清 / 任务 / 不可用」四种产物。
//!
//! 这里是纯函数层，不碰数据库、不发事件；回合层（`session`）负责补 id、落库与
//! 生成用户可见的文本。这样状态机可以脱离存储单独测试。

use serde::Serialize;

use agent_llm::intent::{DecisionSource, DecomposedIntent, Decomposition};

use crate::intent_plan::{DecomposedIntentPayload, ScopePayload};

/// 系统级闲聊意图 id，与 `features::intent_management::seeds` 保持一致。
pub const CONTROL_CHAT_ID: &str = "builtin.software_dev.chat";
/// 系统级澄清意图 id。
pub const CONTROL_CLARIFY_ID: &str = "builtin.software_dev.clarify";

/// 一条意图信号的最小投影：只保留判定优先级需要的信息。
#[derive(Debug, Clone, PartialEq)]
pub struct IntentSignal {
    pub id: String,
    pub confidence: f32,
    pub uncertain: bool,
}

/// 为什么需要澄清。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClarifyReason {
    /// 模型显式命中澄清意图。
    Explicit,
    /// 有工程意图，但全部低于各自阈值。
    LowConfidence,
    /// 模型返回空数组。
    Empty,
}

/// 纯判定结果：不带 id、不带落库副作用。
#[derive(Debug, Clone, PartialEq)]
pub enum IntentDecision {
    Chat,
    Clarify { reason: ClarifyReason },
    Task {
        signals: Vec<IntentSignal>,
        confidence: f32,
    },
    Unavailable,
}

/// 回合产物：前端按 `kind` 分发（`chat` / `clarify` / `task` / `unavailable`）。
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TurnIntentOutcome {
    Chat,
    Clarify {
        clarification_id: String,
        question: String,
        round: u32,
        max_rounds: u32,
    },
    Task {
        plan_id: String,
        intents: Vec<DecomposedIntentPayload>,
        scope: ScopePayload,
    },
    Unavailable,
}

/// 是否达到该意图自己的置信阈值（`uncertain` 已在路由层算好，不重算）。
pub fn is_confident(signal: &IntentSignal) -> bool {
    !signal.uncertain
}

/// 是否是系统级控制意图（闲聊 / 澄清）。
pub fn is_control_intent(id: &str) -> bool {
    id == CONTROL_CHAT_ID || id == CONTROL_CLARIFY_ID
}

/// 多意图聚合置信度：取最小值，与 `evidence.llm_confidence` 的语义一致。
pub fn aggregate_confidence(intents: &[DecomposedIntent]) -> f32 {
    intents
        .iter()
        .map(|intent| intent.confidence)
        .fold(f32::INFINITY, f32::min)
}

/// 把拆解结果摊平成信号序列，供纯判定使用。
pub fn signals_from(decomposition: &Decomposition) -> Vec<IntentSignal> {
    decomposition
        .intents
        .iter()
        .map(|item| IntentSignal {
            id: item.intent.id.clone(),
            confidence: item.confidence,
            uncertain: item.uncertain,
        })
        .collect()
}

/// 纯判定：优先级为「不可用 > 达标的工程意图 > 显式澄清 > 全低置信 > 闲聊 > 空」。
pub fn classify_signals(unavailable: bool, signals: &[IntentSignal]) -> IntentDecision {
    if unavailable {
        return IntentDecision::Unavailable;
    }

    let tasks: Vec<&IntentSignal> = signals
        .iter()
        .filter(|signal| !is_control_intent(&signal.id))
        .collect();

    let confident: Vec<&IntentSignal> = tasks
        .iter()
        .copied()
        .filter(|signal| is_confident(signal))
        .collect();
    if !confident.is_empty() {
        return IntentDecision::Task {
            signals: confident.iter().map(|signal| (*signal).clone()).collect(),
            confidence: confident
                .iter()
                .map(|signal| signal.confidence)
                .fold(f32::INFINITY, f32::min),
        };
    }

    if signals.iter().any(|signal| signal.id == CONTROL_CLARIFY_ID) {
        return IntentDecision::Clarify {
            reason: ClarifyReason::Explicit,
        };
    }

    if !tasks.is_empty() {
        return IntentDecision::Clarify {
            reason: ClarifyReason::LowConfidence,
        };
    }

    if signals.iter().any(|signal| signal.id == CONTROL_CHAT_ID) {
        return IntentDecision::Chat;
    }

    IntentDecision::Clarify {
        reason: ClarifyReason::Empty,
    }
}

/// 对一次拆解结果做判定；`Task` 里的信号可以回查 `Decomposition.intents` 取指令。
pub fn classify_outcome(decomposition: &Decomposition) -> IntentDecision {
    classify_signals(
        decomposition.source == DecisionSource::Unavailable,
        &signals_from(decomposition),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_llm::intent::{DecisionSource, Decomposition};

    fn signal(id: &str, confidence: f32, uncertain: bool) -> IntentSignal {
        IntentSignal {
            id: id.to_string(),
            confidence,
            uncertain,
        }
    }

    fn task(confidence: f32) -> IntentSignal {
        signal("custom.implement", confidence, false)
    }

    #[test]
    fn confident_task_beats_chat_and_clarify() {
        let signals = vec![
            signal(CONTROL_CHAT_ID, 0.99, false),
            task(0.7),
            signal(CONTROL_CLARIFY_ID, 0.95, false),
        ];

        match classify_signals(false, &signals) {
            IntentDecision::Task { signals, confidence } => {
                assert_eq!(signals.len(), 1);
                assert_eq!(signals[0].id, "custom.implement");
                assert!((confidence - 0.7).abs() < f32::EPSILON);
            }
            other => panic!("expected task, got {other:?}"),
        }
    }

    #[test]
    fn all_low_confidence_tasks_go_clarify() {
        let signals = vec![signal("custom.implement", 0.2, true)];

        match classify_signals(false, &signals) {
            IntentDecision::Clarify { reason } => assert_eq!(reason, ClarifyReason::LowConfidence),
            other => panic!("expected clarify, got {other:?}"),
        }
    }

    #[test]
    fn explicit_chat_alone_is_chat() {
        let signals = vec![signal(CONTROL_CHAT_ID, 0.9, false)];

        assert!(matches!(
            classify_signals(false, &signals),
            IntentDecision::Chat
        ));
    }

    #[test]
    fn empty_signals_are_clarify_empty() {
        match classify_signals(false, &[]) {
            IntentDecision::Clarify { reason } => assert_eq!(reason, ClarifyReason::Empty),
            other => panic!("expected clarify, got {other:?}"),
        }
    }

    #[test]
    fn unavailable_source_wins_over_everything() {
        let decomposition = Decomposition::zero_intent(
            DecisionSource::Unavailable,
            Vec::new(),
            Default::default(),
        );

        assert!(matches!(
            classify_outcome(&decomposition),
            IntentDecision::Unavailable
        ));
    }

    #[test]
    fn aggregate_confidence_is_min_of_selected_tasks() {
        let signals = vec![task(0.9), signal("custom.review", 0.5, false)];

        match classify_signals(false, &signals) {
            IntentDecision::Task { confidence, .. } => {
                assert!((confidence - 0.5).abs() < f32::EPSILON);
            }
            other => panic!("expected task, got {other:?}"),
        }
    }
}
