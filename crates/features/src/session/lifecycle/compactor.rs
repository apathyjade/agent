use agent_core::db::models::SessionSummary;
use agent_core::db::repository::Database;
use agent_core::error::Result;
use rig::completion::message::{AssistantContent, UserContent};
use rig::completion::Message as ApiMessage;

pub const SAFETY_FACTOR: f64 = 0.8;

pub fn token_budget(context_window: usize) -> usize {
    (context_window as f64 * SAFETY_FACTOR) as usize
}

fn message_text(msg: &ApiMessage) -> String {
    match msg {
        ApiMessage::System { content } => content.clone(),
        ApiMessage::User { content } => content
            .iter()
            .filter_map(|c| match c {
                UserContent::Text(t) => Some(t.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        ApiMessage::Assistant(turn) => turn
            .content
            .iter()
            .filter_map(|c| match c {
                AssistantContent::Text(t) => Some(t.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn message_tokens(msg: &ApiMessage) -> usize {
    agent_engine::fast_loop::estimate_tokens(&message_text(msg))
}

fn is_system(msg: &ApiMessage) -> bool {
    matches!(msg, ApiMessage::System { .. })
}

pub fn summary_message(summary: &SessionSummary) -> ApiMessage {
    let key_points = summary.key_points.as_deref().unwrap_or("");
    ApiMessage::system(format!(
        "[Previous conversation compressed]\nSummary: {}\nKey points: {}",
        summary.summary, key_points
    ))
}

#[derive(Clone)]
enum Entry {
    Message { id: Option<String>, msg: ApiMessage },
    Injected(ApiMessage),
}

fn entry_tokens(entry: &Entry) -> usize {
    match entry {
        Entry::Message { msg, .. } if !is_system(msg) => message_tokens(msg),
        Entry::Injected(msg) => message_tokens(msg),
        _ => 0,
    }
}

fn is_conversation(entry: &Entry) -> bool {
    match entry {
        Entry::Message { msg, .. } => !is_system(msg),
        Entry::Injected(_) => false,
    }
}

pub fn compress_context(
    db: &Database,
    session_id: &str,
    messages: Vec<(Option<String>, ApiMessage)>,
    max_tokens: usize,
) -> Result<Vec<ApiMessage>> {
    if messages.is_empty() {
        return Ok(Vec::new());
    }

    let mut entries: Vec<Entry> = messages
        .into_iter()
        .map(|(id, msg)| Entry::Message { id, msg })
        .collect();

    let mut total_tokens: usize = entries.iter().map(entry_tokens).sum();

    if total_tokens <= max_tokens {
        return Ok(entries
            .into_iter()
            .map(|entry| match entry {
                Entry::Message { msg, .. } => msg,
                Entry::Injected(msg) => msg,
            })
            .collect());
    }

    let summaries = db.get_session_summaries(session_id).unwrap_or_default();

    while total_tokens > max_tokens {
        let Some(first_idx) = entries.iter().position(is_conversation) else {
            break;
        };

        let covered = match &entries[first_idx] {
            Entry::Message {
                id: Some(first_id), ..
            } => summaries
                .iter()
                .find(|summary| summary.message_start_id == *first_id)
                .and_then(|summary| {
                    entries
                        .iter()
                        .enumerate()
                        .skip(first_idx + 1)
                        .find_map(|(idx, entry)| match entry {
                            Entry::Message { id: Some(id), .. }
                                if *id == summary.message_end_id =>
                            {
                                Some((idx, summary))
                            }
                            _ => None,
                        })
                }),
            _ => None,
        };

        if let Some((end_idx, summary)) = covered {
            let injected = summary_message(summary);
            let injected_tokens = message_tokens(&injected);
            let mut removed_tokens: usize = entry_tokens(&entries[first_idx]);
            let mut rebuilt: Vec<Entry> = Vec::with_capacity(entries.len());
            for (idx, entry) in entries.into_iter().enumerate() {
                if idx == first_idx {
                    rebuilt.push(Entry::Injected(injected.clone()));
                } else if idx > first_idx && idx <= end_idx && is_conversation(&entry) {
                    removed_tokens += entry_tokens(&entry);
                } else {
                    if idx >= first_idx && idx <= end_idx {
                        removed_tokens += entry_tokens(&entry);
                    }
                    rebuilt.push(entry);
                }
            }
            entries = rebuilt;
            total_tokens = total_tokens.saturating_sub(removed_tokens) + injected_tokens;
        } else {
            let removed = entries.remove(first_idx);
            total_tokens = total_tokens.saturating_sub(entry_tokens(&removed));
        }
    }

    Ok(entries
        .into_iter()
        .map(|entry| match entry {
            Entry::Message { msg, .. } => msg,
            Entry::Injected(msg) => msg,
        })
        .collect())
}
