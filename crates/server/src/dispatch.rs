//! 方法分派。
//!
//! 每个协议方法最终落到 [`agent_api`] 的同一份实现上；本层只负责解包参数、
//! 把错误翻译成 JSON-RPC 错误码、以及决定是否需要写回响应。
//!
//! 分派结果用 [`Outcome`] 表达：响应与「本连接需要补发的事件」分开，调用方
//! 先写响应再写补发帧，客户端因此可以先完成握手再消费事件。

use std::sync::Arc;

use agent_api::state::AppState;
use agent_protocol::initialize::{InitializeParams, InitializeResult};
use agent_protocol::jsonrpc::{codes, EventFrame, Message, Request, RpcError};
use agent_protocol::methods;

use crate::methods::session as session_methods;
use crate::methods::{
    agents as agents_methods, execution as execution_methods, intent as intent_methods,
    intent_plan as intent_plan_methods, lifecycle as lifecycle_methods, mcp as mcp_methods,
    memory as memory_methods, model as model_methods, persona as persona_methods,
    project as project_methods, project_env as project_env_methods,
    prompt as prompt_methods, provider as provider_methods, settings as settings_methods,
    workflow as workflow_methods,
};
use crate::methods::{
    skills as skills_methods, subagent as subagent_methods, tool as tool_methods,
    toolchain as toolchain_methods,
};
use crate::sink::ProtocolEventSink;

/// 一次分派的产物。
#[derive(Default)]
pub struct Outcome {
    /// 需要回给请求方的响应；非请求消息为 `None`。
    pub response: Option<Message>,
    /// 握手时按 `since_seq` 补发的历史事件帧，按序号升序。
    pub replay: Vec<EventFrame>,
}

/// 服务端实例：持有装配根与事件泵。
pub struct Server {
    state: Arc<AppState>,
    sink: Arc<ProtocolEventSink>,
}

impl Server {
    /// 绑定装配根与事件泵。
    pub fn new(state: Arc<AppState>, sink: Arc<ProtocolEventSink>) -> Self {
        Self { state, sink }
    }

    /// 装配根只读视图，供方法实现使用。
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// 事件泵，供需要写入历史的组件使用。
    pub fn sink(&self) -> &Arc<ProtocolEventSink> {
        &self.sink
    }

    /// 处理一帧消息。
    ///
    /// 只有请求需要响应；客户端发来的响应/事件一律忽略。
    pub async fn handle(&self, msg: Message) -> Outcome {
        match msg {
            Message::Request(request) => self.dispatch(request).await,
            Message::Response { .. } | Message::Error { .. } | Message::Event(_) => {
                Outcome::default()
            }
        }
    }

    async fn dispatch(&self, request: Request) -> Outcome {
        let id = request.id;
        let mut replay = Vec::new();
        let result = match request.method.as_str() {
            methods::INITIALIZE => self.initialize(&request.params, &mut replay),
            methods::SESSION_CREATE => {
                session_methods::create_session(&self.state, &request.params).await
            }
            methods::SESSION_LIST => {
                session_methods::list_sessions(&self.state, &request.params).await
            }
            methods::SESSION_LIST_CHILDREN => {
                session_methods::list_children(&self.state, &request.params).await
            }
            methods::SESSION_SEND => {
                session_methods::send_message_stream(&self.state, &request.params).await
            }
            methods::SESSION_GET => {
                session_methods::get_session(&self.state, &request.params).await
            }
            methods::SESSION_DELETE => {
                session_methods::delete_session(&self.state, &request.params).await
            }
            methods::SESSION_ARCHIVE => {
                session_methods::archive_session(&self.state, &request.params).await
            }
            methods::SESSION_UNARCHIVE => {
                session_methods::unarchive_session(&self.state, &request.params).await
            }
            methods::SESSION_GIT_STATUS => {
                session_methods::session_git_status(&self.state, &request.params).await
            }
            methods::SESSION_DELETE_PREFLIGHT => {
                session_methods::session_delete_preflight(&self.state, &request.params).await
            }
            methods::SESSION_UPDATE_TITLE => {
                session_methods::update_session_title(&self.state, &request.params).await
            }
            methods::SESSION_UPDATE_MODEL => {
                session_methods::update_session_model(&self.state, &request.params).await
            }
            methods::SESSION_UPDATE_CONFIG => {
                session_methods::update_session_config(&self.state, &request.params).await
            }
            methods::SESSION_UPDATE_TASK_MODE => {
                session_methods::update_session_task_mode(&self.state, &request.params).await
            }
            methods::SESSION_GET_TASK_STATE => {
                session_methods::get_session_task_state(&self.state, &request.params).await
            }
            methods::SESSION_CLEAR => {
                session_methods::clear_session(&self.state, &request.params).await
            }
            methods::SESSION_SEND_MESSAGE => {
                session_methods::send_message(&self.state, &request.params).await
            }
            methods::SESSION_GET_MESSAGES => {
                session_methods::get_messages(&self.state, &request.params).await
            }
            methods::SESSION_GET_REQUEST_CONTEXT => {
                session_methods::get_request_context(&self.state, &request.params).await
            }
            methods::SESSION_GET_TURN_LOGS => {
                session_methods::get_session_turn_logs(&self.state, &request.params).await
            }
            methods::SESSION_GET_TURN_LOG => {
                session_methods::get_session_turn_log(&self.state, &request.params).await
            }
            methods::SESSION_GET_LLM_TRACES => {
                session_methods::get_session_llm_traces(&self.state, &request.params).await
            }
            methods::SESSION_GET_LLM_TRACE => {
                session_methods::get_session_llm_trace(&self.state, &request.params).await
            }
            methods::MODEL_LIST => model_methods::get_models(&self.state, &request.params).await,
            methods::MODEL_SET_DEFAULT => {
                model_methods::set_default_model(&self.state, &request.params).await
            }
            methods::MODEL_GET_DEFAULT => {
                model_methods::get_default_model(&self.state, &request.params).await
            }
            methods::PROVIDER_LIST => {
                provider_methods::list_providers(&self.state, &request.params).await
            }
            methods::PROVIDER_SETUP => {
                provider_methods::setup_provider(&self.state, &request.params).await
            }
            methods::PROVIDER_UPDATE => {
                provider_methods::update_provider_config(&self.state, &request.params).await
            }
            methods::PROVIDER_REMOVE => {
                provider_methods::remove_provider(&self.state, &request.params).await
            }
            methods::PROVIDER_MODELS => {
                provider_methods::get_provider_models(&self.state, &request.params).await
            }
            methods::PROVIDER_FETCH_MODELS => {
                provider_methods::fetch_models(&self.state, &request.params).await
            }
            methods::PROVIDER_AVAILABLE_MODELS => {
                provider_methods::get_available_models(&self.state, &request.params).await
            }
            methods::SETTINGS_UPDATE => {
                settings_methods::update_settings(&self.state, &request.params).await
            }
            methods::SETTINGS_GET => {
                settings_methods::get_settings(&self.state, &request.params).await
            }
            methods::MEMORY_CREATE => {
                memory_methods::create_memory(&self.state, &request.params).await
            }
            methods::MEMORY_LIST => {
                memory_methods::list_memories(&self.state, &request.params).await
            }
            methods::MEMORY_GET => memory_methods::get_memory(&self.state, &request.params).await,
            methods::MEMORY_SEARCH => {
                memory_methods::search_memories(&self.state, &request.params).await
            }
            methods::MEMORY_UPDATE => {
                memory_methods::update_memory(&self.state, &request.params).await
            }
            methods::MEMORY_DELETE => {
                memory_methods::delete_memory(&self.state, &request.params).await
            }
            methods::PERSONA_CREATE => {
                persona_methods::create_persona(&self.state, &request.params).await
            }
            methods::PERSONA_LIST => {
                persona_methods::list_personas(&self.state, &request.params).await
            }
            methods::PERSONA_GET => {
                persona_methods::get_persona(&self.state, &request.params).await
            }
            methods::PERSONA_UPDATE => {
                persona_methods::update_persona(&self.state, &request.params).await
            }
            methods::PERSONA_DELETE => {
                persona_methods::delete_persona(&self.state, &request.params).await
            }
            methods::PERSONA_RESOLVE => {
                persona_methods::resolve_persona(&self.state, &request.params).await
            }
            methods::PERSONA_LINK_MEMORY => {
                persona_methods::link_memory_to_persona(&self.state, &request.params).await
            }
            methods::PERSONA_UNLINK_MEMORY => {
                persona_methods::unlink_memory_from_persona(&self.state, &request.params).await
            }
            methods::PERSONA_GET_MEMORIES => {
                persona_methods::get_persona_memories(&self.state, &request.params).await
            }
            methods::PERSONA_BIND_PROJECT => {
                persona_methods::bind_persona_project(&self.state, &request.params).await
            }
            methods::PERSONA_UNBIND_PROJECT => {
                persona_methods::unbind_persona_project(&self.state, &request.params).await
            }
            methods::PROMPT_CREATE => {
                prompt_methods::create_system_prompt(&self.state, &request.params).await
            }
            methods::PROMPT_LIST => {
                prompt_methods::list_system_prompts(&self.state, &request.params).await
            }
            methods::PROMPT_DELETE => {
                prompt_methods::delete_system_prompt(&self.state, &request.params).await
            }
            methods::PROMPT_SET_DEFAULT => {
                prompt_methods::set_default_system_prompt(&self.state, &request.params).await
            }
            methods::PROMPT_GET_DEFAULT => {
                prompt_methods::get_default_system_prompt(&self.state, &request.params).await
            }
            methods::PROMPT_LIST_CATALOG => {
                prompt_methods::list_prompt_catalog(&self.state, &request.params).await
            }
            methods::PROMPT_SAVE_OVERRIDE => {
                prompt_methods::save_prompt_override(&self.state, &request.params).await
            }
            methods::PROMPT_RESET_OVERRIDE => {
                prompt_methods::reset_prompt_override(&self.state, &request.params).await
            }
            methods::PROMPT_RESET_ALL_OVERRIDES => {
                prompt_methods::reset_all_prompt_overrides(&self.state, &request.params).await
            }
            methods::PROJECT_LIST => {
                project_methods::list_projects(&self.state, &request.params).await
            }
            methods::PROJECT_CREATE => {
                project_methods::create_project(&self.state, &request.params).await
            }
            methods::PROJECT_LIST_FILES => {
                project_methods::list_project_files(&self.state, &request.params).await
            }
            methods::PROJECT_DELETE => {
                project_methods::delete_project(&self.state, &request.params).await
            }
            methods::PROJECT_SESSIONS => {
                project_methods::get_project_sessions(&self.state, &request.params).await
            }
            methods::PROJECT_CHANGES => {
                project_methods::get_project_changes(&self.state, &request.params).await
            }
            methods::PROJECT_DIFF => {
                project_methods::get_project_diff(&self.state, &request.params).await
            }
            methods::PROJECT_TREE => {
                project_methods::get_project_tree(&self.state, &request.params).await
            }
            methods::PROJECT_SEARCH_FILES => {
                project_methods::search_project_files(&self.state, &request.params).await
            }
            methods::PROJECT_READ_FILE => {
                project_methods::read_project_file(&self.state, &request.params).await
            }
            methods::PROJECT_FILE_PAIR => {
                project_methods::get_project_file_pair(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_STATUS => {
                project_methods::project_git_status(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_INIT => {
                project_methods::project_git_init(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_BRANCHES => {
                project_methods::project_git_branches(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_LOG => {
                project_methods::project_git_log(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_COMMIT => {
                project_methods::project_git_commit(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_BRANCH_CREATE => {
                project_methods::project_git_branch_create(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_BRANCH_SWITCH => {
                project_methods::project_git_branch_switch(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_BRANCH_DELETE => {
                project_methods::project_git_branch_delete(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_PULL => {
                project_methods::project_git_pull(&self.state, &request.params).await
            }
            methods::PROJECT_GIT_PUSH => {
                project_methods::project_git_push(&self.state, &request.params).await
            }
            methods::PROJECT_ENV_SCAN => {
                project_env_methods::scan_project(&self.state, &request.params).await
            }
            methods::PROJECT_ENV_ADD => {
                project_env_methods::add_bound_project(&self.state, &request.params).await
            }
            methods::PROJECT_ENV_LIST => {
                project_env_methods::list_bound_projects(&self.state, &request.params).await
            }
            methods::PROJECT_ENV_REMOVE => {
                project_env_methods::remove_bound_project(&self.state, &request.params).await
            }
            methods::PROJECT_ENV_SYNC => {
                project_env_methods::sync_project(&self.state, &request.params).await
            }
            methods::AGENTS_LIST => {
                agents_methods::list_agents(&self.state, &request.params).await
            }
            methods::SUBAGENT_CANCEL => {
                subagent_methods::cancel(&self.state, &request.params).await
            }
            methods::SKILLS_ENV => {
                skills_methods::get_skills_env(&self.state, &request.params).await
            }
            methods::SKILLS_LIST_AGENTS => {
                skills_methods::list_skill_agents(&self.state, &request.params).await
            }
            methods::SKILLS_LIST_INSTALLED => {
                skills_methods::list_installed_skills(&self.state, &request.params).await
            }
            methods::SKILLS_GET_CONTENT => {
                skills_methods::get_skill_content(&self.state, &request.params).await
            }
            methods::SKILLS_PREVIEW_SOURCE => {
                skills_methods::preview_skill_source(&self.state, &request.params).await
            }
            methods::SKILLS_DETECT_LEGACY => {
                skills_methods::detect_legacy_skills(&self.state, &request.params).await
            }
            methods::SKILLS_IMPORT_LEGACY => {
                skills_methods::import_legacy_skills(&self.state, &request.params).await
            }
            methods::SKILLS_INSTALL => {
                skills_methods::install_skills(&self.state, &request.params).await
            }
            methods::SKILLS_REMOVE => {
                skills_methods::remove_skill(&self.state, &request.params).await
            }
            methods::SKILLS_CHECK_UPDATES => {
                skills_methods::check_skill_updates(&self.state, &request.params).await
            }
            methods::SKILLS_UPDATE => {
                skills_methods::update_skills(&self.state, &request.params).await
            }
            methods::SKILLS_MARKET_TOP => {
                skills_methods::list_market_top_skills(&self.state, &request.params).await
            }
            methods::SKILLS_MARKET_SEARCH => {
                skills_methods::search_market_skills(&self.state, &request.params).await
            }
            methods::TOOL_LIST => tool_methods::list_tools(&self.state, &request.params).await,
            methods::TOOL_TOGGLE => tool_methods::toggle_tool(&self.state, &request.params).await,
            methods::TOOL_RESET => tool_methods::reset_tools(&self.state, &request.params).await,
            methods::TOOL_RESPOND_APPROVAL => {
                tool_methods::respond_tool_approval(&self.state, &request.params).await
            }
            methods::SHELL_LIST_PROCESSES => {
                tool_methods::list_shell_processes(&self.state, &request.params).await
            }
            methods::SHELL_KILL_PROCESS => {
                tool_methods::kill_shell_process(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_LIST_RUNTIMES => {
                toolchain_methods::list_runtimes(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_GET_CACHED_RUNTIMES => {
                toolchain_methods::get_cached_runtimes(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_REFRESH_RUNTIME => {
                toolchain_methods::refresh_runtime(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_INSTALL_RUNTIME => {
                toolchain_methods::install_runtime(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_LIST_AVAILABLE_VERSIONS => {
                toolchain_methods::list_available_versions(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_REFRESH_VERSION_CACHE => {
                toolchain_methods::refresh_version_cache(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_LIST_INSTALLED_VERSIONS => {
                toolchain_methods::list_installed_versions(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_SWITCH_VERSION => {
                toolchain_methods::switch_runtime_version(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_UNINSTALL_VERSION => {
                toolchain_methods::uninstall_runtime_version(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_OPEN_VERSION_DIR => {
                toolchain_methods::open_version_directory(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_GET_INSTALL_DIR => {
                toolchain_methods::get_runtime_install_dir(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_SET_INSTALL_DIR => {
                toolchain_methods::set_runtime_install_dir(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_VALIDATE_RUNTIME => {
                toolchain_methods::validate_runtime(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_GET_VERSION_MANAGERS => {
                toolchain_methods::get_version_managers(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_SET_ACTIVE_MANAGER => {
                toolchain_methods::set_active_manager(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_GET_ACTIVE_MANAGER => {
                toolchain_methods::get_active_manager(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_INSTALL_MANAGER_TOOL => {
                toolchain_methods::install_manager_tool(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_SUGGEST_RUNTIME => {
                toolchain_methods::suggest_runtime_for_command(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_SET_DEFAULT => {
                toolchain_methods::set_runtime_default(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_GET_DEFAULT => {
                toolchain_methods::get_runtime_default(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_RESOLVE_VERSION => {
                toolchain_methods::resolve_version(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_CHECK_UPDATES => {
                toolchain_methods::check_runtime_updates(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_DETECT_PATH_CONFLICTS => {
                toolchain_methods::detect_path_conflicts(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_BATCH_INSTALL => {
                toolchain_methods::batch_install_runtimes(&self.state, &request.params).await
            }
            methods::TOOLCHAIN_DISK_USAGE => {
                toolchain_methods::get_runtime_disk_usage(&self.state, &request.params).await
            }
            methods::MCP_LIST_CONNECTIONS => {
                mcp_methods::list_mcp_connections(&self.state, &request.params).await
            }
            methods::MCP_ADD_SERVER => {
                mcp_methods::add_mcp_server(&self.state, &request.params).await
            }
            methods::MCP_REMOVE_SERVER => {
                mcp_methods::remove_mcp_server(&self.state, &request.params).await
            }
            methods::MCP_CONNECT_SERVER => {
                mcp_methods::connect_mcp_server(&self.state, &request.params).await
            }
            methods::MCP_DISCONNECT_SERVER => {
                mcp_methods::disconnect_mcp_server(&self.state, &request.params).await
            }
            methods::MCP_RESTART_SERVER => {
                mcp_methods::restart_mcp_server(&self.state, &request.params).await
            }
            methods::MCP_SERVER_LOGS => {
                mcp_methods::get_mcp_server_logs(&self.state, &request.params).await
            }
            methods::MCP_UPDATE_TOOL_CONFIG => {
                mcp_methods::update_mcp_tool_config(&self.state, &request.params).await
            }
            methods::MCP_UPDATE_STARTUP_POLICY => {
                mcp_methods::update_mcp_startup_policy(&self.state, &request.params).await
            }
            methods::MCP_CONNECTION_STATS => {
                mcp_methods::get_mcp_connection_stats(&self.state, &request.params).await
            }
            methods::INTENT_LIST_DOMAINS => {
                intent_methods::list_intent_domains(&self.state, &request.params).await
            }
            methods::INTENT_GET_ACTIVE_DOMAIN => {
                intent_methods::get_active_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_CREATE_DOMAIN => {
                intent_methods::create_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_UPDATE_DOMAIN => {
                intent_methods::update_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_DELETE_DOMAIN => {
                intent_methods::delete_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_SET_ACTIVE_DOMAIN => {
                intent_methods::set_active_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_GET_SESSION_STATE => {
                intent_methods::get_session_intent_state(&self.state, &request.params).await
            }
            methods::INTENT_SET_SESSION_DOMAIN => {
                intent_methods::set_session_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_RECENT_ROUTE_TRACES => {
                intent_methods::get_recent_route_traces(&self.state, &request.params).await
            }
            methods::INTENT_SCOPE_METRICS => {
                intent_methods::get_scope_metrics(&self.state, &request.params).await
            }
            methods::INTENT_SCOPE_USAGE => {
                intent_methods::get_scope_usage(&self.state, &request.params).await
            }
            methods::INTENT_LIST => {
                intent_methods::list_intents(&self.state, &request.params).await
            }
            methods::INTENT_GET => intent_methods::get_intent(&self.state, &request.params).await,
            methods::INTENT_CREATE => {
                intent_methods::create_intent(&self.state, &request.params).await
            }
            methods::INTENT_UPDATE => {
                intent_methods::update_intent(&self.state, &request.params).await
            }
            methods::INTENT_DELETE => {
                intent_methods::delete_intent(&self.state, &request.params).await
            }
            methods::INTENT_SET_ENABLED => {
                intent_methods::set_intent_enabled(&self.state, &request.params).await
            }
            methods::INTENT_IMPORT_DOMAIN => {
                intent_methods::import_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_EXPORT_DOMAIN => {
                intent_methods::export_intent_domain(&self.state, &request.params).await
            }
            methods::INTENT_GET_ROUTING_CONFIG => {
                intent_methods::get_routing_config(&self.state, &request.params).await
            }
            methods::INTENT_SET_ROUTING_CONFIG => {
                intent_methods::set_routing_config(&self.state, &request.params).await
            }
            methods::INTENT_GET_PENDING_CLARIFICATION => {
                intent_methods::get_pending_clarification(&self.state, &request.params).await
            }
            methods::INTENT_PLAN_DECOMPOSE => {
                intent_plan_methods::decompose_message(&self.state, &request.params).await
            }
            methods::INTENT_PLAN_UPDATE_STEP => {
                intent_plan_methods::update_plan_step(&self.state, &request.params).await
            }
            methods::INTENT_PLAN_REMOVE_STEP => {
                intent_plan_methods::remove_plan_step(&self.state, &request.params).await
            }
            methods::INTENT_PLAN_CANCEL => {
                intent_plan_methods::cancel_plan(&self.state, &request.params).await
            }
            methods::INTENT_PLAN_SKIP_STEP => {
                intent_plan_methods::skip_plan_step(&self.state, &request.params).await
            }
            methods::INTENT_PLAN_RETRY_STEP => {
                intent_plan_methods::retry_plan_step(&self.state, &request.params).await
            }
            methods::EXECUTION_EXECUTE_PLAN => {
                execution_methods::execute_plan(&self.state, &request.params).await
            }
            methods::EXECUTION_GET_STATUS => {
                execution_methods::get_execution_status(&self.state, &request.params).await
            }
            methods::EXECUTION_GET_PLAN_DETAIL => {
                execution_methods::get_plan_detail(&self.state, &request.params).await
            }
            methods::LIFECYCLE_GET_SESSION_SUMMARIES => {
                lifecycle_methods::get_session_summaries(&self.state, &request.params).await
            }
            methods::LIFECYCLE_FORCE_SUMMARY => {
                lifecycle_methods::force_generate_summary(&self.state, &request.params).await
            }
            methods::LIFECYCLE_GET_CONFIG => {
                lifecycle_methods::get_lifecycle_config(&self.state, &request.params).await
            }
            methods::LIFECYCLE_UPDATE_CONFIG => {
                lifecycle_methods::update_lifecycle_config(&self.state, &request.params).await
            }
            methods::WORKFLOW_LIST => {
                workflow_methods::list_workflows(&self.state, &request.params).await
            }
            methods::WORKFLOW_RUN => {
                workflow_methods::run_workflow(&self.state, &request.params).await
            }
            methods::WORKFLOW_LIST_RUNS => {
                workflow_methods::list_workflow_runs(&self.state, &request.params).await
            }
            methods::WORKFLOW_PAUSE_SCHEDULE => {
                workflow_methods::pause_workflow_schedule(&self.state, &request.params).await
            }
            methods::WORKFLOW_RESUME_SCHEDULE => {
                workflow_methods::resume_workflow_schedule(&self.state, &request.params).await
            }
            methods::WORKFLOW_GET_RUN_DETAIL => {
                workflow_methods::get_workflow_run_detail(&self.state, &request.params).await
            }
            methods::WORKFLOW_SET_VAR => {
                workflow_methods::set_workflow_var(&self.state, &request.params).await
            }
            methods::WORKFLOW_DELETE_VAR => {
                workflow_methods::delete_workflow_var(&self.state, &request.params).await
            }
            methods::WORKFLOW_LIST_VARS => {
                workflow_methods::list_workflow_vars(&self.state, &request.params).await
            }
            methods::WORKFLOW_SET_SECRET => {
                workflow_methods::set_workflow_secret(&self.state, &request.params).await
            }
            methods::WORKFLOW_DELETE_SECRET => {
                workflow_methods::delete_workflow_secret(&self.state, &request.params).await
            }
            methods::WORKFLOW_LIST_SECRETS => {
                workflow_methods::list_workflow_secrets(&self.state, &request.params).await
            }
            methods::WORKFLOW_GENERATE => {
                workflow_methods::generate_workflow(&self.state, &request.params).await
            }
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method `{other}`"),
            )),
        };

        let response = match result {
            Ok(result) => Message::Response { id, result },
            Err(error) => Message::Error { id, error },
        };
        Outcome {
            response: Some(response),
            replay,
        }
    }

    /// 握手：报告协议版本、是否有回合在进行、事件流末尾序号，并按需补发。
    fn initialize(
        &self,
        params: &serde_json::Value,
        replay: &mut Vec<EventFrame>,
    ) -> Result<serde_json::Value, RpcError> {
        let params: InitializeParams = if params.is_null() {
            InitializeParams::default()
        } else {
            serde_json::from_value(params.clone()).map_err(|error| {
                RpcError::new(
                    codes::INVALID_PARAMS,
                    format!("invalid initialize params: {error}"),
                )
            })?
        };

        let result = InitializeResult {
            protocol_version: agent_protocol::PROTOCOL_VERSION,
            server_version: env!("CARGO_PKG_VERSION").to_string(),
            busy: self.state.turn_logs.has_active_turns(),
            last_seq: self.sink.last_seq(),
            pid: std::process::id(),
        };
        if let Some(since) = params.since_seq {
            *replay = self.sink.since(since);
        }

        serde_json::to_value(result)
            .map_err(|error| RpcError::new(codes::INTERNAL, format!("encode result: {error}")))
    }
}
