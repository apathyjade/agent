//! 提示词、模型与上下文装配（回合准备）。

use super::*;

// ── 共享的回合准备 ────────────────────────────────────────────────────────

/// 流式与非流式两个入口运行一个回合所需的全部输入。
///
/// 只构造一次，才能保证模型解析与提示词组装在两条路径上完全一致。
pub(crate) struct PreparedTurn {
    pub session: DbSession,
    pub tools_enabled: bool,
    pub allowed_tools: Option<Vec<String>>,
    /// 本轮工作区根目录（文件工具与 shell 的相对路径基准）；`None` 为进程 CWD。
    pub workspace: Option<std::path::PathBuf>,
    pub model_id: String,
    /// 组装好的 fast 路径消息（system/persona/task_protocol/memory/history）。
    pub fast_messages: Vec<Message>,
    /// 原始用户输入，planner 需要它作为目标。
    pub user_content: String,
    /// 本回合的日志 id（由 `prepare_turn` 创建或复用）。
    pub turn_id: String,
    /// 本回合开始时的提示词快照；热加载不影响已开始的回合。
    pub prompt_catalog: Arc<agent_core::prompts::PromptCatalog>,
}

/// 记录一条回合日志；`turn_id` 缺失时静默跳过。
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

/// 按字符数截断长文本（工具入参与结果落日志时使用）。
pub(crate) fn clip_text(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push_str("…(truncated)");
    out
}

/// 解析一个普通回合：把用户消息落库并组装提示词。
///
/// 任务方式由模型在回合中通过 `todo_write` / `plan_dag` 自行选择。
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
    // 拆解阶段可能已经落库本条用户消息；发送时复用，不再重复插入。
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

/// [`prepare_turn`] 的主体：输入已就位，是否落过用户消息由调用方决定。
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
    // 回合开始即建缓冲；已有同 id 缓冲时直接复用。
    let turn_id = state
        .turn_logs
        .begin(session_id, turn_id, content, emit_log);

    let is_subagent = inputs.session.kind == "subagent";
    let prompt_catalog = state.prompt_catalog();
    // 偏好角色与工具上限都优先在运行时 agent 目录里解析（Markdown 定义）。
    let agent_catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));
    let session_system_prompt =
        resolve_system_prompt(agent_catalog.as_deref(), &prompt_catalog, &inputs.session);

    // 子代理回合按 agent 定义解析模型与简报来源；未知 agent 直接失败关闭。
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

    // 子代理按 agent 定义声明的技能渲染附录并拼接到系统提示词。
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

    // 子代理不解析人设：提示词只来自 agent 定义与任务协议。
    let (persona_block, persona_model, persona_name) = if is_subagent {
        (None, None, None)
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
        persona_model.as_deref(),
    )
    .await;
    report_skipped_models(state, &skipped_models);

    let allowed_tools = resolve_allowed_tools(&inputs.session, agent_catalog.as_deref());
    state
        .turn_logs
        .set_meta(&turn_id, Some(&model_id), persona_name.as_deref());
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
            "persona": persona_model,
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
    let fast_messages = assemble_fast_messages(
        &session_system_prompt,
        persona_block.as_deref(),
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
        fast_messages,
        user_content: content.to_string(),
        turn_id,
        prompt_catalog,
    })
}

/// 一个回合的原始输入：会话与历史消息。
pub(crate) struct TurnInputs {
    pub session: DbSession,
    pub messages: Vec<DbMessage>,
}

/// 读出会话与完整消息列表，并把本轮用户消息先落库。
///
/// 必须先写后读：`messages` 里要包含本轮用户输入，fast 与 deep 两条路径都
/// 直接复用这份列表。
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

    // 拆解已落库时复用原消息；记录不可信（查不到）才回退插入，避免重复。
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

/// 会话系统提示词；子代理优先用 agent 定义，其余回退会话配置与内置默认值。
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

/// 解析本轮生效的人设。
///
/// 返回 `(人设提示词块, 人设指定的模型名, 人设名称)`；未命中人设时三者都是 `None`。
/// `active_persona_id` 优先于会话绑定的人设。
pub(crate) async fn resolve_persona_context(
    state: &AppState,
    session: &DbSession,
    content: &str,
    active_persona_id: Option<String>,
) -> (Option<String>, Option<String>, Option<String>) {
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

    (
        persona_block(&active_persona),
        persona_model_name(&active_persona),
        persona_info(&active_persona).map(|persona| persona.name.clone()),
    )
}

/// 子代理回合按 agent 定义解析的执行参数。
pub(crate) struct SubagentSetup {
    /// agent 定义声明的模型；缺失时回落到会话/人设。
    pub(crate) model_id: Option<String>,
    /// agent 定义声明的回合上限。
    pub(crate) max_iterations: Option<usize>,
    /// agent 定义声明的技能选择器。
    pub(crate) skills: Vec<String>,
    /// `brief`（会话保存了简报）或 `prompt_fallback`（回退为当轮内容）。
    pub(crate) brief_source: &'static str,
}

/// 解析子代理回合的 agent 定义与简报；未知 agent 直接失败关闭。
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

    // 简报缺失或损坏时回退为当轮内容，不阻断执行。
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

/// 把技能附录拼接到系统提示词末尾；无附录时原样返回。
pub(crate) fn append_skill_appendix(system_prompt: &str, appendix: Option<&str>) -> String {
    match appendix {
        Some(appendix) => format!("{system_prompt}\n\n{appendix}"),
        None => system_prompt.to_string(),
    }
}

/// 模型优先级：子代理定义 > 人设 > 会话，跳过未注册的候选。
///
/// 返回最终模型 id 与被跳过的候选列表（由调用方记日志）。
pub(crate) async fn resolve_turn_model(
    state: &AppState,
    session: &DbSession,
    model_override: Option<&str>,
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
    let persona_ref = infer(persona_model, &session.provider);
    let session_ref = infer(Some(session.model_id.as_str()), &session.provider);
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
    let selected = resolve_model_ref(
        override_ref.as_ref(),
        persona_ref.as_ref(),
        session_ref.as_ref(),
        None,
    )
    .or_else(|| {
        default_ref
            .clone()
            .filter(|reference| available.contains(reference))
            .or_else(|| available.first().cloned())
    });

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

    // 用正确的 provider 覆盖注册表里同名裸键，避免跨 provider 同名歧义。
    if let Some(target) = target {
        let mut registry = state.providers.lock().await;
        if let Err(error) = registry.get_or_build(&target) {
            log::warn!("failed to build provider for {provider}/{model_id}: {error}");
        }
    }

    (model_id, skipped)
}

/// 把被跳过的模型同时写进服务端日志与前端执行日志。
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

/// 本轮工作区根目录，优先级：会话所属项目的 `projects.path` → 全局 `default_workspace` → 兜底目录。
///
/// 目录不存在时记录告警并返回 `None`（退回进程 CWD），不让整轮失败。
pub(crate) async fn resolve_workspace(
    state: &AppState,
    session: &DbSession,
) -> Option<std::path::PathBuf> {
    // 0) 会话已绑定 worktree 且目录存在：工具直接落在独立 worktree。
    if let Some(worktree) = session.worktree_path.as_deref() {
        let path = std::path::PathBuf::from(worktree);
        if path.is_dir() {
            return Some(path);
        }
    }

    // 1) 会话所属项目的路径：项目即项目空间。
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

    // 2) 无项目的会话：全局 default_workspace；3) 兜底目录。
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

/// 会话配置里的工具勾选列表；`config` 缺失或结构不对时返回 `None`（不限制，
/// 所有工具按运行时规则决定是否确认）。
pub(crate) fn session_enabled_tools(session: &DbSession) -> Option<Vec<String>> {
    session.config.as_ref().and_then(|c| {
        serde_json::from_str::<serde_json::Value>(c)
            .ok()
            .and_then(|v| v.get("enabled_tools").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
    })
}

/// 把工具上限与允许集取交集；上限为 `None` 时允许集就是新上限。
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

/// 工具勾选列表：`会话勾选`，子会话再与 agent 定义收窄取交集；
/// 仅决定哪些工具免确认，未勾选的工具仍可用，执行前需用户确认。
///
/// 子会话的 `agent.tools` 是硬边界，只能收紧不能放宽。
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

/// 子代理工具循环上限：harness 单段预算与 agent 声明取较小值。
///
/// agent 声明缺失时沿用 harness 预算；声明为 0 时按 1 处理，
/// 避免工具循环立刻空转结束。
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

/// 本轮记忆上下文；召回失败或超时静默降级为「无记忆」。
///
/// 每轮必调，不做缓存或节流；超时上限 [`crate::memory::MEMORY_RECALL_TIMEOUT_SECS`]。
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
            .memory_service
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

/// 长消息阈值：超过该字符数的用户输入被视为「复杂」，注入推理脚手架。
pub(crate) const FAST_SCAFFOLD_MIN_CHARS: usize = 800;

/// 轻量推理脚手架：长消息时给 fast 路径补一句内部梳理提示。
///
/// 只在用户输入偏长时注入，避免给短消闲聊加负担。脚手架要求内部推理、
/// 不输出，尽量减少额外 token。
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

/// 组装 fast 路径消息：系统提示词、人设、推理脚手架、记忆、历史。
pub(crate) fn assemble_fast_messages(
    system_prompt: &str,
    persona: Option<&str>,
    task_protocol: Option<&str>,
    scaffold: Option<&str>,
    memory: Option<&str>,
    messages: &[DbMessage],
) -> Vec<Message> {
    let mut fast_messages: Vec<Message> = Vec::new();
    fast_messages.push(Message::system(system_prompt.to_string()));
    if let Some(persona) = persona {
        fast_messages.push(Message::system(persona.to_string()));
    }
    if let Some(protocol) = task_protocol {
        fast_messages.push(Message::system(protocol.to_string()));
    }
    if let Some(scaffold) = scaffold {
        fast_messages.push(Message::system(scaffold.to_string()));
    }
    if let Some(memory) = memory {
        fast_messages.push(Message::system(memory.to_string()));
    }
    fast_messages.extend(history_messages(messages));
    fast_messages
}

/// 模型配置了上下文窗口时压缩历史；未配置则原样返回。
pub(crate) async fn compress_context_if_needed(
    state: &AppState,
    session_id: &str,
    model_id: &str,
    fast_messages: Vec<Message>,
) -> Result<Vec<Message>> {
    let context_window = state
        .config
        .lock()
        .await
        .providers
        .iter()
        .flat_map(|provider| provider.models.iter())
        .find(|model| model.id == model_id)
        .and_then(|model| model.context_window)
        .map(|value| value as usize);

    let Some(ctx) = context_window else {
        return Ok(fast_messages);
    };

    let db = state.db.lock().await;
    agent_features::session::lifecycle::compactor::compress_context(
        &db,
        session_id,
        fast_messages,
        ctx,
    )
}

// ── 模型解析 ──────────────────────────────────────────────────────────────

/// 纯函数：按 `override > persona > session > default` 取第一个非空候选。
pub(crate) fn resolve_model_ref(
    model_override: Option<&crate::config::ModelRef>,
    persona: Option<&crate::config::ModelRef>,
    session: Option<&crate::config::ModelRef>,
    default: Option<&crate::config::ModelRef>,
) -> Option<crate::config::ModelRef> {
    model_override.or(persona).or(session).or(default).cloned()
}

/// 用 provider 凭证 + 模型名构造瞬态 [`ModelConfig`]，供注册表惰性构建。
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

/// 本回合可启动的子代理与运行级权限。
///
/// 子会话不再向下派生子代理，避免无界递归；主会话暴露按 mode 过滤后的
/// 可见项。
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

/// 按任务模式装配条目；执行器只在注入时提供。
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

/// 本回合的任务工具条目：按任务模式注入 `todo_write` / `plan_dag`。
///
/// 同一回合的两种工具共享同一个 `TaskTurn` 以执行首次调用锁定；DAG 执行器
/// 以当前回合上下文快照构造，节点在隔离的静默回合中运行。
pub(crate) fn task_tool_entries(
    state: &AppState,
    turn: &PreparedTurn,
    per_segment_turns: usize,
    total_turns: usize,
) -> Option<Vec<agent_engine::tools::convert::ToolEntry>> {
    let mode = TaskMode::parse(&turn.session.task_mode).unwrap_or_default();
    // 子会话不再向下编排；工具关闭时不注入任何任务工具。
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
    // 两种任务共用节点执行器，各自注入自己的调度执行器。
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

/// 读取会话当前待办载荷中未完成的事项；读取或解析失败时返回空列表。
pub(crate) async fn pending_todos(state: &AppState, session_id: &str) -> Vec<String> {
    let db = state.db.lock().await;
    match db.load_session_task_state(session_id) {
        Ok(Some(task_state)) => crate::turn_harness::pending_todo_items(&task_state.payload),
        _ => Vec::new(),
    }
}

/// 按回合配置构造工具循环，并返回实际生效的单段回合上限。
///
/// 流式/非流式与各段共用同一组 builder 参数；实际生效上限供段结束计费使用，
/// 避免子代理被 agent 声明进一步收紧时 harness 仍按请求值记账。
pub(crate) fn build_tool_loop(
    state: &AppState,
    turn: &PreparedTurn,
    per_segment_turns: usize,
    total_turns: usize,
) -> (ToolLoop, usize) {
    let (subagent_agents, agent_policy) = subagent_run_config(state, turn);
    // 子代理还要受 agent 声明（steps）约束；主会话不变。
    let per_segment_turns = if turn.session.kind == "subagent" {
        let catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));
        subagent_turn_budget(per_segment_turns, &turn.session, catalog.as_deref())
    } else {
        per_segment_turns
    };
    // 单段回合上限至少 1，避免预算为 0 时工具循环立刻无效结束。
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
        .with_task_extras(task_tool_entries(state, turn, max_turns, total_turns))
        .with_cancel(state.turn_logs.cancel_token(&turn.session.id))
        .with_max_iterations(max_turns);
    (loop_, max_turns)
}

/// 读取当前预算：锁内复制纯值后立即释放配置锁。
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
}
