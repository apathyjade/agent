use crate::session::lifecycle::summarizer;
use crate::session::lifecycle::LifecycleManager;
use agent_core::error::Result;

pub async fn run_archive_check(lifecycle: &LifecycleManager) -> Result<()> {
    let (enabled, days) = {
        let cfg = lifecycle.config.lock().await;
        (cfg.auto_archive_enabled, cfg.archive_after_days)
    };
    if !enabled {
        return Ok(());
    }

    let archivable = {
        let db = lifecycle.db.lock().await;
        db.list_archivable_sessions(days)?
    };

    for session_id in archivable {
        let (session, messages) = {
            let db = lifecycle.db.lock().await;
            let session = db.get_session(&session_id)?;
            let messages = db.get_messages(&session_id)?;
            (session, messages)
        };
        let Some(session) = session else {
            continue;
        };
        if session.title_source == "manual" && messages.is_empty() {
            continue;
        }

        let has_conversation = messages
            .iter()
            .any(|message| message.role == "user" || message.role == "assistant");
        if has_conversation {
            if let Err(error) =
                summarizer::force_generate_summary(lifecycle, &session_id, &session.model_id).await
            {
                log::warn!("failed to generate final summary for session {session_id}: {error}");
            }
        }

        let db = lifecycle.db.lock().await;
        db.set_session_archived(&session_id, true)?;
    }

    Ok(())
}
