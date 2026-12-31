use chrono::Utc;
use uuid::Uuid;

use crate::session::lifecycle::LifecycleManager;
use agent_core::db::models::{Message, SessionSummary};
use agent_core::error::{AppError, Result};

pub const SUMMARIZER_CHUNK_SIZE: usize = 20;
pub const TOKEN_TRIGGER_RATIO: f64 = 0.7;

const CHUNK_PROMPT_PREFIX: &str = "Summarize the key information, decisions, and conclusions from this conversation segment.\nBe concise but preserve important technical details.\n\n";
const COMBINED_PROMPT_PREFIX: &str = "Combine these segment summaries into a coherent overall session summary.\nFocus on the main topic, key decisions, and unresolved items.\n\n";

fn role_label(role: &str) -> &str {
    if role == "user" {
        "User"
    } else {
        "Assistant"
    }
}

fn format_segment(messages: &[&Message]) -> String {
    messages
        .iter()
        .map(|m| format!("{}: {}", role_label(&m.role), m.content))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn total_message_tokens(messages: &[Message]) -> usize {
    messages
        .iter()
        .map(|m| agent_engine::fast_loop::estimate_tokens(&m.content))
        .sum()
}

async fn call_provider(
    lifecycle: &LifecycleManager,
    actual_model: &str,
    prompt: &str,
    session_id: &str,
) -> Result<String> {
    let providers = lifecycle.providers.lock().await;
    let provider = providers.get(actual_model)?;
    let text = provider.prompt("", prompt, Some(session_id)).await?;
    Ok(text.trim().to_string())
}

fn build_summary(
    session_id: &str,
    first_id: &str,
    last_id: &str,
    text: String,
    original_tokens: i32,
    model: &str,
) -> SessionSummary {
    let summary_tokens = agent_engine::fast_loop::estimate_tokens(&text) as i32;
    SessionSummary {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.to_string(),
        message_start_id: first_id.to_string(),
        message_end_id: last_id.to_string(),
        summary: text,
        key_points: None,
        original_token_count: original_tokens,
        summary_token_count: summary_tokens,
        model_used: Some(model.to_string()),
        created_at: Utc::now().to_rfc3339(),
    }
}

async fn generate_chunk(
    lifecycle: &LifecycleManager,
    session_id: &str,
    model_id: &str,
    forced: bool,
    context_window: Option<usize>,
) -> Result<Option<SessionSummary>> {
    let (chunk_size, actual_model) = {
        let cfg = lifecycle.config.lock().await;
        if !forced && !cfg.auto_summarize_enabled {
            return Ok(None);
        }
        (
            cfg.summarize_chunk_size.max(1),
            cfg.summarize_model
                .clone()
                .unwrap_or_else(|| model_id.to_string()),
        )
    };

    let (messages, last_summarized) = {
        let db = lifecycle.db.lock().await;
        let last = db.get_latest_summary_end_id(session_id)?;
        let messages = db.get_messages(session_id)?;
        (messages, last)
    };

    let start_idx = last_summarized
        .as_ref()
        .and_then(|end_id| messages.iter().position(|m| m.id == *end_id).map(|i| i + 1))
        .unwrap_or(0);

    let unsummarized: Vec<&Message> = messages[start_idx..]
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .collect();

    if unsummarized.is_empty() {
        if forced {
            return Err(AppError::InvalidInput(
                "no messages to summarize".to_string(),
            ));
        }
        return Ok(None);
    }

    if !forced {
        let token_trigger = context_window
            .map(|window| {
                total_message_tokens(&messages) as f64 >= window as f64 * TOKEN_TRIGGER_RATIO
            })
            .unwrap_or(false);
        if unsummarized.len() < chunk_size && !token_trigger {
            return Ok(None);
        }
    }

    let take = unsummarized.len().min(SUMMARIZER_CHUNK_SIZE);
    let to_summarize = &unsummarized[..take];
    let Some(first) = to_summarize.first() else {
        return Ok(None);
    };
    let Some(last) = to_summarize.last() else {
        return Ok(None);
    };
    let first_id = first.id.clone();
    let last_id = last.id.clone();

    let original_tokens: i32 = to_summarize
        .iter()
        .map(|m| agent_engine::fast_loop::estimate_tokens(&m.content) as i32)
        .sum();

    let prompt = format!("{}{}", CHUNK_PROMPT_PREFIX, format_segment(to_summarize));
    let summary_text = call_provider(lifecycle, &actual_model, &prompt, session_id).await?;

    let chunk_summary = build_summary(
        session_id,
        &first_id,
        &last_id,
        summary_text,
        original_tokens,
        &actual_model,
    );

    let stored_summaries = {
        let db = lifecycle.db.lock().await;
        db.insert_summary(&chunk_summary)?;
        db.get_session_summaries(session_id)?
    };

    if stored_summaries.len() > 1 {
        let combined_text = stored_summaries
            .iter()
            .map(|summary| summary.summary.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let combined_prompt = format!("{}{}", COMBINED_PROMPT_PREFIX, combined_text);
        let merged_text =
            call_provider(lifecycle, &actual_model, &combined_prompt, session_id).await?;
        if let (Some(first_summary), Some(last_summary)) =
            (stored_summaries.first(), stored_summaries.last())
        {
            let combined_tokens: i32 = stored_summaries
                .iter()
                .map(|summary| summary.original_token_count)
                .sum();
            let combined = build_summary(
                session_id,
                &first_summary.message_start_id,
                &last_summary.message_end_id,
                merged_text,
                combined_tokens,
                &actual_model,
            );
            let db = lifecycle.db.lock().await;
            db.insert_summary(&combined)?;
        }
    }

    Ok(Some(chunk_summary))
}

pub async fn maybe_generate_summary(
    lifecycle: &LifecycleManager,
    session_id: &str,
    model_id: &str,
    context_window: Option<usize>,
) -> Result<Option<SessionSummary>> {
    generate_chunk(lifecycle, session_id, model_id, false, context_window).await
}

pub async fn force_generate_summary(
    lifecycle: &LifecycleManager,
    session_id: &str,
    model_id: &str,
) -> Result<SessionSummary> {
    generate_chunk(lifecycle, session_id, model_id, true, None)
        .await?
        .ok_or_else(|| AppError::InvalidInput("no messages to summarize".to_string()))
}
