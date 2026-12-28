use chrono::Utc;
use uuid::Uuid;

use crate::session::lifecycle::LifecycleManager;
use agent_core::db::models::SessionSummary;
use agent_core::error::Result;

pub async fn maybe_generate_summary(
    lifecycle: &LifecycleManager,
    session_id: &str,
    model_id: &str,
) -> Result<()> {
    let cfg = lifecycle.config.lock().await;
    if !cfg.auto_summarize_enabled {
        return Ok(());
    }
    let chunk_size = cfg.summarize_chunk_size;
    let actual_model = cfg
        .summarize_model
        .clone()
        .unwrap_or_else(|| model_id.to_string());
    drop(cfg);

    let db = lifecycle.db.lock().await;

    let last_summarized = db.get_latest_summary_end_id(session_id)?;
    let messages = db.get_messages(session_id)?;

    let start_idx = last_summarized
        .as_ref()
        .and_then(|end_id| messages.iter().position(|m| m.id == *end_id).map(|i| i + 1))
        .unwrap_or(0);

    let unsummarized: Vec<&agent_core::db::models::Message> = messages[start_idx..]
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .collect();

    if unsummarized.len() < chunk_size && messages.len() < 50 {
        return Ok(());
    }

    let to_summarize = if unsummarized.len() <= chunk_size {
        if messages.len() >= 50 {
            &unsummarized[..]
        } else {
            return Ok(());
        }
    } else {
        &unsummarized[..chunk_size]
    };

    if to_summarize.is_empty() {
        return Ok(());
    }

    let first_id = to_summarize.first().unwrap().id.clone();
    let last_id = to_summarize.last().unwrap().id.clone();

    let conversation_text: String = to_summarize
        .iter()
        .map(|m| {
            format!(
                "{}: {}",
                if m.role == "user" { "用户" } else { "助手" },
                m.content
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    let original_tokens: i32 = to_summarize
        .iter()
        .map(|m| agent_engine::fast_loop::estimate_tokens(&m.content) as i32)
        .sum();

    drop(db);

    let prompt = format!(
        "总结这段对话中的关键信息、决策与结论。保持简洁，但保留重要的技术细节。使用与对话相同的语言。\n\n{}",
        conversation_text
    );

    let provider = lifecycle.providers.lock().await;
    let p = provider.get(&actual_model)?;
    let summary_text = p.prompt("", &prompt, Some(session_id)).await?;
    let summary_text = summary_text.trim().to_string();
    let summary_tokens = agent_engine::fast_loop::estimate_tokens(&summary_text) as i32;

    let summary = SessionSummary {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.to_string(),
        message_start_id: first_id,
        message_end_id: last_id,
        summary: summary_text,
        key_points: None,
        original_token_count: original_tokens,
        summary_token_count: summary_tokens,
        model_used: Some(actual_model),
        created_at: Utc::now().to_rfc3339(),
    };

    let db = lifecycle.db.lock().await;
    db.insert_summary(&summary)?;

    Ok(())
}
