use super::*;

pub(crate) struct PreparedTurn {
    pub session: DbSession,
    pub tools_enabled: bool,
    pub allowed_tools: Option<Vec<String>>,
    pub workspace: Option<std::path::PathBuf>,
    pub model_id: String,
    pub temperature: Option<f64>,
    pub fast_messages: Vec<Message>,
    pub user_content: String,
    pub turn_id: String,
    pub prompt_catalog: Arc<agent_core::prompts::PromptCatalog>,
}

pub(crate) fn log_turn(
    state: &AppState,
    turn_id: Option<&str>,
    stage: &str,
    level: &str,
    title: &str,
    summary: impl Into<String>,
    detail: Option<serde_json::Value>,
) {
    if let Some(turn_id) = turn_id {
        let summary = summary.into();
        state
            .turn_logs
            .push(turn_id, stage, level, title, &summary, detail);
    }
}

pub(crate) fn clip_text(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push_str("…(truncated)");
    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn prepare_turn(
    state: &AppState,
    session_id: &str,
    content: &str,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    turn_id: Option<&str>,
    emit_log: bool,
) -> Result<PreparedTurn> {
    let existing_user_message = turn_id.and_then(|id| state.turn_logs.user_message_for_turn(id));
    let inputs =
        load_turn_inputs(state, session_id, content, existing_user_message.as_deref()).await?;
    prepare_turn_with_inputs(
        state,
        inputs,
        content,
        tools_enabled,
        active_persona_id,
        turn_id,
        emit_log,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn prepare_turn_with_inputs(
    state: &AppState,
    inputs: TurnInputs,
    content: &str,
    tools_enabled: Option<bool>,
    active_persona_id: Option<String>,
    turn_id: Option<&str>,
    emit_log: bool,
) -> Result<PreparedTurn> {
    let session_id = inputs.session.id.clone();
    let session_id = session_id.as_str();
    let turn_id = state
        .turn_logs
        .begin(session_id, turn_id, content, emit_log);

    let is_subagent = inputs.session.kind == "subagent";
    let prompt_catalog = state.prompt_catalog();
    let agent_catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));
    let session_system_prompt =
        resolve_system_prompt(agent_catalog.as_deref(), &prompt_catalog, &inputs.session);

    let subagent_setup = if is_subagent {
        Some(resolve_subagent_setup(
            agent_catalog.as_deref(),
            &inputs.session,
        )?)
    } else {
        None
    };
    let subagent_model = subagent_setup
        .as_ref()
        .and_then(|setup| setup.model_id.as_deref());
    let brief_source = subagent_setup.as_ref().map(|setup| setup.brief_source);

    let workspace = resolve_workspace(state, &inputs.session).await;
    let project_path = workspace.as_ref().and_then(|path| path.to_str());
    let rendered_skills = match subagent_setup.as_ref().map(|setup| setup.skills.as_slice()) {
        Some(skills) if !skills.is_empty() => {
            let rendered = crate::skills::render_skill_appendix(state, skills, project_path).await;
            (!rendered.trim().is_empty()).then_some(rendered)
        }
        _ => None,
    };
    let session_system_prompt =
        append_skill_appendix(&session_system_prompt, rendered_skills.as_deref());

    let persona = if is_subagent {
        PersonaContext::default()
    } else {
        resolve_persona_context(state, &inputs.session, content, active_persona_id).await
    };
    state.turn_logs.set_path(&turn_id, "fast");
    let route_summary = if is_subagent {
        format!(
            "子代理执行（{}）",
            inputs.session.agent_id.as_deref().unwrap_or("unknown")
        )
    } else {
        "直接回答".to_string()
    };
    log_turn(
        state,
        Some(&turn_id),
        "route",
        "info",
        "选择执行路径",
        route_summary,
        Some(serde_json::json!({
            "path": "fast",
            "agent_id": inputs.session.agent_id.clone(),
            "brief_source": brief_source,
            "max_iterations": subagent_setup.as_ref().and_then(|setup| setup.max_iterations),
        })),
    );
    let (model_id, skipped_models) = resolve_turn_model(
        state,
        &inputs.session,
        subagent_model,
        persona.model_provider.as_deref(),
        persona.model_name.as_deref(),
    )
    .await;
    report_skipped_models(state, &skipped_models);

    let allowed_tools = resolve_allowed_tools(&inputs.session, agent_catalog.as_deref());
    state
        .turn_logs
        .set_meta(&turn_id, Some(&model_id), persona.name.as_deref());
    log_turn(
        state,
        Some(&turn_id),
        "prepare",
        "info",
        "准备上下文",
        format!(
            "模型「{}」· 上下文 {} 条消息 · 工具{}",
            model_id,
            inputs.messages.len(),
            if tools_enabled.unwrap_or(true) {
                "已开启"
            } else {
                "已关闭"
            }
        ),
        Some(serde_json::json!({
            "model_id": model_id,
            "persona": persona.model_name,
            "history_count": inputs.messages.len(),
            "tools_enabled": tools_enabled.unwrap_or(true),
            "allowed_tools": allowed_tools,
        })),
    );
    let task_mode = TaskMode::parse(&inputs.session.task_mode).unwrap_or_default();
    let task_protocol = tools_enabled
        .unwrap_or(true)
        .then(|| crate::task_protocol::task_protocol_text(&prompt_catalog, task_mode));
    let memory_prompt = load_memory_prompt(state, content, workspace.as_deref()).await;
    let scaffold = fast_reasoning_scaffold(&prompt_catalog, content);
    let fast_messages = assemble_fast_messages_with_ids(
        &session_system_prompt,
        persona.block.as_deref(),
        task_protocol.as_deref(),
        scaffold.as_deref(),
        memory_prompt.as_deref(),
        &inputs.messages,
    );
    let fast_messages =
        compress_context_if_needed(state, session_id, &model_id, fast_messages).await?;

    Ok(PreparedTurn {
        session: inputs.session,
        tools_enabled: tools_enabled.unwrap_or(true),
        allowed_tools,
        workspace,
        model_id,
        temperature: persona.temperature,
        fast_messages,
        user_content: content.to_string(),
        turn_id,
        prompt_catalog,
    })
}

pub(crate) struct TurnInputs {
    pub session: DbSession,
    pub messages: Vec<DbMessage>,
}

pub(crate) async fn load_turn_inputs(
    state: &AppState,
    session_id: &str,
    content: &str,
    existing_user_message_id: Option<&str>,
) -> Result<TurnInputs> {
    let db = state.db.lock().await;

    let session = db
        .get_session(session_id)?
        .ok_or_else(|| AppError::NotFound("Session not found".to_string()))?;

    if session.archived {
        return Err(AppError::InvalidInput(
            "session is archived and read-only".to_string(),
        ));
    }

    let existing = existing_user_message_id.and_then(|id| {
        db.get_messages(session_id)
            .ok()
            .and_then(|messages| messages.into_iter().find(|message| message.id == id))
    });
    if existing.is_none() {
        let row = user_row(session_id, content);
        db.insert_message(&row)?;
    }

    let messages = db.get_messages(session_id)?;

    Ok(TurnInputs { session, messages })
}

pub(crate) fn resolve_system_prompt(
    agents: Option<&AgentCatalog>,
    catalog: &agent_core::prompts::PromptCatalog,
    session: &DbSession,
) -> String {
    if session.kind == "subagent" {
        let agent_system = session.agent_id.as_deref().and_then(|agent_id| {
            agents.and_then(|agents| agents.get(agent_id).map(|agent| agent.def.system.clone()))
        });
        if let Some(system) = agent_system.filter(|system| !system.trim().is_empty()) {
            return system;
        }
    }
    session
        .system_prompt
        .as_ref()
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| {
            catalog
                .get(agent_core::prompts::ids::SESSION_DEFAULT)
                .to_string()
        })
}

#[derive(Default)]
pub(crate) struct PersonaContext {
    pub block: Option<String>,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    pub temperature: Option<f64>,
    pub name: Option<String>,
}

pub(crate) async fn resolve_persona_context(
    state: &AppState,
    session: &DbSession,
    content: &str,
    active_persona_id: Option<String>,
) -> PersonaContext {
    let effective_persona_id = active_persona_id.or_else(|| session.persona_id.clone());
    let project_dir = state
        .paths
        .resource_dir
        .parent()
        .map(|pp| pp.to_string_lossy().to_string());
    let active_persona = state
        .persona
        .resolve(
            content,
            project_dir.as_deref(),
            effective_persona_id.as_deref(),
        )
        .await;
    let info = persona_info(&active_persona);
    PersonaContext {
        block: persona_block(&active_persona),
        model_provider: info
            .map(|persona| persona.model_provider.trim().to_string())
            .filter(|provider| !provider.is_empty()),
        model_name: persona_model_name(&active_persona),
        temperature: info.map(|persona| persona.temperature),
        name: info.map(|persona| persona.name.clone()),
    }
}

pub(crate) struct SubagentSetup {
    pub(crate) model_id: Option<String>,
    pub(crate) max_iterations: Option<usize>,
    pub(crate) skills: Vec<String>,
    pub(crate) brief_source: &'static str,
}

pub(crate) fn resolve_subagent_setup(
    catalog: Option<&AgentCatalog>,
    session: &DbSession,
) -> Result<SubagentSetup> {
    let catalog =
        catalog.ok_or_else(|| AppError::Execution("agent catalog is unavailable".to_string()))?;
    let agent_id = session
        .agent_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::Execution("subagent session has no agent_id".to_string()))?;
    let def: AgentDef = catalog
        .get(agent_id)
        .map(|agent| agent.def.clone())
        .ok_or_else(|| AppError::Execution(format!("unknown subagent '{agent_id}'")))?;

    let brief = session.subagent_brief.as_deref().and_then(|raw| {
        match serde_json::from_str::<SubagentBrief>(raw) {
            Ok(brief) => Some(brief),
            Err(error) => {
                log::warn!(
                    "subagent brief of session '{}' is unreadable: {error}",
                    session.id
                );
                None
            }
        }
    });
    let brief_source = match brief.as_ref().map(|brief| brief.goal.trim()) {
        Some(goal) if !goal.is_empty() => "brief",
        _ => "prompt_fallback",
    };
    Ok(SubagentSetup {
        model_id: def.model.as_ref().map(|model| model.model.clone()),
        max_iterations: def.steps,
        skills: def.skills.unwrap_or_default(),
        brief_source,
    })
}

pub(crate) fn append_skill_appendix(system_prompt: &str, appendix: Option<&str>) -> String {
    match appendix {
        Some(appendix) => format!("{system_prompt}\n\n{appendix}"),
        None => system_prompt.to_string(),
    }
}

pub(crate) async fn resolve_turn_model(
    state: &AppState,
    session: &DbSession,
    model_override: Option<&str>,
    persona_provider: Option<&str>,
    persona_model: Option<&str>,
) -> (String, Vec<String>) {
    let config = state.config.lock().await;
    let available: Vec<crate::config::ModelRef> = config
        .providers
        .iter()
        .flat_map(|provider| {
            provider
                .models
                .iter()
                .map(move |model| crate::config::ModelRef {
                    provider: provider.id.clone(),
                    model_id: model.id.clone(),
                })
        })
        .collect();

    let default_ref = config.default_model.clone();

    let mut skipped: Vec<String> = Vec::new();
    for raw in [
        model_override,
        persona_model,
        Some(session.model_id.as_str()),
    ]
    .into_iter()
    .flatten()
    {
        let raw = raw.trim();
        if raw.is_empty()
            || available.iter().any(|reference| reference.model_id == raw)
            || skipped.iter().any(|seen| seen == raw)
        {
            continue;
        }
        skipped.push(raw.to_string());
    }
    let selected = select_turn_model_ref(
        &available,
        model_override,
        persona_provider,
        persona_model,
        session,
        default_ref.as_ref(),
    );

    let target = match &selected {
        Some(reference) => config
            .get_provider(&reference.provider)
            .map(|provider| build_model_config(provider, &reference.model_id)),
        None => None,
    };
    let (provider, model_id) = match selected {
        Some(reference) => (reference.provider, reference.model_id),
        None => (session.provider.clone(), session.model_id.clone()),
    };
    drop(config);

    if let Some(target) = target {
        let mut registry = state.providers.lock().await;
        if let Err(error) = registry.get_or_build(&target) {
            log::warn!("failed to build provider for {provider}/{model_id}: {error}");
        }
    }

    (model_id, skipped)
}

pub(crate) fn select_turn_model_ref(
    available: &[crate::config::ModelRef],
    model_override: Option<&str>,
    persona_provider: Option<&str>,
    persona_model: Option<&str>,
    session: &DbSession,
    default: Option<&crate::config::ModelRef>,
) -> Option<crate::config::ModelRef> {
    let infer = |model_id: Option<&str>, prefer: &str| -> Option<crate::config::ModelRef> {
        let model_id = model_id?.trim();
        if model_id.is_empty() {
            return None;
        }
        if let Some(hit) = available
            .iter()
            .find(|reference| reference.model_id == model_id && reference.provider == prefer)
        {
            return Some(hit.clone());
        }
        available
            .iter()
            .find(|reference| reference.model_id == model_id)
            .cloned()
    };

    let override_ref = infer(model_override, &session.provider);
    let persona_prefer = persona_provider
        .map(str::trim)
        .filter(|provider| !provider.is_empty())
        .unwrap_or(session.provider.as_str());
    let persona_ref = infer(persona_model, persona_prefer);
    let session_ref = infer(Some(session.model_id.as_str()), &session.provider);
    let default_ref = default.filter(|reference| available.contains(reference));
    resolve_model_ref(
        override_ref.as_ref(),
        persona_ref.as_ref(),
        session_ref.as_ref(),
        default_ref,
    )
    .or_else(|| available.first().cloned())
}

pub(crate) fn report_skipped_models(state: &AppState, skipped_models: &[String]) {
    for skipped in skipped_models {
        log::warn!(
            "model '{}' is not registered; falling back to the next candidate",
            skipped
        );
        emit_execution_log(
            &Ui::from_state(state),
            "warn",
            "model",
            format!("模型 {} 不可用，已回退", skipped),
        );
    }
}

pub(crate) async fn resolve_workspace(
    state: &AppState,
    session: &DbSession,
) -> Option<std::path::PathBuf> {
    if let Some(worktree) = session.worktree_path.as_deref() {
        let path = std::path::PathBuf::from(worktree);
        if path.is_dir() {
            return Some(path);
        }
    }

    if let Some(project_id) = session.project_id.as_deref() {
        let project = state.db.lock().await.get_project(project_id).ok().flatten();
        if let Some(project) = project {
            let path = std::path::PathBuf::from(project.path.trim());
            if path.is_dir() {
                return Some(path);
            }
            log::warn!(
                "project '{}' path '{}' is not a directory; trying other workspace sources",
                project_id,
                project.path
            );
        }
    }

    let candidate = state
        .db
        .lock()
        .await
        .get_setting("default_workspace")
        .ok()
        .flatten();

    let Some(candidate) = candidate.filter(|p| !p.trim().is_empty()) else {
        return Some(crate::config::fallback_workspace_dir(&state.paths));
    };
    let path = std::path::PathBuf::from(candidate.trim());
    if path.is_dir() {
        Some(path)
    } else {
        log::warn!(
            "workspace '{}' is not a directory; using fallback workspace",
            path.display()
        );
        Some(crate::config::fallback_workspace_dir(&state.paths))
    }
}

pub(crate) fn session_enabled_tools(session: &DbSession) -> Option<Vec<String>> {
    session.config.as_ref().and_then(|c| {
        serde_json::from_str::<serde_json::Value>(c)
            .ok()
            .and_then(|v| v.get("enabled_tools").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
    })
}

pub(crate) fn intersect_ceiling(
    ceiling: Option<Vec<String>>,
    allowed: &[String],
) -> Option<Vec<String>> {
    match ceiling {
        Some(list) => {
            let allowed: std::collections::HashSet<String> = allowed
                .iter()
                .map(|tool| tool.to_ascii_lowercase())
                .collect();
            Some(
                list.into_iter()
                    .filter(|tool| allowed.contains(&tool.to_ascii_lowercase()))
                    .collect(),
            )
        }
        None => Some(allowed.to_vec()),
    }
}

pub(crate) fn resolve_allowed_tools(
    session: &DbSession,
    catalog: Option<&AgentCatalog>,
) -> Option<Vec<String>> {
    let ceiling = session_enabled_tools(session);

    if session.kind == "subagent" {
        if let Some(agent) = session
            .agent_id
            .as_deref()
            .and_then(|id| catalog.and_then(|catalog| catalog.get(id)))
        {
            if let Some(tools) = agent.def.tools.clone() {
                return intersect_ceiling(ceiling, &tools);
            }
        }
    }

    ceiling
}

pub(crate) fn subagent_turn_budget(
    per_segment_turns: usize,
    session: &DbSession,
    catalog: Option<&AgentCatalog>,
) -> usize {
    let cap = session
        .agent_id
        .as_deref()
        .and_then(|id| catalog.and_then(|catalog| catalog.get(id)))
        .and_then(|agent| agent.def.steps);
    match cap {
        Some(cap) => per_segment_turns.min(cap.max(1)),
        None => per_segment_turns,
    }
}

pub(crate) async fn load_memory_prompt(
    state: &AppState,
    content: &str,
    workspace: Option<&std::path::Path>,
) -> Option<String> {
    let cfg = {
        let guard = state.config.lock().await;
        guard.memory.clone()
    };
    match tokio::time::timeout(
        std::time::Duration::from_secs(crate::memory::MEMORY_RECALL_TIMEOUT_SECS),
        state
            .memory
            .recall(&cfg, content, MEMORY_PROMPT_LIMIT as usize, workspace),
    )
    .await
    {
        Ok(Ok(Some(text))) => Some(agent_features::memory::wrap_context_prompt(&text)),
        Ok(Ok(None)) => None,
        Ok(Err(error)) => {
            log::warn!("memory recall failed: {error}");
            None
        }
        Err(_) => {
            log::warn!("memory recall timed out");
            None
        }
    }
}

pub(crate) const FAST_SCAFFOLD_MIN_CHARS: usize = 800;

pub(crate) fn fast_reasoning_scaffold(
    catalog: &agent_core::prompts::PromptCatalog,
    content: &str,
) -> Option<String> {
    if content.chars().count() < FAST_SCAFFOLD_MIN_CHARS {
        return None;
    }
    Some(
        catalog
            .get(agent_core::prompts::ids::SESSION_SCAFFOLD)
            .to_string(),
    )
}

pub(crate) async fn context_window_for_model(state: &AppState, model_id: &str) -> Option<usize> {
    state
        .config
        .lock()
        .await
        .providers
        .iter()
        .flat_map(|provider| provider.models.iter())
        .find(|model| model.id == model_id)
        .and_then(|model| model.context_window)
        .map(|value| value as usize)
}

pub(crate) fn assemble_fast_messages_with_ids(
    system_prompt: &str,
    persona: Option<&str>,
    task_protocol: Option<&str>,
    scaffold: Option<&str>,
    memory: Option<&str>,
    messages: &[DbMessage],
) -> Vec<(Option<String>, Message)> {
    let mut fast_messages: Vec<(Option<String>, Message)> = Vec::new();
    fast_messages.push((None, Message::system(system_prompt.to_string())));
    if let Some(persona) = persona {
        fast_messages.push((None, Message::system(persona.to_string())));
    }
    if let Some(protocol) = task_protocol {
        fast_messages.push((None, Message::system(protocol.to_string())));
    }
    if let Some(scaffold) = scaffold {
        fast_messages.push((None, Message::system(scaffold.to_string())));
    }
    if let Some(memory) = memory {
        fast_messages.push((None, Message::system(memory.to_string())));
    }
    fast_messages.extend(history_messages_with_ids(messages));
    fast_messages
}

#[cfg(test)]
pub(crate) fn assemble_fast_messages(
    system_prompt: &str,
    persona: Option<&str>,
    task_protocol: Option<&str>,
    scaffold: Option<&str>,
    memory: Option<&str>,
    messages: &[DbMessage],
) -> Vec<Message> {
    assemble_fast_messages_with_ids(
        system_prompt,
        persona,
        task_protocol,
        scaffold,
        memory,
        messages,
    )
    .into_iter()
    .map(|(_, message)| message)
    .collect()
}

pub(crate) async fn compress_context_if_needed(
    state: &AppState,
    session_id: &str,
    model_id: &str,
    fast_messages: Vec<(Option<String>, Message)>,
) -> Result<Vec<Message>> {
    let context_window = context_window_for_model(state, model_id).await;

    let Some(ctx) = context_window else {
        return Ok(fast_messages
            .into_iter()
            .map(|(_, message)| message)
            .collect());
    };

    let budget = agent_features::session::lifecycle::compactor::token_budget(ctx);
    let db = state.db.lock().await;
    agent_features::session::lifecycle::compactor::compress_context(
        &db,
        session_id,
        fast_messages,
        budget,
    )
}

pub(crate) fn resolve_model_ref(
    model_override: Option<&crate::config::ModelRef>,
    persona: Option<&crate::config::ModelRef>,
    session: Option<&crate::config::ModelRef>,
    default: Option<&crate::config::ModelRef>,
) -> Option<crate::config::ModelRef> {
    model_override.or(persona).or(session).or(default).cloned()
}

pub(crate) fn build_model_config(
    provider: &crate::config::ProviderConfig,
    model_id: &str,
) -> agent_llm::model::ModelConfig {
    let api_key =
        agent_core::keychain::resolve_provider_key(&provider.id, Some(model_id), &provider.api_key);
    agent_llm::model::ModelConfig {
        id: model_id.to_string(),
        name: model_id.to_string(),
        display_name: model_id.to_string(),
        provider: provider.id.clone(),
        client: provider.resolved_client(),
        headers: provider.headers.clone(),
        api_key,
        base_url: if provider.base_url.trim().is_empty() {
            None
        } else {
            Some(provider.base_url.clone())
        },
        is_default: false,
        enabled: true,
        context_window: provider
            .models
            .iter()
            .find(|model| model.id == model_id)
            .and_then(|model| model.context_window),
        max_tokens: None,
    }
}

pub(crate) fn subagent_run_config(
    state: &AppState,
    turn: &PreparedTurn,
) -> (
    Option<Vec<(String, String)>>,
    Option<agent_engine::tools::policy::RunPolicy>,
) {
    let Ok(catalog) = state.agents.read() else {
        return (None, None);
    };
    let session = &turn.session;
    let policy = session
        .agent_id
        .as_deref()
        .and_then(|id| catalog.get(id))
        .map(agent_engine::tools::policy::compile_policy);
    let agents = if session.kind == "subagent" {
        None
    } else {
        let mut visible: Vec<(String, String)> = catalog
            .visible_subagents()
            .into_iter()
            .map(|(id, description)| (id.to_string(), description.to_string()))
            .collect();
        visible.sort();
        (!visible.is_empty()).then_some(visible)
    };
    (agents, policy)
}

pub(crate) fn build_task_tool_entries(
    mode: TaskMode,
    turn_state: Arc<agent_engine::tools::task::TaskTurn>,
    dag_executor: Option<Arc<dyn agent_engine::tools::task_executor::TaskExecutor>>,
    todo_executor: Option<Arc<dyn agent_engine::tools::task_executor::TaskExecutor>>,
    clarification: Option<Arc<agent_engine::clarify::ClarificationBroker>>,
    session_id: &str,
) -> Option<Vec<agent_engine::tools::convert::ToolEntry>> {
    let extras: Vec<_> = crate::task_protocol::allowed_task_tools(mode)
        .iter()
        .filter_map(|name| match *name {
            "todo_write" => {
                let tool = agent_engine::tools::todo_write::TodoWrite::new(turn_state.clone());
                let tool = match todo_executor.as_ref() {
                    Some(executor) => tool.with_executor(executor.clone()),
                    None => tool,
                };
                Some(agent_engine::tools::convert::into_dynamic(tool))
            }
            "plan_dag" => dag_executor.as_ref().map(|executor| {
                agent_engine::tools::convert::into_dynamic(
                    agent_engine::tools::plan_dag::PlanDag::new(
                        turn_state.clone(),
                        executor.clone(),
                    ),
                )
            }),
            "ask_user" => clarification.as_ref().map(|broker| {
                agent_engine::tools::convert::into_dynamic(
                    agent_engine::tools::ask_user::AskUser::new(
                        broker.clone(),
                        Some(session_id.to_string()),
                    ),
                )
            }),
            _ => None,
        })
        .collect();
    (!extras.is_empty()).then_some(extras)
}

pub(crate) fn task_tool_entries(
    state: &AppState,
    turn: &PreparedTurn,
    per_segment_turns: usize,
    total_turns: usize,
) -> Option<Vec<agent_engine::tools::convert::ToolEntry>> {
    let mode = TaskMode::parse(&turn.session.task_mode).unwrap_or_default();
    if turn.session.kind == "subagent" || !turn.tools_enabled {
        return None;
    }
    let store = Arc::new(crate::task_runtime::DbTaskStateStore::new(
        state.db.clone(),
        state.events.clone(),
    ));
    let session_id = turn.session.id.clone();
    let turn_state = Arc::new(match mode {
        TaskMode::Auto => {
            agent_engine::tools::task::TaskTurn::new(session_id.clone(), store.clone())
        }
        pinned => {
            agent_engine::tools::task::TaskTurn::pinned(session_id.clone(), pinned, store.clone())
        }
    });
    let max_iterations = per_segment_turns.clamp(1, 100);
    let (_, policy) = subagent_run_config(state, turn);
    let context = crate::dag_runner::RunContext {
        session_id,
        model_id: turn.model_id.clone(),
        workspace: turn.workspace.clone(),
        tools_enabled: turn.tools_enabled,
        tool_ceiling: turn.allowed_tools.clone(),
        policy,
        prompt_catalog: turn.prompt_catalog.clone(),
        agents: state.agents.clone(),
        providers: state.providers.clone(),
        tools: state.tools.clone(),
        skills: state.skills.clone(),
        max_iterations,
        total_turns,
    };
    let node_executor = Arc::new(crate::dag_runner::HarnessNodeExecutor::new(context.clone()));
    let dag_executor = matches!(mode, TaskMode::Auto | TaskMode::Dag).then(|| {
        Arc::new(crate::dag_runner::HarnessDagRunner::new(
            store.clone(),
            context.clone(),
            node_executor.clone(),
        )) as Arc<dyn agent_engine::tools::task_executor::TaskExecutor>
    });
    let todo_executor = matches!(mode, TaskMode::Auto | TaskMode::Todo).then(|| {
        Arc::new(crate::todo_runner::TodoExecutor::new(
            store.clone(),
            context.clone(),
            node_executor.clone(),
        )) as Arc<dyn agent_engine::tools::task_executor::TaskExecutor>
    });
    build_task_tool_entries(
        mode,
        turn_state,
        dag_executor,
        todo_executor,
        Some(state.clarification.clone()),
        &turn.session.id,
    )
}

pub(crate) async fn pending_todos(state: &AppState, session_id: &str) -> Vec<String> {
    let db = state.db.lock().await;
    match db.load_session_task_state(session_id) {
        Ok(Some(task_state)) => crate::turn_harness::pending_todo_items(&task_state.payload),
        _ => Vec::new(),
    }
}

pub(crate) fn build_tool_loop(
    state: &AppState,
    turn: &PreparedTurn,
    per_segment_turns: usize,
    total_turns: usize,
) -> (ToolLoop, usize) {
    let (subagent_agents, agent_policy) = subagent_run_config(state, turn);
    let per_segment_turns = if turn.session.kind == "subagent" {
        let catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));
        subagent_turn_budget(per_segment_turns, &turn.session, catalog.as_deref())
    } else {
        per_segment_turns
    };
    let max_turns = per_segment_turns.clamp(1, 100);
    let loop_ = ToolLoop::new(state.providers.clone(), state.tools.clone())
        .with_workspace(turn.workspace.clone())
        .with_trace(Some(TraceCtx {
            sink: state.llm_traces.clone(),
            turn_id: turn.turn_id.clone(),
            session_id: turn.session.id.clone(),
            stage: "execute".to_string(),
        }))
        .with_session_id(Some(turn.session.id.clone()))
        .with_policy(agent_policy)
        .with_subagent_agents(subagent_agents)
        .with_linked_mcp(turn.session.linked_mcp_servers.clone())
        .with_task_extras(task_tool_entries(state, turn, max_turns, total_turns))
        .with_cancel(state.turn_logs.cancel_token(&turn.session.id))
        .with_temperature(turn.temperature)
        .with_max_iterations(max_turns);
    (loop_, max_turns)
}

pub(crate) async fn harness_budget(state: &AppState) -> HarnessBudget {
    let config = state.config.lock().await;
    config.harness.to_budget()
}

#[cfg(test)]
mod prompt_unit_tests {
    use super::*;

    #[test]
    fn assemble_fast_messages_keeps_optional_system_blocks() {
        let minimal = assemble_fast_messages("sys", None, None, None, None, &[]);
        assert_eq!(minimal.len(), 1);

        let with_persona_and_scaffold =
            assemble_fast_messages("sys", Some("persona"), None, Some("scaffold"), None, &[]);
        assert_eq!(with_persona_and_scaffold.len(), 3);

        let full = assemble_fast_messages(
            "sys",
            Some("persona"),
            Some("protocol"),
            Some("scaffold"),
            Some("memory"),
            &[],
        );
        assert_eq!(full.len(), 5);
    }

    #[test]
    fn append_skill_appendix_joins_with_blank_line() {
        assert_eq!(append_skill_appendix("base", None), "base");
        assert_eq!(
            append_skill_appendix("base", Some("skills")),
            "base\n\nskills"
        );
    }

    fn persona_fixture(model_provider: &str, model_name: &str, style: &str) -> PersonaInfo {
        PersonaInfo {
            id: "p-1".to_string(),
            name: "Ada".to_string(),
            title: "Tester".to_string(),
            emoji: "A".to_string(),
            description: String::new(),
            system_prompt: "persona prompt".to_string(),
            temperature: 0.7,
            response_style: style.to_string(),
            model_provider: model_provider.to_string(),
            model_name: model_name.to_string(),
            is_default: false,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    fn session_fixture(provider: &str, model_id: &str) -> DbSession {
        DbSession {
            id: "session-1".to_string(),
            title: "session".to_string(),
            model_id: model_id.to_string(),
            provider: provider.to_string(),
            system_prompt: None,
            persona_id: None,
            config: None,
            title_source: "manual".to_string(),
            archived: false,
            created_at: "2026-11-09T00:00:00Z".to_string(),
            updated_at: "2026-11-09T00:00:00Z".to_string(),
            mode: "chat".to_string(),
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

    #[test]
    fn persona_block_includes_response_style_guidance() {
        let concise = persona_block(&PersonaResolution::Auto(persona_fixture("", "", "concise")))
            .expect("block");
        assert!(concise.contains("persona prompt"));
        assert!(concise.contains("简洁"));

        let verbose = persona_block(&PersonaResolution::Auto(persona_fixture("", "", "verbose")))
            .expect("block");
        assert!(verbose.contains("详尽"));

        let academic = persona_block(&PersonaResolution::Auto(persona_fixture(
            "", "", "academic",
        )))
        .expect("block");
        assert!(academic.contains("学术"));
    }

    #[test]
    fn select_turn_model_prefers_persona_provider_for_same_model_id() {
        let available = vec![
            crate::config::ModelRef {
                provider: "openai".to_string(),
                model_id: "shared".to_string(),
            },
            crate::config::ModelRef {
                provider: "openrouter".to_string(),
                model_id: "shared".to_string(),
            },
        ];
        let session = session_fixture("openai", "other");
        let selected = select_turn_model_ref(
            &available,
            None,
            Some("openrouter"),
            Some("shared"),
            &session,
            None,
        )
        .expect("selected");
        assert_eq!(selected.provider, "openrouter");
        assert_eq!(selected.model_id, "shared");
    }

    #[test]
    fn select_turn_model_keeps_override_and_fallback_order() {
        let available = vec![
            crate::config::ModelRef {
                provider: "openai".to_string(),
                model_id: "session".to_string(),
            },
            crate::config::ModelRef {
                provider: "openai".to_string(),
                model_id: "override".to_string(),
            },
        ];
        let session = session_fixture("openai", "session");
        let selected =
            select_turn_model_ref(&available, Some("override"), None, None, &session, None)
                .expect("selected");
        assert_eq!(selected.model_id, "override");

        let fallback =
            select_turn_model_ref(&available, None, None, Some("missing"), &session, None)
                .expect("selected");
        assert_eq!(fallback.model_id, "session");
    }

    #[tokio::test]
    async fn resolve_persona_context_exposes_model_temperature_and_style() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = crate::state::AppState::new(
            Arc::new(agent_core::events::RecordingSink::default()),
            crate::state::Paths {
                data_dir: dir.path().join("data"),
                config_dir: dir.path().join("config"),
                resource_dir: dir.path().join("resource"),
            },
        )
        .expect("state");
        let persona = crate::persona::create_persona(
            &state,
            agent_features::persona::CreatePersonaParams {
                name: "Ada".to_string(),
                title: Some("Tester".to_string()),
                emoji: None,
                description: None,
                system_prompt: "persona prompt".to_string(),
                temperature: Some(0.7),
                response_style: Some("academic".to_string()),
                model_provider: Some("openrouter".to_string()),
                model_name: Some("gpt-x".to_string()),
                is_default: Some(false),
            },
        )
        .await
        .expect("persona");
        let session = session_fixture("openai", "default-model");
        let context = resolve_persona_context(&state, &session, "hello", Some(persona.id)).await;
        assert_eq!(context.temperature, Some(0.7));
        assert_eq!(context.model_provider.as_deref(), Some("openrouter"));
        assert_eq!(context.model_name.as_deref(), Some("gpt-x"));
        assert_eq!(context.name.as_deref(), Some("Ada"));
        let block = context.block.expect("block");
        assert!(block.contains("persona prompt"));
        assert!(block.contains("学术"));
    }
}
