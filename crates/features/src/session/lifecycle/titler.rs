use crate::session::lifecycle::LifecycleManager;
use agent_core::error::Result;

pub async fn maybe_generate_title(
    lifecycle: &LifecycleManager,
    session_id: &str,
    model_id: &str,
) -> Result<()> {
    let cfg = lifecycle.config.lock().await;
    if !cfg.auto_title_enabled {
        return Ok(());
    }
    let actual_model = cfg
        .title_model
        .clone()
        .unwrap_or_else(|| model_id.to_string());
    drop(cfg);

    let db = lifecycle.db.lock().await;

    let sess = db
        .get_session(session_id)?
        .ok_or_else(|| agent_core::error::AppError::NotFound("Session gone".to_string()))?;

    if sess.title_source != "manual" {
        return Ok(());
    }

    let messages = db.get_messages(session_id)?;
    if messages.len() < 2 {
        return Ok(());
    }

    let title_is_default = sess.title == "新对话" || sess.title.is_empty();
    if !title_is_default {
        return Ok(());
    }

    let first_user = messages.iter().find(|m| m.role == "user");
    let first_assistant = messages.iter().find(|m| m.role == "assistant");

    let context = match (first_user, first_assistant) {
        (Some(u), Some(a)) => format!("用户：{}\n助手：{}", u.content, a.content),
        _ => return Ok(()),
    };

    drop(db);

    let prompt = format!(
        "根据以下对话，用用户的语言生成一个简洁的标题（不超过 8 个词）。\
         只返回标题本身，不要引号或解释。\n\n对话：\n{}",
        context
    );

    let provider = lifecycle.providers.lock().await;
    let p = provider.get(&actual_model)?;
    let title = p.prompt("", &prompt, Some(session_id)).await?;
    let title = title.trim().trim_matches('"').to_string();
    if !title.is_empty() {
        let db = lifecycle.db.lock().await;
        db.update_session_title_with_source(session_id, &title, "auto_generated")?;
    }

    Ok(())
}
