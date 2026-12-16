//! 回合意图产物（`turn_intent` 事件）的端到端契约。
//!
//! 这里验证两件前端依赖的东西：
//! 1. `TurnIntentOutcome` 的 serde 形状（`kind` 标签 + 各结局字段）；
//! 2. 拆解结果到四种产物的判定矩阵（不可用 > 达标意图 > 显式澄清 > 全低置信 > 闲聊 > 空）。
//!
//! 判定是纯函数，不依赖模型，因此这些用例可以在 CI 里稳定跑。

use agent_api::clarification::{decide_round_with_limit, RoundOutcome};
use agent_api::intent_plan::{DecomposedIntentPayload, ScopePayload};
use agent_api::turn_intent::{
    classify_outcome, IntentDecision, TurnIntentOutcome, CONTROL_CHAT_ID, CONTROL_CLARIFY_ID,
};
use agent_llm::intent::{
    DecisionEvidence, DecisionSource, DecomposedIntent, Decomposition, IntentConfig, IntentResult,
    PathSelection,
};

fn intent(id: &str) -> IntentResult {
    IntentResult {
        id: id.to_string(),
        name: format!("intent {id}"),
        description: format!("{id} description"),
        domain_id: "test.domain".to_string(),
        domain_name: "test".to_string(),
        config: IntentConfig {
            system_prompt_appendix: None,
            enabled_tools: Some(vec!["read".to_string()]),
            model_id: None,
            max_iterations: None,
            auto_escalate: false,
            workflow: None,
            preferred_roles: Vec::new(),
            allowed_subagents: Vec::new(),
            budget_cap: None,
        },
        path: PathSelection::Fast,
        confidence: 0.9,
    }
}

fn decomposition(items: Vec<DecomposedIntent>) -> Decomposition {
    Decomposition::from_intents(
        items,
        DecisionSource::Llm,
        Vec::new(),
        DecisionEvidence::default(),
    )
}

fn empty_decomposition() -> Decomposition {
    Decomposition::zero_intent(
        DecisionSource::Fallback,
        Vec::new(),
        DecisionEvidence::default(),
    )
}

fn scope() -> ScopePayload {
    ScopePayload {
        status: "not_requested".to_string(),
        cached: false,
        tools: Vec::new(),
        prompts: Vec::new(),
        memory_limit: None,
        truncated: false,
    }
}

/// 前端按 `kind` 分发；chat / unavailable 不应携带任何多余字段。
#[test]
fn chat_and_unavailable_outcomes_serialize_to_kind_only() {
    let chat = serde_json::to_value(TurnIntentOutcome::Chat).expect("serialize chat");
    assert_eq!(chat, serde_json::json!({ "kind": "chat" }));

    let unavailable =
        serde_json::to_value(TurnIntentOutcome::Unavailable).expect("serialize unavailable");
    assert_eq!(unavailable, serde_json::json!({ "kind": "unavailable" }));
}

#[test]
fn clarify_outcome_carries_question_and_round() {
    let value = serde_json::to_value(TurnIntentOutcome::Clarify {
        clarification_id: "clr-1".to_string(),
        question: "要改哪个模块？".to_string(),
        round: 2,
        max_rounds: 3,
    })
    .expect("serialize clarify");

    assert_eq!(value["kind"], "clarify");
    assert_eq!(value["clarification_id"], "clr-1");
    assert_eq!(value["question"], "要改哪个模块？");
    assert_eq!(value["round"], 2);
    assert_eq!(value["max_rounds"], 3);
}

#[test]
fn task_outcome_carries_plan_intents_and_scope() {
    let value = serde_json::to_value(TurnIntentOutcome::Task {
        plan_id: "plan-1".to_string(),
        intents: vec![DecomposedIntentPayload {
            intent_id: "test.implement".to_string(),
            intent_name: "实现功能".to_string(),
            instruction: "实现 CSV 导出".to_string(),
            confidence: 0.9,
            uncertain: false,
            allowed_tools: vec!["read".to_string()],
            model_id: None,
            max_iterations: None,
            path: "fast".to_string(),
            probe_evidence: None,
        }],
        scope: scope(),
    })
    .expect("serialize task");

    assert_eq!(value["kind"], "task");
    assert_eq!(value["plan_id"], "plan-1");
    assert_eq!(value["intents"][0]["intent_id"], "test.implement");
    assert_eq!(value["scope"]["status"], "not_requested");
}

#[test]
fn greeting_is_chat_and_engineering_is_task() {
    let chat = decomposition(vec![DecomposedIntent::new(
        intent(CONTROL_CHAT_ID),
        "你好".to_string(),
        0.95,
        false,
    )]);
    assert!(matches!(classify_outcome(&chat), IntentDecision::Chat));

    let task = decomposition(vec![DecomposedIntent::new(
        intent("test.implement"),
        "把路由改成每轮识别".to_string(),
        0.9,
        false,
    )]);
    assert!(matches!(
        classify_outcome(&task),
        IntentDecision::Task { .. }
    ));
}

#[test]
fn vague_request_and_empty_result_ask_for_clarification() {
    // 有工程意图但置信度不够 / 标了 uncertain：先问清楚再动手。
    let low = decomposition(vec![DecomposedIntent::new(
        intent("test.implement"),
        "帮我弄一下".to_string(),
        0.2,
        true,
    )]);
    assert!(matches!(
        classify_outcome(&low),
        IntentDecision::Clarify { .. }
    ));

    assert!(matches!(
        classify_outcome(&empty_decomposition()),
        IntentDecision::Clarify { .. }
    ));
}

#[test]
fn explicit_clarify_intent_wins_over_low_confidence_tasks() {
    let mixed = decomposition(vec![
        DecomposedIntent::new(intent("test.implement"), "改路由".to_string(), 0.2, true),
        DecomposedIntent::new(intent(CONTROL_CLARIFY_ID), "先问我".to_string(), 0.9, false),
    ]);

    assert!(matches!(
        classify_outcome(&mixed),
        IntentDecision::Clarify { .. }
    ));
}

#[test]
fn unavailable_router_result_wins_over_everything() {
    let unavailable = Decomposition::zero_intent(
        DecisionSource::Unavailable,
        Vec::new(),
        DecisionEvidence::default(),
    );

    assert!(matches!(
        classify_outcome(&unavailable),
        IntentDecision::Unavailable
    ));
}

#[test]
fn direct_do_stops_clarifying_and_keeps_the_task() {
    // 用户说「直接做」：第一轮就不再追问，随后按现有信息继续成任务。
    assert!(matches!(
        decide_round_with_limit(
            &IntentDecision::Clarify {
                reason: agent_api::turn_intent::ClarifyReason::LowConfidence
            },
            false,
            0,
            3,
            "直接做"
        ),
        RoundOutcome::StopAsking
    ));

    let task = decomposition(vec![DecomposedIntent::new(
        intent("test.implement"),
        "改路由".to_string(),
        0.9,
        false,
    )]);
    assert!(matches!(
        classify_outcome(&task),
        IntentDecision::Task { .. }
    ));
}

#[test]
fn legacy_intent_json_reads_as_tasks() {
    let legacy = r#"{"intents":[{"intent_id":"a","instruction":"x"}]}"#;
    let tasks = agent_api::session::parse_turn_intents(legacy);
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].intent_id, "a");
    assert_eq!(tasks[0].instruction, "x");
}

#[test]
fn new_intent_json_round_trips_tasks_and_keeps_order() {
    let raw = serde_json::json!({"tasks":[
        {"intent_id":"b","instruction":"second"},
        {"intent_id":"a","instruction":"first"}
    ]})
    .to_string();
    let tasks = agent_api::session::parse_turn_intents(&raw);
    assert_eq!(
        tasks.iter().map(|task| task.intent_id.as_str()).collect::<Vec<_>>(),
        vec!["b", "a"]
    );
}

#[test]
fn unreadable_intent_json_is_empty_not_an_error() {
    assert!(agent_api::session::parse_turn_intents("not json").is_empty());
    assert!(agent_api::session::parse_turn_intents("{}").is_empty());
}
