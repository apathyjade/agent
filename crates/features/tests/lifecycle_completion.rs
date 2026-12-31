use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use agent_core::db::models::{Message as DbMessage, Session, SessionSummary};
use agent_core::db::repository::Database;
use agent_core::error::{AppError, Result};
use agent_features::session::lifecycle::archiver;
use agent_features::session::lifecycle::compactor;
use agent_features::session::lifecycle::config::LifecycleConfig;
use agent_features::session::lifecycle::summarizer;
use agent_features::session::lifecycle::LifecycleManager;
use agent_llm::provider::{ProviderBox, ProviderRegistry, ToolRuntime, TurnOutcome};
use async_trait::async_trait;
use futures::stream::BoxStream;
use rig::agent::StreamingResult;
use rig::completion::Message as ApiMessage;
use serde_json::Value;
use tokio::sync::Mutex as AsyncMutex;

struct RecordingProvider {
    model_id: String,
    prompts: Arc<Mutex<Vec<String>>>,
    responses: Mutex<Vec<String>>,
    fail: bool,
}

#[async_trait]
impl ProviderBox for RecordingProvider {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    async fn prompt(
        &self,
        _preamble: &str,
        prompt: &str,
        _session_id: Option<&str>,
    ) -> Result<String> {
        self.prompts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(prompt.to_string());
        if self.fail {
            return Err(AppError::Provider("summary failed".to_string()));
        }
        let mut responses = self
            .responses
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if responses.len() > 1 {
            Ok(responses.remove(0))
        } else {
            Ok(responses
                .first()
                .cloned()
                .unwrap_or_else(|| "summary".to_string()))
        }
    }

    async fn call_tool(
        &self,
        _preamble: &str,
        _prompt: &str,
        _tool_name: &str,
        _parameters: Value,
        _force: bool,
        _session_id: Option<&str>,
    ) -> Result<Value> {
        Err(AppError::Provider("not used".to_string()))
    }

    async fn chat(
        &self,
        _preamble: &str,
        _prompt: &str,
        _history: &mut Vec<ApiMessage>,
        _session_id: Option<&str>,
    ) -> Result<String> {
        Err(AppError::Provider("not used".to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    async fn prompt_with_tools(
        &self,
        _preamble: &str,
        _prompt: &str,
        _tools: ToolRuntime,
        _max_turns: usize,
        _session_id: Option<&str>,
        _temperature: Option<f64>,
    ) -> Result<TurnOutcome> {
        Err(AppError::Provider("not used".to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    async fn chat_with_tools(
        &self,
        _preamble: &str,
        _prompt: &str,
        _history: &[ApiMessage],
        _tools: ToolRuntime,
        _max_turns: usize,
        _session_id: Option<&str>,
        _temperature: Option<f64>,
    ) -> Result<TurnOutcome> {
        Err(AppError::Provider("not used".to_string()))
    }

    async fn stream_prompt(
        &self,
        _preamble: &str,
        _prompt: &str,
        _session_id: Option<&str>,
    ) -> Result<BoxStream<'static, Result<String>>> {
        Err(AppError::Provider("not used".to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    async fn stream_with_tools(
        &self,
        _preamble: &str,
        _prompt: &str,
        _history: &[ApiMessage],
        _tools: ToolRuntime,
        _max_turns: usize,
        _session_id: Option<&str>,
        _temperature: Option<f64>,
    ) -> Result<StreamingResult> {
        Err(AppError::Provider("not used".to_string()))
    }
}

fn test_db() -> Database {
    Database::new_test().expect("in-memory db")
}

fn make_session(id: &str, title_source: &str, updated_at: &str) -> Session {
    Session {
        id: id.to_string(),
        title: "t".to_string(),
        model_id: "model-x".to_string(),
        provider: "p".to_string(),
        system_prompt: None,
        persona_id: None,
        config: Default::default(),
        title_source: title_source.to_string(),
        archived: false,
        created_at: "2020-01-01T00:00:00Z".to_string(),
        updated_at: updated_at.to_string(),
        project_id: None,
        parent_session_id: None,
        agent_id: None,
        kind: "primary".to_string(),
        task_mode: "auto".to_string(),
        subagent_brief: None,
        base_branch: None,
        base_commit: None,
        branch: None,
        worktree_path: None,
        linked_mcp_servers: Vec::new(),
    }
}

fn insert_message(db: &Database, session_id: &str, id: &str, role: &str, content: &str) {
    db.insert_message(&DbMessage {
        id: id.to_string(),
        session_id: session_id.to_string(),
        role: role.to_string(),
        content: content.to_string(),
        tool_calls: None,
        tool_call_id: None,
        tool_name: None,
        tokens: None,
        created_at: format!("2026-01-01T00:00:0{}Z", id.chars().last().unwrap_or('0')),
    })
    .expect("insert message");
}

fn provider_map(provider: Arc<RecordingProvider>) -> HashMap<String, Arc<dyn ProviderBox>> {
    let mut map: HashMap<String, Arc<dyn ProviderBox>> = HashMap::new();
    map.insert(provider.model_id.clone(), provider);
    map
}

fn lifecycle_with(
    db: Database,
    provider: Arc<RecordingProvider>,
    config: LifecycleConfig,
) -> LifecycleManager {
    let db = Arc::new(AsyncMutex::new(db));
    let providers = Arc::new(AsyncMutex::new(ProviderRegistry::from_providers(
        provider_map(provider),
        None,
    )));
    let manager = LifecycleManager::new(db, providers);
    *manager.config.try_lock().expect("config lock") = config;
    manager
}

fn text_of(message: &ApiMessage) -> String {
    match message {
        ApiMessage::System { content } => content.clone(),
        ApiMessage::User { content } => content
            .iter()
            .filter_map(|part| match part {
                rig::completion::message::UserContent::Text(text) => Some(text.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        ApiMessage::Assistant(turn) => turn
            .content
            .iter()
            .filter_map(|part| match part {
                rig::completion::message::AssistantContent::Text(text) => Some(text.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn user_message(id: &str, content: &str) -> (Option<String>, ApiMessage) {
    (Some(id.to_string()), ApiMessage::user(content.to_string()))
}

fn assistant_message(id: &str, content: &str) -> (Option<String>, ApiMessage) {
    (
        Some(id.to_string()),
        ApiMessage::assistant(content.to_string()),
    )
}

fn system_message(content: &str) -> (Option<String>, ApiMessage) {
    (None, ApiMessage::system(content.to_string()))
}

#[test]
fn token_budget_applies_safety_factor() {
    assert_eq!(compactor::token_budget(1000), 800);
}

#[test]
fn compress_keeps_system_and_under_limit_messages_unchanged() {
    let db = test_db();
    let messages = vec![system_message(&"s".repeat(400)), user_message("m1", "hi")];
    let result =
        compactor::compress_context(&db, "missing-session", messages, 10).expect("compress");
    assert_eq!(result.len(), 2);
    assert_eq!(text_of(&result[0]), "s".repeat(400));
    assert_eq!(text_of(&result[1]), "hi");
}

#[test]
fn compress_injects_summary_system_message_for_covered_block() {
    let db = test_db();
    db.create_session(&make_session("s1", "manual", "2026-01-01T00:00:00Z"))
        .expect("seed session");
    db.insert_summary(&SessionSummary {
        id: "sum1".to_string(),
        session_id: "s1".to_string(),
        message_start_id: "m1".to_string(),
        message_end_id: "m2".to_string(),
        summary: "short summary".to_string(),
        key_points: Some("- decision one\n- decision two".to_string()),
        original_token_count: 200,
        summary_token_count: 20,
        model_used: Some("model-x".to_string()),
        created_at: "2026-01-01T00:00:00Z".to_string(),
    })
    .expect("insert summary");

    let messages = vec![
        system_message("sys"),
        user_message("m1", &"a".repeat(400)),
        assistant_message("m2", &"b".repeat(400)),
        user_message("m3", "recent"),
    ];
    let result = compactor::compress_context(&db, "s1", messages, 40).expect("compress");
    assert_eq!(result.len(), 3);
    assert_eq!(text_of(&result[0]), "sys");
    assert_eq!(
        text_of(&result[1]),
        "[Previous conversation compressed]\nSummary: short summary\nKey points: - decision one\n- decision two"
    );
    assert_eq!(text_of(&result[2]), "recent");
}

#[test]
fn compress_drops_oldest_messages_without_summary() {
    let db = test_db();
    let messages = vec![
        system_message("sys"),
        user_message("m1", &"a".repeat(400)),
        assistant_message("m2", &"b".repeat(400)),
        user_message("m3", "recent"),
    ];
    let result = compactor::compress_context(&db, "s1", messages, 40).expect("compress");
    assert_eq!(result.len(), 2);
    assert_eq!(text_of(&result[0]), "sys");
    assert_eq!(text_of(&result[1]), "recent");
}

#[tokio::test]
async fn maybe_generate_summary_triggers_at_chunk_size_with_english_prompt() {
    let db = test_db();
    let session = make_session("s1", "manual", "2026-01-01T00:00:00Z");
    db.create_session(&session).expect("session");
    insert_message(&db, "s1", "m1", "user", "hello");
    insert_message(&db, "s1", "m2", "assistant", "answer");
    insert_message(&db, "s1", "m3", "user", "follow up");

    let prompts = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(RecordingProvider {
        model_id: "model-x".to_string(),
        prompts: prompts.clone(),
        responses: Mutex::new(vec!["chunk summary".to_string()]),
        fail: false,
    });
    let config = LifecycleConfig {
        auto_summarize_enabled: true,
        summarize_chunk_size: 3,
        ..LifecycleConfig::default()
    };
    let lifecycle = lifecycle_with(db, provider, config);

    let summary = summarizer::maybe_generate_summary(&lifecycle, "s1", "model-x", None)
        .await
        .expect("summary result")
        .expect("summary generated");
    assert_eq!(summary.summary, "chunk summary");
    assert_eq!(summary.message_start_id, "m1");
    assert_eq!(summary.message_end_id, "m3");
    assert_eq!(summary.model_used.as_deref(), Some("model-x"));

    let captured = prompts
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    assert_eq!(captured.len(), 1);
    assert!(captured[0].starts_with(
        "Summarize the key information, decisions, and conclusions from this conversation segment.\nBe concise but preserve important technical details.\n\n"
    ));
    assert!(captured[0].contains("hello"));
    assert!(!captured[0].contains("用户:"));

    let db = lifecycle.db.lock().await;
    let stored = db.get_session_summaries("s1").expect("summaries");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].summary, "chunk summary");
}

#[tokio::test]
async fn maybe_generate_summary_triggers_at_seventy_percent_of_context_window() {
    let db = test_db();
    let session = make_session("s1", "manual", "2026-01-01T00:00:00Z");
    db.create_session(&session).expect("session");
    insert_message(&db, "s1", "m1", "user", &"x".repeat(400));

    let prompts = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(RecordingProvider {
        model_id: "model-x".to_string(),
        prompts: prompts.clone(),
        responses: Mutex::new(vec!["aggressive summary".to_string()]),
        fail: false,
    });
    let config = LifecycleConfig {
        auto_summarize_enabled: true,
        summarize_chunk_size: 20,
        ..LifecycleConfig::default()
    };
    let lifecycle = lifecycle_with(db, provider, config);

    let generated = summarizer::maybe_generate_summary(&lifecycle, "s1", "model-x", Some(100))
        .await
        .expect("summary result");
    assert!(generated.is_some());
    assert_eq!(
        prompts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len(),
        1
    );

    let below = summarizer::maybe_generate_summary(&lifecycle, "s1", "model-x", Some(100_000))
        .await
        .expect("summary result");
    assert!(below.is_none());
}

#[tokio::test]
async fn maybe_generate_summary_respects_disabled_config() {
    let db = test_db();
    let session = make_session("s1", "manual", "2026-01-01T00:00:00Z");
    db.create_session(&session).expect("session");
    insert_message(&db, "s1", "m1", "user", &"x".repeat(400));
    insert_message(&db, "s1", "m2", "assistant", &"y".repeat(400));

    let prompts = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(RecordingProvider {
        model_id: "model-x".to_string(),
        prompts: prompts.clone(),
        responses: Mutex::new(vec!["never".to_string()]),
        fail: false,
    });
    let config = LifecycleConfig {
        auto_summarize_enabled: false,
        summarize_chunk_size: 1,
        ..LifecycleConfig::default()
    };
    let lifecycle = lifecycle_with(db, provider, config);

    let result = summarizer::maybe_generate_summary(&lifecycle, "s1", "model-x", Some(10))
        .await
        .expect("summary result");
    assert!(result.is_none());
    assert!(prompts
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_empty());
}

#[tokio::test]
async fn force_generate_summary_ignores_threshold() {
    let db = test_db();
    let session = make_session("s1", "manual", "2026-01-01T00:00:00Z");
    db.create_session(&session).expect("session");
    insert_message(&db, "s1", "m1", "user", "hello");
    insert_message(&db, "s1", "m2", "assistant", "answer");

    let prompts = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(RecordingProvider {
        model_id: "model-x".to_string(),
        prompts,
        responses: Mutex::new(vec!["forced summary".to_string()]),
        fail: false,
    });
    let lifecycle = lifecycle_with(db, provider, LifecycleConfig::default());

    let summary = summarizer::force_generate_summary(&lifecycle, "s1", "model-x")
        .await
        .expect("forced summary");
    assert_eq!(summary.summary, "forced summary");
}

#[tokio::test]
async fn maybe_generate_summary_generates_combined_summary_with_prior_chunk() {
    let db = test_db();
    let session = make_session("s1", "manual", "2026-01-01T00:00:00Z");
    db.create_session(&session).expect("session");
    insert_message(&db, "s1", "m1", "user", "one");
    insert_message(&db, "s1", "m2", "assistant", "two");
    insert_message(&db, "s1", "m3", "user", "three");
    insert_message(&db, "s1", "m4", "assistant", "four");
    db.insert_summary(&SessionSummary {
        id: "prior".to_string(),
        session_id: "s1".to_string(),
        message_start_id: "m1".to_string(),
        message_end_id: "m2".to_string(),
        summary: "first chunk".to_string(),
        key_points: None,
        original_token_count: 10,
        summary_token_count: 5,
        model_used: Some("model-x".to_string()),
        created_at: "2025-01-01T00:00:00Z".to_string(),
    })
    .expect("prior summary");

    let prompts = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(RecordingProvider {
        model_id: "model-x".to_string(),
        prompts: prompts.clone(),
        responses: Mutex::new(vec![
            "second chunk".to_string(),
            "combined summary".to_string(),
        ]),
        fail: false,
    });
    let config = LifecycleConfig {
        auto_summarize_enabled: true,
        summarize_chunk_size: 2,
        ..LifecycleConfig::default()
    };
    let lifecycle = lifecycle_with(db, provider, config);

    let generated = summarizer::maybe_generate_summary(&lifecycle, "s1", "model-x", None)
        .await
        .expect("summary result")
        .expect("chunk summary");
    assert_eq!(generated.summary, "second chunk");

    let captured = prompts
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    assert_eq!(captured.len(), 2);
    assert!(captured[1].starts_with(
        "Combine these segment summaries into a coherent overall session summary.\nFocus on the main topic, key decisions, and unresolved items.\n\n"
    ));
    assert!(captured[1].contains("second chunk"));

    let db = lifecycle.db.lock().await;
    let stored = db.get_session_summaries("s1").expect("summaries");
    assert!(stored
        .iter()
        .any(|summary| summary.summary == "combined summary"));
}

#[tokio::test]
async fn archive_check_archives_stale_sessions_and_skips_manual_empty() {
    let db = test_db();
    db.create_session(&make_session(
        "manual-empty",
        "manual",
        "2020-01-01T00:00:00Z",
    ))
    .expect("manual-empty");
    db.create_session(&make_session(
        "auto-empty",
        "auto_generated",
        "2020-01-01T00:00:00Z",
    ))
    .expect("auto-empty");
    db.create_session(&make_session(
        "manual-content",
        "manual",
        "2020-01-01T00:00:00Z",
    ))
    .expect("manual-content");
    insert_message(&db, "manual-content", "m1", "user", "hello");
    db.set_session_updated_at_for_test("manual-content", "2020-01-01T00:00:00Z")
        .expect("reset updated_at");
    db.create_session(&make_session(
        "recent",
        "auto_generated",
        "2999-01-01T00:00:00Z",
    ))
    .expect("recent");

    let prompts = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(RecordingProvider {
        model_id: "model-x".to_string(),
        prompts,
        responses: Mutex::new(vec!["final summary".to_string()]),
        fail: false,
    });
    let config = LifecycleConfig {
        auto_archive_enabled: true,
        archive_after_days: 30,
        ..LifecycleConfig::default()
    };
    let lifecycle = lifecycle_with(db, provider, config);

    archiver::run_archive_check(&lifecycle)
        .await
        .expect("archive check");

    let db = lifecycle.db.lock().await;
    assert!(
        !db.get_session("manual-empty")
            .expect("get")
            .expect("exists")
            .archived
    );
    assert!(
        db.get_session("auto-empty")
            .expect("get")
            .expect("exists")
            .archived
    );
    assert!(
        db.get_session("manual-content")
            .expect("get")
            .expect("exists")
            .archived
    );
    assert!(
        !db.get_session("recent")
            .expect("get")
            .expect("exists")
            .archived
    );

    let summaries = db
        .get_session_summaries("manual-content")
        .expect("summaries");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].summary, "final summary");
}

#[tokio::test]
async fn archive_check_continues_archiving_when_final_summary_fails() {
    let db = test_db();
    db.create_session(&make_session("stale", "manual", "2020-01-01T00:00:00Z"))
        .expect("stale");
    insert_message(&db, "stale", "m1", "user", "hello");
    db.set_session_updated_at_for_test("stale", "2020-01-01T00:00:00Z")
        .expect("reset updated_at");

    let provider = Arc::new(RecordingProvider {
        model_id: "model-x".to_string(),
        prompts: Arc::new(Mutex::new(Vec::new())),
        responses: Mutex::new(vec!["unused".to_string()]),
        fail: true,
    });
    let lifecycle = lifecycle_with(db, provider, LifecycleConfig::default());

    archiver::run_archive_check(&lifecycle)
        .await
        .expect("archive check");

    let db = lifecycle.db.lock().await;
    assert!(
        db.get_session("stale")
            .expect("get")
            .expect("exists")
            .archived
    );
}
