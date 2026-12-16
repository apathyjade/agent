//! 意图拆解评测（手动通道，默认 `#[ignore]`）。
//!
//! 运行：`INTENT_ROUTING_EVAL=1 cargo test -p agent --test intent_decomposition_eval -- --ignored --nocapture`

#![allow(clippy::disallowed_methods)]

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::Mutex;

use agent_core::db::repository::Database;
use agent_llm::intent::classifier::LlmReranker;
use agent_llm::intent::router::IntentRouter;
use agent_llm::intent::{RouteContext, RouterConfig};
use agent_llm::provider::ProviderRegistry;

fn test_db() -> Arc<Mutex<Database>> {
    Arc::new(Mutex::new(Database::new_test().expect("in-memory db")))
}
/// 评测标注里的一条期望任务（每条任务对应一个意图）。
#[derive(serde::Deserialize)]
struct ExpectedTask {
    intent_id: String,
}

/// 拆解评测集里的一条样例。
#[derive(serde::Deserialize)]
struct DecomposeEvalEntry {
    message: String,
    /// 有序任务清单：顺序即模型应产出的任务顺序。
    #[serde(default)]
    expected_tasks: Vec<ExpectedTask>,
    #[serde(default = "default_decompose_category")]
    category: String,
}

impl DecomposeEvalEntry {
    /// 期望的任务意图序列（保留顺序）。
    fn expected_intent_ids(&self) -> Vec<String> {
        self.expected_tasks
            .iter()
            .map(|task| task.intent_id.clone())
            .collect()
    }
}

fn default_decompose_category() -> String {
    "single".to_string()
}

fn eval_p50(mut samples: Vec<u64>) -> u64 {
    if samples.is_empty() {
        return 0;
    }
    samples.sort_unstable();
    samples[samples.len() / 2]
}

/// 多意图拆解评测的手动通道。运行方式：
/// `INTENT_ROUTING_EVAL=1 cargo test --lib intent_decomposition_eval -- --ignored --nocapture`
///
/// 指标：集合准确率（全部 / 排除 ambiguous / single / multi）、多意图顺序准确率、
/// 意图召回、零意图准确率、ambiguous 的 uncertain 覆盖率、幻觉率、调用次数与 p50 耗时。
#[tokio::test]
#[ignore]
async fn intent_decomposition_eval() {
    if std::env::var("INTENT_ROUTING_EVAL").ok().as_deref() != Some("1") {
        eprintln!("set INTENT_ROUTING_EVAL=1 to run the decomposition eval");
        return;
    }

    let fixture: Vec<DecomposeEvalEntry> =
        serde_json::from_str(include_str!("fixtures/intent_decomposition_eval.json"))
            .expect("valid decomposition eval fixture");

    let app_config = agent_api::config::AppConfig::load().unwrap_or_default();
    // provider 缓存已由 `resolved_model_configs` 从 keychain 补齐 key。
    let models = app_config.resolved_model_configs();

    let db = test_db();
    let allowed_ids: HashSet<String> = {
        let guard = db.lock().await;
        agent_features::intent_management::seeds::seed_builtin_intents(&guard)
            .expect("seed built-in intents");
        guard
            .list_all_enabled_intents()
            .expect("list intents")
            .into_iter()
            .map(|intent| intent.id)
            .collect()
    };

    let mut providers = ProviderRegistry::new(&models);
    // 兜底模型来自系统设置；没有设置时保持为空，不再取「第一个模型」。
    providers.set_default_model_id(app_config.default_model_id(&models).as_deref());
    let providers = Arc::new(Mutex::new(providers));
    // 允许用 `INTENT_EVAL_MODEL_ID` 覆盖拆解模型，便于横向比较不同模型的
    // 准确率与延迟（例如换用更快的模型来消除超时）。
    let eval_model_id = std::env::var("INTENT_EVAL_MODEL_ID")
        .ok()
        .filter(|id| !id.trim().is_empty())
        .or_else(|| {
            app_config
                .intent
                .classifier_model_id
                .as_ref()
                .map(|reference| reference.model_id.clone())
        });
    let decomposer = Arc::new(LlmReranker::new(providers, eval_model_id));
    let router = Arc::new(IntentRouter::new(
        db,
        None,
        decomposer,
        RouterConfig {
            enabled: app_config.intent.enabled,
            llm_rerank_enabled: app_config.intent.llm_rerank_enabled,
            llm_timeout_ms: app_config.intent.llm_timeout_ms,
            probe_enabled: app_config.intent.probe_enabled,
            probe_timeout_ms: app_config.intent.probe_timeout_ms,
            routing_budget_ms: app_config.intent.routing_budget_ms,
        },
    ));

    let mut single_total = 0usize;
    let mut single_correct = 0usize;
    let mut zero_total = 0usize;
    let mut zero_correct = 0usize;
    let mut multi_total = 0usize;
    let mut multi_correct = 0usize;
    let mut multi_ordered_correct = 0usize;
    let mut ambiguous_total = 0usize;
    let mut ambiguous_uncertain = 0usize;
    let mut set_correct = 0usize;
    let mut non_ambiguous_total = 0usize;
    let mut non_ambiguous_correct = 0usize;
    let mut recall_hit = 0usize;
    let mut recall_total = 0usize;
    let mut predicted_total = 0usize;
    let mut hallucinated = 0usize;
    let mut llm_calls = 0usize;
    let mut latencies = Vec::new();

    for entry in &fixture {
        let started = Instant::now();
        let decomposition = router
            .decompose(RouteContext {
                session_id: "eval",
                content: &entry.message,
                recent_messages: &[],
                prior_domain: Some("builtin.software_dev"),
                pinned: true,
                project_root: None,
                session_tools: None,
                clarify: None,
            })
            .await;
        latencies.push(started.elapsed().as_millis() as u64);
        llm_calls += decomposition.evidence.llm_calls;

        let predicted_order: Vec<String> = decomposition
            .intents
            .iter()
            .map(|item| item.intent.id.clone())
            .collect();
        let predicted: HashSet<String> = predicted_order.iter().cloned().collect();
        let expected_order = entry.expected_intent_ids();
        let expected: HashSet<String> = expected_order.iter().cloned().collect();

        predicted_total += predicted.len();
        hallucinated += predicted
            .iter()
            .filter(|id| !allowed_ids.contains(*id))
            .count();

        // 集合准确率：预测集合与期望集合完全一致（跨全部子集）。
        if predicted == expected {
            set_correct += 1;
        }
        // ambiguous 是设计上允许判错的子集（spec 只要求标 uncertain），
        // 混进总准确率会低估模型，因此单独给一个排除后的口径。
        if entry.category != "ambiguous" {
            non_ambiguous_total += 1;
            if predicted == expected {
                non_ambiguous_correct += 1;
            }
        }
        // 单意图召回：期望集合里的每个意图是否都被拆出来（漏一个即失败）。
        for id in &expected {
            recall_total += 1;
            if predicted.contains(id) {
                recall_hit += 1;
            }
        }

        match entry.category.as_str() {
            "single" => {
                single_total += 1;
                if predicted == expected {
                    single_correct += 1;
                }
            }
            "multi" => {
                multi_total += 1;
                // 顺序：模型返回的任务意图顺序必须与标注顺序一致。
                if predicted == expected {
                    multi_correct += 1;
                } else {
                    // 失败样本：把消息、期望集合、实际集合、耗时与决策来源都打出来，
                    // 便于区分「模型真的返回空数组」「响应超时被吞成零意图」
                    // 与「标注本身有歧义」三种原因。
                    println!(
                        "  [multi miss] message: {}\n    expected: {:?}\n    predicted: {:?}\n    source: {:?} elapsed: {} ms",
                        entry.message,
                        expected_order,
                        predicted_order,
                        decomposition.source,
                        started.elapsed().as_millis()
                    );
                }
                if predicted_order == expected_order {
                    multi_ordered_correct += 1;
                }
            }
            "zero" => {
                zero_total += 1;
                if predicted.is_empty() {
                    zero_correct += 1;
                }
            }
            "ambiguous" => {
                ambiguous_total += 1;
                if decomposition.uncertain {
                    ambiguous_uncertain += 1;
                }
            }
            _ => {}
        }
    }

    let single_accuracy = if single_total == 0 {
        0.0
    } else {
        single_correct as f32 / single_total as f32
    };
    let zero_accuracy = if zero_total == 0 {
        0.0
    } else {
        zero_correct as f32 / zero_total as f32
    };
    let hallucination_rate = if predicted_total == 0 {
        0.0
    } else {
        hallucinated as f32 / predicted_total as f32
    };
    let multi_accuracy = if multi_total == 0 {
        0.0
    } else {
        multi_correct as f32 / multi_total as f32
    };
    let multi_ordered_accuracy = if multi_total == 0 {
        0.0
    } else {
        multi_ordered_correct as f32 / multi_total as f32
    };
    let set_accuracy = if fixture.is_empty() {
        0.0
    } else {
        set_correct as f32 / fixture.len() as f32
    };
    let non_ambiguous_accuracy = if non_ambiguous_total == 0 {
        0.0
    } else {
        non_ambiguous_correct as f32 / non_ambiguous_total as f32
    };
    let ambiguous_uncertain_rate = if ambiguous_total == 0 {
        0.0
    } else {
        ambiguous_uncertain as f32 / ambiguous_total as f32
    };
    let recall_rate = if recall_total == 0 {
        0.0
    } else {
        recall_hit as f32 / recall_total as f32
    };

    println!("intent decomposition eval");
    println!(
        "  set accuracy (all): {set_correct}/{} ({set_accuracy:.2})",
        fixture.len()
    );
    println!(
        "  set accuracy (excluding ambiguous): {non_ambiguous_correct}/{non_ambiguous_total} ({non_ambiguous_accuracy:.2})"
    );
    println!("  set accuracy (single): {single_correct}/{single_total} ({single_accuracy:.2})");
    println!("  set accuracy (multi): {multi_correct}/{multi_total} ({multi_accuracy:.2})");
    println!(
        "  ordered accuracy (multi): {multi_ordered_correct}/{multi_total} ({multi_ordered_accuracy:.2})"
    );
    println!("  intent recall: {recall_hit}/{recall_total} ({recall_rate:.2})");
    println!("  zero-intent accuracy: {zero_correct}/{zero_total} ({zero_accuracy:.2})");
    println!(
        "  ambiguous uncertain: {ambiguous_uncertain}/{ambiguous_total} ({ambiguous_uncertain_rate:.2})"
    );
    println!("  hallucination rate: {hallucinated}/{predicted_total} ({hallucination_rate:.2})");
    println!("  llm calls: {llm_calls}");
    // 尾部延迟要先算：`eval_p50` 按值消耗 `latencies`，所以排序副本要提前取。
    let mut sorted = latencies.clone();
    sorted.sort_unstable();
    let p95 = sorted
        .get(((sorted.len() as f32 * 0.95) as usize).min(sorted.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0);
    let max = sorted.last().copied().unwrap_or(0);
    println!("  p50 latency: {} ms", eval_p50(latencies));
    println!("  p95 latency: {p95} ms");
    println!("  max latency: {max} ms");

    assert!(single_accuracy >= 0.0);
    assert!(zero_accuracy >= 0.0);
}
