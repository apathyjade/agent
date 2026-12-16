//! 服务端方法名常量。
//!
//! 客户端与 `agent-server` 都用这里的字符串，避免两侧各写一遍字面量后漂移。

/// 握手：交换协议版本与服务端能力。
pub const INITIALIZE: &str = "initialize";
/// 新建会话。
pub const SESSION_CREATE: &str = "session.create_session";
/// 列出会话。
pub const SESSION_LIST: &str = "session.list_sessions";
/// 列出某个父会话的全部子会话。
pub const SESSION_LIST_CHILDREN: &str = "session.list_children";
/// 发送消息并流式接收回合。
pub const SESSION_SEND: &str = "session.send_message_stream";
/// 取消正在进行的回合。
pub const SESSION_CANCEL: &str = "session.cancel";
/// 读取单个会话。
pub const SESSION_GET: &str = "session.get_session";
/// 删除会话。
pub const SESSION_DELETE: &str = "session.delete_session";
/// 归档会话。
pub const SESSION_ARCHIVE: &str = "session.archive_session";
/// 取消归档。
pub const SESSION_UNARCHIVE: &str = "session.unarchive_session";
/// 查询会话 worktree 的 Git 状态。
pub const SESSION_GIT_STATUS: &str = "session.git_status";
/// 删除会话前的风险预检。
pub const SESSION_DELETE_PREFLIGHT: &str = "session.delete_preflight";
/// 修改会话标题。
pub const SESSION_UPDATE_TITLE: &str = "session.update_session_title";
/// 修改会话模型。
pub const SESSION_UPDATE_MODEL: &str = "session.update_session_model";
/// 修改会话附加配置。
pub const SESSION_UPDATE_CONFIG: &str = "session.update_session_config";
/// 修改会话任务模式（auto / todo / dag）。
pub const SESSION_UPDATE_TASK_MODE: &str = "session.update_session_task_mode";
/// 读取会话当前任务状态。
pub const SESSION_GET_TASK_STATE: &str = "session.get_session_task_state";
/// 清空会话消息。
pub const SESSION_CLEAR: &str = "session.clear_session";
/// 同步发送消息并等待完整回合。
pub const SESSION_SEND_MESSAGE: &str = "session.send_message";
/// 读取会话消息。
pub const SESSION_GET_MESSAGES: &str = "session.get_messages";
/// 读取上一次请求上下文。
pub const SESSION_GET_REQUEST_CONTEXT: &str = "session.get_request_context";
/// 列出会话历史回合。
pub const SESSION_GET_TURN_LOGS: &str = "session.get_session_turn_logs";
/// 读取单个回合日志。
pub const SESSION_GET_TURN_LOG: &str = "session.get_session_turn_log";
/// 列出某回合的全部 LLM 调用摘要（不含原文）。
pub const SESSION_GET_LLM_TRACES: &str = "session.get_session_llm_traces";
/// 读取单次 LLM 调用的完整原文。
pub const SESSION_GET_LLM_TRACE: &str = "session.get_session_llm_trace";

/// 列出可用模型。
pub const MODEL_LIST: &str = "model.get_models";
/// 设为默认模型。
pub const MODEL_SET_DEFAULT: &str = "model.set_default_model";
/// 读取当前默认模型。
pub const MODEL_GET_DEFAULT: &str = "model.get_default_model";

/// 列出 provider 配置状态。
pub const PROVIDER_LIST: &str = "provider.list_providers";
/// 完整配置一个 provider。
pub const PROVIDER_SETUP: &str = "provider.setup_provider";
/// 增量更新 provider 配置。
pub const PROVIDER_UPDATE: &str = "provider.update_provider_config";
/// 移除一个 provider。
pub const PROVIDER_REMOVE: &str = "provider.remove_provider";
/// 列出某 provider 的模型。
pub const PROVIDER_MODELS: &str = "provider.get_provider_models";
/// 从 provider 的 `/models` 拉取并缓存模型清单。
pub const PROVIDER_FETCH_MODELS: &str = "provider.fetch_models";
/// 按 provider 分组列出全部模型。
pub const PROVIDER_AVAILABLE_MODELS: &str = "provider.get_available_models";

/// 新建记忆。
pub const MEMORY_CREATE: &str = "memory.create_memory";
/// 列出全部记忆。
pub const MEMORY_LIST: &str = "memory.list_memories";
/// 按 id 读取记忆。
pub const MEMORY_GET: &str = "memory.get_memory";
/// 检索记忆。
pub const MEMORY_SEARCH: &str = "memory.search_memories";
/// 更新记忆。
pub const MEMORY_UPDATE: &str = "memory.update_memory";
/// 删除记忆。
pub const MEMORY_DELETE: &str = "memory.delete_memory";

/// 新建人设。
pub const PERSONA_CREATE: &str = "persona.create_persona";
/// 列出全部人设。
pub const PERSONA_LIST: &str = "persona.list_personas";
/// 按 id 读取人设。
pub const PERSONA_GET: &str = "persona.get_persona";
/// 更新人设。
pub const PERSONA_UPDATE: &str = "persona.update_persona";
/// 删除人设。
pub const PERSONA_DELETE: &str = "persona.delete_persona";
/// 解析应对消息使用的人设。
pub const PERSONA_RESOLVE: &str = "persona.resolve_persona";
/// 关联记忆到人设。
pub const PERSONA_LINK_MEMORY: &str = "persona.link_memory_to_persona";
/// 解除记忆与人设的关联。
pub const PERSONA_UNLINK_MEMORY: &str = "persona.unlink_memory_from_persona";
/// 列出人设关联的记忆。
pub const PERSONA_GET_MEMORIES: &str = "persona.get_persona_memories";
/// 绑定人设到项目。
pub const PERSONA_BIND_PROJECT: &str = "persona.bind_persona_project";
/// 解除人设与项目的绑定。
pub const PERSONA_UNBIND_PROJECT: &str = "persona.unbind_persona_project";

/// 新建提示词模板。
pub const PROMPT_CREATE: &str = "prompt.create_system_prompt";
/// 列出提示词模板。
pub const PROMPT_LIST: &str = "prompt.list_system_prompts";
/// 删除提示词模板。
pub const PROMPT_DELETE: &str = "prompt.delete_system_prompt";
/// 设为唯一默认提示词模板。
pub const PROMPT_SET_DEFAULT: &str = "prompt.set_default_system_prompt";
/// 读取默认提示词模板。
pub const PROMPT_GET_DEFAULT: &str = "prompt.get_default_system_prompt";
/// 列出全部提示词及生效正文。
pub const PROMPT_LIST_CATALOG: &str = "prompt.list_catalog";
/// 写入一层提示词覆盖。
pub const PROMPT_SAVE_OVERRIDE: &str = "prompt.save_override";
/// 删除单条提示词覆盖。
pub const PROMPT_RESET_OVERRIDE: &str = "prompt.reset_override";
/// 清空一层的全部提示词覆盖。
pub const PROMPT_RESET_ALL_OVERRIDES: &str = "prompt.reset_all_overrides";

/// 批量写入键值设置。
pub const SETTINGS_UPDATE: &str = "settings.update_settings";
/// 读取全部设置。
pub const SETTINGS_GET: &str = "settings.get_settings";

/// 列出全部项目。
pub const PROJECT_LIST: &str = "project.list_projects";
/// 新建项目。
pub const PROJECT_CREATE: &str = "project.create_project";
/// 列出项目目录文件。
pub const PROJECT_LIST_FILES: &str = "project.list_project_files";
/// 删除项目。
pub const PROJECT_DELETE: &str = "project.delete_project";
/// 列出某项目下的会话。
pub const PROJECT_SESSIONS: &str = "project.get_project_sessions";
/// 列出项目相对 HEAD 的改动文件。
pub const PROJECT_CHANGES: &str = "project.get_project_changes";
/// 输出项目单文件 diff。
pub const PROJECT_DIFF: &str = "project.get_project_diff";
/// 项目文件树。
pub const PROJECT_TREE: &str = "project.get_project_tree";
/// 按子串搜索项目文件。
pub const PROJECT_SEARCH_FILES: &str = "project.search_project_files";
/// 读取项目单文件内容。
pub const PROJECT_READ_FILE: &str = "project.read_project_file";
/// 读取项目单文件旧/新全文对。
pub const PROJECT_FILE_PAIR: &str = "project.get_project_file_pair";
/// 查询项目 Git 概览。
pub const PROJECT_GIT_STATUS: &str = "project.git_status";
/// 初始化项目 Git 仓库。
pub const PROJECT_GIT_INIT: &str = "project.git_init";
/// 列出项目分支。
pub const PROJECT_GIT_BRANCHES: &str = "project.git_branches";
/// 读取项目提交历史。
pub const PROJECT_GIT_LOG: &str = "project.git_log";
/// 提交项目工作区改动。
pub const PROJECT_GIT_COMMIT: &str = "project.git_commit";
/// 创建项目分支。
pub const PROJECT_GIT_BRANCH_CREATE: &str = "project.git_branch_create";
/// 切换项目分支。
pub const PROJECT_GIT_BRANCH_SWITCH: &str = "project.git_branch_switch";
/// 删除项目分支。
pub const PROJECT_GIT_BRANCH_DELETE: &str = "project.git_branch_delete";
/// 拉取项目远端更新。
pub const PROJECT_GIT_PULL: &str = "project.git_pull";
/// 推送项目本地提交到远端。
pub const PROJECT_GIT_PUSH: &str = "project.git_push";

/// 扫描项目运行时需求。
pub const PROJECT_ENV_SCAN: &str = "project_env.scan_project";
/// 扫描并登记项目绑定。
pub const PROJECT_ENV_ADD: &str = "project_env.add_bound_project";
/// 列出已绑定项目。
pub const PROJECT_ENV_LIST: &str = "project_env.list_bound_projects";
/// 移除项目绑定。
pub const PROJECT_ENV_REMOVE: &str = "project_env.remove_bound_project";
/// 同步项目运行时版本。
pub const PROJECT_ENV_SYNC: &str = "project_env.sync_project";

/// 列出当前生效的 agent 定义（设置页展示）。
pub const AGENTS_LIST: &str = "agents.list_agents";

/// 取消某个子会话上仍在跑的 subagent 任务。
pub const SUBAGENT_CANCEL: &str = "subagent.cancel";

/// 检测 skills 运行环境。
pub const SKILLS_ENV: &str = "skills.get_skills_env";
/// 列出可安装 skills 的目标 agent。
pub const SKILLS_LIST_AGENTS: &str = "skills.list_skill_agents";
/// 列出已安装的 skills。
pub const SKILLS_LIST_INSTALLED: &str = "skills.list_installed_skills";
/// 读取某个 skill 的 SKILL.md 全文。
pub const SKILLS_GET_CONTENT: &str = "skills.get_skill_content";
/// 预览安装来源。
pub const SKILLS_PREVIEW_SOURCE: &str = "skills.preview_skill_source";
/// 扫描旧版 skills。
pub const SKILLS_DETECT_LEGACY: &str = "skills.detect_legacy_skills";
/// 迁移旧版 skills。
pub const SKILLS_IMPORT_LEGACY: &str = "skills.import_legacy_skills";
/// 安装 skills。
pub const SKILLS_INSTALL: &str = "skills.install_skills";
/// 卸载 skill。
pub const SKILLS_REMOVE: &str = "skills.remove_skill";
/// 检查 skills 更新。
pub const SKILLS_CHECK_UPDATES: &str = "skills.check_skill_updates";
/// 应用 skills 更新。
pub const SKILLS_UPDATE: &str = "skills.update_skills";
/// 列出市场热门 skills。
pub const SKILLS_MARKET_TOP: &str = "skills.list_market_top_skills";
/// 搜索市场 skills。
pub const SKILLS_MARKET_SEARCH: &str = "skills.search_market_skills";

/// 列出所有已注册工具。
pub const TOOL_LIST: &str = "tool.list_tools";
/// 启用或禁用某个工具。
pub const TOOL_TOGGLE: &str = "tool.toggle_tool";
/// 把内置工具恢复到出厂启用状态。
pub const TOOL_RESET: &str = "tool.reset_tools";
/// 回复一次工具审批请求。
pub const TOOL_RESPOND_APPROVAL: &str = "tool.respond_tool_approval";

/// 列出后台 shell 进程。
pub const SHELL_LIST_PROCESSES: &str = "shell.list_processes";
/// 结束一个后台 shell 进程。
pub const SHELL_KILL_PROCESS: &str = "shell.kill_process";

/// 重新探测全部运行时。
pub const TOOLCHAIN_LIST_RUNTIMES: &str = "toolchain.list_runtimes";
/// 读取运行时探测缓存。
pub const TOOLCHAIN_GET_CACHED_RUNTIMES: &str = "toolchain.get_cached_runtimes";
/// 重新探测指定运行时。
pub const TOOLCHAIN_REFRESH_RUNTIME: &str = "toolchain.refresh_runtime";
/// 安装指定运行时版本。
pub const TOOLCHAIN_INSTALL_RUNTIME: &str = "toolchain.install_runtime";
/// 列出可下载的运行时版本。
pub const TOOLCHAIN_LIST_AVAILABLE_VERSIONS: &str = "toolchain.list_available_versions";
/// 强制刷新版本缓存。
pub const TOOLCHAIN_REFRESH_VERSION_CACHE: &str = "toolchain.refresh_version_cache";
/// 列出已安装版本。
pub const TOOLCHAIN_LIST_INSTALLED_VERSIONS: &str = "toolchain.list_installed_versions";
/// 切换运行时版本。
pub const TOOLCHAIN_SWITCH_VERSION: &str = "toolchain.switch_runtime_version";
/// 卸载已安装版本。
pub const TOOLCHAIN_UNINSTALL_VERSION: &str = "toolchain.uninstall_runtime_version";
/// 打开版本安装目录。
pub const TOOLCHAIN_OPEN_VERSION_DIR: &str = "toolchain.open_version_directory";
/// 读取运行时安装目录。
pub const TOOLCHAIN_GET_INSTALL_DIR: &str = "toolchain.get_runtime_install_dir";
/// 修改运行时安装目录。
pub const TOOLCHAIN_SET_INSTALL_DIR: &str = "toolchain.set_runtime_install_dir";
/// 检查运行时可用性。
pub const TOOLCHAIN_VALIDATE_RUNTIME: &str = "toolchain.validate_runtime";
/// 列出外部版本管理器。
pub const TOOLCHAIN_GET_VERSION_MANAGERS: &str = "toolchain.get_version_managers";
/// 设置活动版本管理器。
pub const TOOLCHAIN_SET_ACTIVE_MANAGER: &str = "toolchain.set_active_manager";
/// 读取活动版本管理器。
pub const TOOLCHAIN_GET_ACTIVE_MANAGER: &str = "toolchain.get_active_manager";
/// 安装版本管理器可执行文件。
pub const TOOLCHAIN_INSTALL_MANAGER_TOOL: &str = "toolchain.install_manager_tool";
/// 从命令推断运行时。
pub const TOOLCHAIN_SUGGEST_RUNTIME: &str = "toolchain.suggest_runtime_for_command";
/// 设置运行时默认版本。
pub const TOOLCHAIN_SET_DEFAULT: &str = "toolchain.set_runtime_default";
/// 读取运行时默认版本。
pub const TOOLCHAIN_GET_DEFAULT: &str = "toolchain.get_runtime_default";
/// 解析版本规格。
pub const TOOLCHAIN_RESOLVE_VERSION: &str = "toolchain.resolve_version";
/// 检查运行时更新。
pub const TOOLCHAIN_CHECK_UPDATES: &str = "toolchain.check_runtime_updates";
/// 检测 PATH 冲突。
pub const TOOLCHAIN_DETECT_PATH_CONFLICTS: &str = "toolchain.detect_path_conflicts";
/// 批量安装运行时。
pub const TOOLCHAIN_BATCH_INSTALL: &str = "toolchain.batch_install_runtimes";
/// 统计运行时磁盘占用。
pub const TOOLCHAIN_DISK_USAGE: &str = "toolchain.get_runtime_disk_usage";

/// 列出所有 MCP 连接。
pub const MCP_LIST_CONNECTIONS: &str = "mcp.list_mcp_connections";
/// 新增 MCP server。
pub const MCP_ADD_SERVER: &str = "mcp.add_mcp_server";
/// 移除 MCP server。
pub const MCP_REMOVE_SERVER: &str = "mcp.remove_mcp_server";
/// 连接 MCP server。
pub const MCP_CONNECT_SERVER: &str = "mcp.connect_mcp_server";
/// 断开 MCP server。
pub const MCP_DISCONNECT_SERVER: &str = "mcp.disconnect_mcp_server";
/// 重启 MCP server。
pub const MCP_RESTART_SERVER: &str = "mcp.restart_mcp_server";
/// 读取 MCP server 日志。
pub const MCP_SERVER_LOGS: &str = "mcp.get_mcp_server_logs";
/// 更新 MCP 工具配置。
pub const MCP_UPDATE_TOOL_CONFIG: &str = "mcp.update_mcp_tool_config";
/// 更新 MCP 启动策略。
pub const MCP_UPDATE_STARTUP_POLICY: &str = "mcp.update_mcp_startup_policy";
/// 读取 MCP 连接统计。
pub const MCP_CONNECTION_STATS: &str = "mcp.get_mcp_connection_stats";

/// 列出全部意图领域。
pub const INTENT_LIST_DOMAINS: &str = "intent.list_intent_domains";
/// 读取当前激活领域。
pub const INTENT_GET_ACTIVE_DOMAIN: &str = "intent.get_active_intent_domain";
/// 新建意图领域。
pub const INTENT_CREATE_DOMAIN: &str = "intent.create_intent_domain";
/// 更新意图领域。
pub const INTENT_UPDATE_DOMAIN: &str = "intent.update_intent_domain";
/// 删除意图领域。
pub const INTENT_DELETE_DOMAIN: &str = "intent.delete_intent_domain";
/// 设置全局激活领域。
pub const INTENT_SET_ACTIVE_DOMAIN: &str = "intent.set_active_intent_domain";
/// 读取会话的领域绑定状态。
pub const INTENT_GET_SESSION_STATE: &str = "intent.get_session_intent_state";
/// 设置会话的领域绑定。
pub const INTENT_SET_SESSION_DOMAIN: &str = "intent.set_session_intent_domain";
/// 最近的意图路由轨迹。
pub const INTENT_RECENT_ROUTE_TRACES: &str = "intent.get_recent_route_traces";
/// 收窄指标聚合。
pub const INTENT_SCOPE_METRICS: &str = "intent.get_scope_metrics";
/// 资源使用反馈聚合。
pub const INTENT_SCOPE_USAGE: &str = "intent.get_scope_usage";
/// 列出领域下的意图。
pub const INTENT_LIST: &str = "intent.list_intents";
/// 按 id 读取意图。
pub const INTENT_GET: &str = "intent.get_intent";
/// 新建意图。
pub const INTENT_CREATE: &str = "intent.create_intent";
/// 更新意图。
pub const INTENT_UPDATE: &str = "intent.update_intent";
/// 删除意图。
pub const INTENT_DELETE: &str = "intent.delete_intent";
/// 启用或禁用意图。
pub const INTENT_SET_ENABLED: &str = "intent.set_intent_enabled";
/// 导入意图领域。
pub const INTENT_IMPORT_DOMAIN: &str = "intent.import_intent_domain";
/// 导出意图领域。
pub const INTENT_EXPORT_DOMAIN: &str = "intent.export_intent_domain";
/// 读取意图路由配置。
pub const INTENT_GET_ROUTING_CONFIG: &str = "intent.get_routing_config";
/// 更新意图路由配置。
pub const INTENT_SET_ROUTING_CONFIG: &str = "intent.set_routing_config";
/// 读取会话待答澄清。
pub const INTENT_GET_PENDING_CLARIFICATION: &str = "intent.get_pending_clarification";

/// 拆解一条消息并生成待确认计划。
pub const INTENT_PLAN_DECOMPOSE: &str = "intent_plan.decompose_message";
/// 改写待确认步骤的指令。
pub const INTENT_PLAN_UPDATE_STEP: &str = "intent_plan.update_plan_step";
/// 移除待确认步骤。
pub const INTENT_PLAN_REMOVE_STEP: &str = "intent_plan.remove_plan_step";
/// 取消待确认计划。
pub const INTENT_PLAN_CANCEL: &str = "intent_plan.cancel_plan";
/// 跳过失败的计划步骤。
pub const INTENT_PLAN_SKIP_STEP: &str = "intent_plan.skip_plan_step";
/// 重试失败的计划步骤。
pub const INTENT_PLAN_RETRY_STEP: &str = "intent_plan.retry_plan_step";

/// 执行一份已确认的计划。
pub const EXECUTION_EXECUTE_PLAN: &str = "execution.execute_plan";
/// 读取会话执行状态。
pub const EXECUTION_GET_STATUS: &str = "execution.get_execution_status";
/// 读取计划详情。
pub const EXECUTION_GET_PLAN_DETAIL: &str = "execution.get_plan_detail";

/// 列出会话摘要。
pub const LIFECYCLE_GET_SESSION_SUMMARIES: &str = "lifecycle.get_session_summaries";
/// 强制生成会话摘要。
pub const LIFECYCLE_FORCE_SUMMARY: &str = "lifecycle.force_generate_summary";
/// 读取生命周期配置。
pub const LIFECYCLE_GET_CONFIG: &str = "lifecycle.get_lifecycle_config";
/// 更新生命周期配置。
pub const LIFECYCLE_UPDATE_CONFIG: &str = "lifecycle.update_lifecycle_config";

/// 列出工作流定义。
pub const WORKFLOW_LIST: &str = "workflow.list_workflows";
/// 运行一个工作流。
pub const WORKFLOW_RUN: &str = "workflow.run_workflow";
/// 列出工作流执行记录。
pub const WORKFLOW_LIST_RUNS: &str = "workflow.list_workflow_runs";
/// 暂停工作流调度。
pub const WORKFLOW_PAUSE_SCHEDULE: &str = "workflow.pause_workflow_schedule";
/// 恢复工作流调度。
pub const WORKFLOW_RESUME_SCHEDULE: &str = "workflow.resume_workflow_schedule";
/// 读取工作流执行详情。
pub const WORKFLOW_GET_RUN_DETAIL: &str = "workflow.get_workflow_run_detail";
/// 设置工作流变量。
pub const WORKFLOW_SET_VAR: &str = "workflow.set_workflow_var";
/// 删除工作流变量。
pub const WORKFLOW_DELETE_VAR: &str = "workflow.delete_workflow_var";
/// 列出工作流变量。
pub const WORKFLOW_LIST_VARS: &str = "workflow.list_workflow_vars";
/// 设置工作流密钥。
pub const WORKFLOW_SET_SECRET: &str = "workflow.set_workflow_secret";
/// 删除工作流密钥。
pub const WORKFLOW_DELETE_SECRET: &str = "workflow.delete_workflow_secret";
/// 列出工作流密钥 key。
pub const WORKFLOW_LIST_SECRETS: &str = "workflow.list_workflow_secrets";
/// AI 生成工作流。
pub const WORKFLOW_GENERATE: &str = "workflow.generate_workflow";
