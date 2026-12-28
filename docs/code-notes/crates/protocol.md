# 代码说明：protocol

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/protocol/src/events.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 推送给客户端的进度与日志负载类型。
> 这些类型的字段即 wire 格式，前端已依赖；改动字段名要同步前端。

### 原 L7 · 文档注释
关联代码：`pub const SHELL_PROCESS_CHANGED: &str = "shell_process_changed";`

> 后台 shell 进程状态变化事件名；payload 为 `{ id, status }`。

### 原 L10 · 文档注释
关联代码：`pub const BRANCH_MERGED: &str = "branch_merged";`

> 会话分支合并回基线分支事件名；payload 含目标分支、来源分支、基线与合并提交及改动路径。

### 原 L13 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 执行日志条目（发送到前端用于调试）

### 原 L17 · 文档注释
关联代码：`pub level: String,`

> 取值：`info` | `warn` | `error` | `debug`

### 原 L19 · 文档注释
关联代码：`pub step: String,`

> 日志来源标签，例如 `model` | `planner` | `execution`

### 原 L27 · 文档注释
关联代码：`pub fn new(level: &str, step: &str, message: String) -> Self {`

> 用当前时间构造一条日志条目，`detail` 默认为空。

### 原 L38 · 文档注释
关联代码：`pub fn with_detail(mut self, detail: String) -> Self {`

> 附加结构化细节（例如错误栈或参数快照）。

## `crates/protocol/src/initialize.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> `initialize` 握手的载荷与管道命名规则。
> 客户端与服务端共用这些类型，避免两侧各写一遍字段名。字段一律可缺省，
> 便于旧客户端继续握手。

### 原 L10 · 文档注释
关联代码：`#[derive(Debug, Clone, Default, Serialize, Deserialize)]`

> 客户端在握手时提交的信息。

### 原 L13 · 文档注释
关联代码：`#[serde(default)]`

> 客户端版本，仅用于日志与诊断。

### 原 L16 · 文档注释
关联代码：`#[serde(default)]`

> 断线重连时的最后已收序号；缺省表示不补发。

### 原 L21 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 服务端握手结果。

### 原 L24 · 文档注释
关联代码：`pub protocol_version: u32,`

> 协议版本；与客户端不一致时不得继续交互。

### 原 L26 · 文档注释
关联代码：`pub server_version: String,`

> 服务端构建版本，供升级排障。

### 原 L28 · 文档注释
关联代码：`pub busy: bool,`

> 是否有进行中的回合；决定升级时能否安全终止旧 daemon。

### 原 L30 · 文档注释
关联代码：`pub last_seq: u64,`

> 事件流当前最大序号；客户端据此判断补发是否出现缺口。

### 原 L32 · 文档注释
关联代码：`#[serde(default)]`

> 服务端进程 id；旧版本或字段缺失时为 0。
> 只有确认协议版本不兼容、且服务端空闲时，客户端才会用它终止旧进程。

### 原 L40 · 文档注释
关联代码：`pub fn is_compatible(&self) -> bool {`

> 协议版本是否与本地一致。

### 原 L46 · 文档注释
关联代码：`#[cfg(windows)]`

> Windows 命名管道的固定前缀。

### 原 L50 · 文档注释
关联代码：`fn user_slug(user: &str) -> String {`

> 把用户名规整成可放进端点名的一段：小写，非字母数字折叠为 `-`。
> 空结果回落到 `default`，避免生成空 slug。

### 原 L75 · 文档注释
关联代码：`pub fn pipe_name_for(user: &str) -> String {`

> 生成指定用户的本地 IPC 端点名。
> - Windows：`\\.\pipe\agent-<slug>`（命名管道）。
> - Unix：`$XDG_RUNTIME_DIR/agent-<slug>.sock`，缺省为
>   `<temp_dir>/agent-<slug>.sock`（文件系统域套接字）。

### 原 L106 · 文档注释
关联代码：`pub fn default_pipe_name() -> String {`

> 当前用户的默认本地 IPC 端点：`pipe_name_for(<USER>)`。

## `crates/protocol/src/jsonrpc.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> JSON-RPC 2.0 信封与 NDJSON 帧。
> 与 `agent-server` 之间的每一行都是一条完整消息：请求、响应、错误或事件。
> 事件复用 JSON-RPC 的「服务端通知」形状（有 `method`、无 `id`），这样客户端
> 只需要一个解析器就能同时处理调用结果和推送。

### 原 L10 · 文档注释
关联代码：`pub mod codes {`

> 协议规定的错误码。

### 原 L12 · 文档注释
关联代码：`pub const PARSE_ERROR: i64 = -32700;`

> 帧不是合法 JSON。

### 原 L14 · 文档注释
关联代码：`pub const INVALID_REQUEST: i64 = -32600;`

> 帧形状不合法（缺字段、类型错误、`jsonrpc` 版本不对）。

### 原 L16 · 文档注释
关联代码：`pub const METHOD_NOT_FOUND: i64 = -32601;`

> 方法名未注册。

### 原 L18 · 文档注释
关联代码：`pub const INVALID_PARAMS: i64 = -32602;`

> 参数不符合方法签名。

### 原 L20 · 文档注释
关联代码：`pub const INTERNAL: i64 = -32603;`

> 服务端内部故障。

### 原 L22 · 文档注释
关联代码：`pub const BUSY: i64 = 1001;`

> 会话已有进行中的回合。

### 原 L24 · 文档注释
关联代码：`pub const UNIMPLEMENTED: i64 = 1002;`

> 方法已声明但尚未实现。

### 原 L28 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 客户端发起的一次调用。

### 原 L31 · 文档注释
关联代码：`pub id: u64,`

> 调用方生成的递增 id，用于匹配响应。

### 原 L33 · 文档注释
关联代码：`pub method: String,`

> 方法名，取值见 [`crate::methods`]。

### 原 L35 · 文档注释
关联代码：`#[serde(default)]`

> 方法参数；无参数时为 `{}`。

### 原 L40 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 调用失败时返回的错误体。

### 原 L43 · 文档注释
关联代码：`pub code: i64,`

> 见 [`codes`]。

### 原 L45 · 文档注释
关联代码：`pub message: String,`

> 可直接展示的错误描述。

### 原 L47 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 结构化补充信息，可选。

### 原 L61 · 文档注释
关联代码：`pub fn new(code: i64, message: impl Into<String>) -> Self {`

> 用错误码与描述构造。

### 原 L70 · 文档注释
关联代码：`pub fn with_data(mut self, data: Value) -> Self {`

> 附加结构化数据。

### 原 L77 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 服务端推送的一条业务事件。

### 原 L80 · 文档注释
关联代码：`pub topic: String,`

> 事件主题（与 Tauri 时代的事件名一致）。

### 原 L82 · 文档注释
关联代码：`pub seq: u64,`

> 同一进程内单调递增，用于客户端检测丢帧。

### 原 L84 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 归属会话，可选。

### 原 L87 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 归属回合，可选。

### 原 L90 · 文档注释
关联代码：`pub payload: Value,`

> 业务负载，原样透传。

### 原 L94 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq)]`

> 一帧 NDJSON 消息。

### 原 L97 · 文档注释
关联代码：`Request(Request),`

> 客户端调用。

### 原 L99 · 文档注释
关联代码：`Response {`

> 调用成功结果。

### 原 L101 · 文档注释
关联代码：`id: u64,`

> 对应的请求 id。

### 原 L103 · 文档注释
关联代码：`result: Value,`

> 方法返回值。

### 原 L106 · 文档注释
关联代码：`Error {`

> 调用失败结果。

### 原 L108 · 文档注释
关联代码：`id: u64,`

> 对应的请求 id。

### 原 L110 · 文档注释
关联代码：`error: RpcError,`

> 错误体。

### 原 L113 · 文档注释
关联代码：`Event(EventFrame),`

> 服务端推送。

### 原 L118 · 文档注释
关联代码：`pub fn to_value(&self) -> Value {`

> 序列化成 JSON 值（NDJSON 的一行）。

### 原 L151 · 文档注释
关联代码：`pub const EVENT_METHOD: &str = "event";`

> 事件通知使用的方法名。

### 原 L154 · 文档注释
关联代码：`pub fn encode(msg: &Message) -> String {`

> 把一帧消息编码成单行 JSON。
> 序列化结果不会包含裸换行（JSON 字符串里的换行会被转义），因此可以直接
> 按行写入 stdout / 管道。

### 原 L164 · 文档注释
关联代码：`pub fn decode(line: &str) -> Result<Message, RpcError> {`

> 从一行 JSON 解码出一帧消息。
> 解析失败映射为 [`codes::PARSE_ERROR`]，形状不合法映射为
> [`codes::INVALID_REQUEST`]。

## `crates/protocol/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod events;`

> 客户端与 agent-server 之间的协议类型。
> 本 crate 不依赖任何项目内 crate，也不依赖 tauri。

### 原 L10 · 文档注释
关联代码：`pub const PROTOCOL_VERSION: u32 = 1;`

> 协议版本。任何破坏性改动都要 +1。

## `crates/protocol/src/methods.rs`

### 原 L1 · 模块文档
关联代码：`pub const INITIALIZE: &str = "initialize";`

> 服务端方法名常量。
> 客户端与 `agent-server` 都用这里的字符串，避免两侧各写一遍字面量后漂移。

### 原 L5 · 文档注释
关联代码：`pub const INITIALIZE: &str = "initialize";`

> 握手：交换协议版本与服务端能力。

### 原 L7 · 文档注释
关联代码：`pub const SESSION_CREATE: &str = "session.create_session";`

> 新建会话。

### 原 L9 · 文档注释
关联代码：`pub const SESSION_LIST: &str = "session.list_sessions";`

> 列出会话。

### 原 L11 · 文档注释
关联代码：`pub const SESSION_LIST_CHILDREN: &str = "session.list_children";`

> 列出某个父会话的全部子会话。

### 原 L13 · 文档注释
关联代码：`pub const SESSION_SEND: &str = "session.send_message_stream";`

> 发送消息并流式接收回合。

### 原 L15 · 文档注释
关联代码：`pub const SESSION_CANCEL: &str = "session.cancel";`

> 取消正在进行的回合。

### 原 L17 · 文档注释
关联代码：`pub const SESSION_GET: &str = "session.get_session";`

> 读取单个会话。

### 原 L19 · 文档注释
关联代码：`pub const SESSION_DELETE: &str = "session.delete_session";`

> 删除会话。

### 原 L21 · 文档注释
关联代码：`pub const SESSION_ARCHIVE: &str = "session.archive_session";`

> 归档会话。

### 原 L23 · 文档注释
关联代码：`pub const SESSION_GIT_STATUS: &str = "session.git_status";`

> 查询会话 worktree 的 Git 状态。

### 原 L25 · 文档注释
关联代码：`pub const SESSION_DELETE_PREFLIGHT: &str = "session.delete_preflight";`

> 删除会话前的风险预检。

### 原 L27 · 文档注释
关联代码：`pub const SESSION_UPDATE_TITLE: &str = "session.update_session_title";`

> 修改会话标题。

### 原 L29 · 文档注释
关联代码：`pub const SESSION_UPDATE_MODEL: &str = "session.update_session_model";`

> 修改会话模型。

### 原 L31 · 文档注释
关联代码：`pub const SESSION_UPDATE_CONFIG: &str = "session.update_session_config";`

> 修改会话附加配置。

### 原 L33 · 文档注释
关联代码：`pub const SESSION_UPDATE_TASK_MODE: &str = "session.update_session_task_mode";`

> 修改会话任务模式（auto / todo / dag）。

### 原 L35 · 文档注释
关联代码：`pub const SESSION_GET_TASK_STATE: &str = "session.get_session_task_state";`

> 读取会话当前任务状态。

### 原 L37 · 文档注释
关联代码：`pub const SESSION_CLEAR: &str = "session.clear_session";`

> 清空会话消息。

### 原 L39 · 文档注释
关联代码：`pub const SESSION_SEND_MESSAGE: &str = "session.send_message";`

> 同步发送消息并等待完整回合。

### 原 L41 · 文档注释
关联代码：`pub const SESSION_GET_MESSAGES: &str = "session.get_messages";`

> 读取会话消息。

### 原 L43 · 文档注释
关联代码：`pub const SESSION_GET_REQUEST_CONTEXT: &str = "session.get_request_context";`

> 读取上一次请求上下文。

### 原 L45 · 文档注释
关联代码：`pub const SESSION_GET_TURN_LOGS: &str = "session.get_session_turn_logs";`

> 列出会话历史回合。

### 原 L47 · 文档注释
关联代码：`pub const SESSION_GET_TURN_LOG: &str = "session.get_session_turn_log";`

> 读取单个回合日志。

### 原 L49 · 文档注释
关联代码：`pub const SESSION_GET_LLM_TRACES: &str = "session.get_session_llm_traces";`

> 列出某回合的全部 LLM 调用摘要（不含原文）。

### 原 L51 · 文档注释
关联代码：`pub const SESSION_GET_LLM_TRACE: &str = "session.get_session_llm_trace";`

> 读取单次 LLM 调用的完整原文。

### 原 L54 · 文档注释
关联代码：`pub const MODEL_LIST: &str = "model.get_models";`

> 列出可用模型。

### 原 L56 · 文档注释
关联代码：`pub const MODEL_SET_DEFAULT: &str = "model.set_default_model";`

> 设为默认模型。

### 原 L58 · 文档注释
关联代码：`pub const MODEL_GET_DEFAULT: &str = "model.get_default_model";`

> 读取当前默认模型。

### 原 L61 · 文档注释
关联代码：`pub const PROVIDER_LIST: &str = "provider.list_providers";`

> 列出 provider 配置状态。

### 原 L63 · 文档注释
关联代码：`pub const PROVIDER_SETUP: &str = "provider.setup_provider";`

> 完整配置一个 provider。

### 原 L65 · 文档注释
关联代码：`pub const PROVIDER_UPDATE: &str = "provider.update_provider_config";`

> 增量更新 provider 配置。

### 原 L67 · 文档注释
关联代码：`pub const PROVIDER_REMOVE: &str = "provider.remove_provider";`

> 移除一个 provider。

### 原 L69 · 文档注释
关联代码：`pub const PROVIDER_MODELS: &str = "provider.get_provider_models";`

> 列出某 provider 的模型。

### 原 L71 · 文档注释
关联代码：`pub const PROVIDER_FETCH_MODELS: &str = "provider.fetch_models";`

> 从 provider 的 `/models` 拉取并缓存模型清单。

### 原 L73 · 文档注释
关联代码：`pub const PROVIDER_AVAILABLE_MODELS: &str = "provider.get_available_models";`

> 按 provider 分组列出全部模型。

### 原 L76 · 文档注释
关联代码：`pub const MEMORY_GET_CONFIG: &str = "memory.get_memory_config";`

> 读取记忆配置。

### 原 L78 · 文档注释
关联代码：`pub const MEMORY_UPDATE_CONFIG: &str = "memory.update_memory_config";`

> 更新记忆配置。

### 原 L80 · 文档注释
关联代码：`pub const MEMORY_READ_FILE: &str = "memory.read_memory_file";`

> 读取记忆文件。

### 原 L82 · 文档注释
关联代码：`pub const MEMORY_WRITE_FILE: &str = "memory.write_memory_file";`

> 写入记忆文件。

### 原 L85 · 文档注释
关联代码：`pub const PERSONA_CREATE: &str = "persona.create_persona";`

> 新建人设。

### 原 L87 · 文档注释
关联代码：`pub const PERSONA_LIST: &str = "persona.list_personas";`

> 列出全部人设。

### 原 L89 · 文档注释
关联代码：`pub const PERSONA_GET: &str = "persona.get_persona";`

> 按 id 读取人设。

### 原 L91 · 文档注释
关联代码：`pub const PERSONA_UPDATE: &str = "persona.update_persona";`

> 更新人设。

### 原 L93 · 文档注释
关联代码：`pub const PERSONA_DELETE: &str = "persona.delete_persona";`

> 删除人设。

### 原 L95 · 文档注释
关联代码：`pub const PERSONA_RESOLVE: &str = "persona.resolve_persona";`

> 解析应对消息使用的人设。

### 原 L97 · 文档注释
关联代码：`pub const PERSONA_BIND_PROJECT: &str = "persona.bind_persona_project";`

> 绑定人设到项目。

### 原 L99 · 文档注释
关联代码：`pub const PERSONA_UNBIND_PROJECT: &str = "persona.unbind_persona_project";`

> 解除人设与项目的绑定。

### 原 L102 · 文档注释
关联代码：`pub const PROMPT_CREATE: &str = "prompt.create_system_prompt";`

> 新建提示词模板。

### 原 L104 · 文档注释
关联代码：`pub const PROMPT_LIST: &str = "prompt.list_system_prompts";`

> 列出提示词模板。

### 原 L106 · 文档注释
关联代码：`pub const PROMPT_DELETE: &str = "prompt.delete_system_prompt";`

> 删除提示词模板。

### 原 L108 · 文档注释
关联代码：`pub const PROMPT_SET_DEFAULT: &str = "prompt.set_default_system_prompt";`

> 设为唯一默认提示词模板。

### 原 L110 · 文档注释
关联代码：`pub const PROMPT_GET_DEFAULT: &str = "prompt.get_default_system_prompt";`

> 读取默认提示词模板。

### 原 L112 · 文档注释
关联代码：`pub const PROMPT_LIST_CATALOG: &str = "prompt.list_catalog";`

> 列出全部提示词及生效正文。

### 原 L114 · 文档注释
关联代码：`pub const PROMPT_SAVE_OVERRIDE: &str = "prompt.save_override";`

> 写入一层提示词覆盖。

### 原 L116 · 文档注释
关联代码：`pub const PROMPT_RESET_OVERRIDE: &str = "prompt.reset_override";`

> 删除单条提示词覆盖。

### 原 L118 · 文档注释
关联代码：`pub const PROMPT_RESET_ALL_OVERRIDES: &str = "prompt.reset_all_overrides";`

> 清空一层的全部提示词覆盖。

### 原 L121 · 文档注释
关联代码：`pub const SETTINGS_UPDATE: &str = "settings.update_settings";`

> 批量写入键值设置。

### 原 L123 · 文档注释
关联代码：`pub const SETTINGS_GET: &str = "settings.get_settings";`

> 读取全部设置。

### 原 L126 · 文档注释
关联代码：`pub const PROJECT_LIST: &str = "project.list_projects";`

> 列出全部项目。

### 原 L128 · 文档注释
关联代码：`pub const PROJECT_CREATE: &str = "project.create_project";`

> 新建项目。

### 原 L130 · 文档注释
关联代码：`pub const PROJECT_LIST_FILES: &str = "project.list_project_files";`

> 列出项目目录文件。

### 原 L132 · 文档注释
关联代码：`pub const PROJECT_DELETE: &str = "project.delete_project";`

> 删除项目。

### 原 L134 · 文档注释
关联代码：`pub const PROJECT_SESSIONS: &str = "project.get_project_sessions";`

> 列出某项目下的会话。

### 原 L136 · 文档注释
关联代码：`pub const PROJECT_CHANGES: &str = "project.get_project_changes";`

> 列出项目相对 HEAD 的改动文件。

### 原 L138 · 文档注释
关联代码：`pub const PROJECT_DIFF: &str = "project.get_project_diff";`

> 输出项目单文件 diff。

### 原 L140 · 文档注释
关联代码：`pub const PROJECT_TREE: &str = "project.get_project_tree";`

> 项目文件树。

### 原 L142 · 文档注释
关联代码：`pub const PROJECT_SEARCH_FILES: &str = "project.search_project_files";`

> 按子串搜索项目文件。

### 原 L144 · 文档注释
关联代码：`pub const PROJECT_READ_FILE: &str = "project.read_project_file";`

> 读取项目单文件内容。

### 原 L146 · 文档注释
关联代码：`pub const PROJECT_FILE_PAIR: &str = "project.get_project_file_pair";`

> 读取项目单文件旧/新全文对。

### 原 L148 · 文档注释
关联代码：`pub const PROJECT_GIT_STATUS: &str = "project.git_status";`

> 查询项目 Git 概览。

### 原 L150 · 文档注释
关联代码：`pub const PROJECT_GIT_INIT: &str = "project.git_init";`

> 初始化项目 Git 仓库。

### 原 L152 · 文档注释
关联代码：`pub const PROJECT_GIT_BRANCHES: &str = "project.git_branches";`

> 列出项目分支。

### 原 L154 · 文档注释
关联代码：`pub const PROJECT_GIT_LOG: &str = "project.git_log";`

> 读取项目提交历史。

### 原 L156 · 文档注释
关联代码：`pub const PROJECT_GIT_COMMIT: &str = "project.git_commit";`

> 提交项目工作区改动。

### 原 L158 · 文档注释
关联代码：`pub const PROJECT_GIT_BRANCH_CREATE: &str = "project.git_branch_create";`

> 创建项目分支。

### 原 L160 · 文档注释
关联代码：`pub const PROJECT_GIT_BRANCH_SWITCH: &str = "project.git_branch_switch";`

> 切换项目分支。

### 原 L162 · 文档注释
关联代码：`pub const PROJECT_GIT_BRANCH_DELETE: &str = "project.git_branch_delete";`

> 删除项目分支。

### 原 L164 · 文档注释
关联代码：`pub const PROJECT_GIT_PULL: &str = "project.git_pull";`

> 拉取项目远端更新。

### 原 L166 · 文档注释
关联代码：`pub const PROJECT_GIT_PUSH: &str = "project.git_push";`

> 推送项目本地提交到远端。

### 原 L169 · 文档注释
关联代码：`pub const PROJECT_ENV_SCAN: &str = "project_env.scan_project";`

> 扫描项目运行时需求。

### 原 L171 · 文档注释
关联代码：`pub const PROJECT_ENV_ADD: &str = "project_env.add_bound_project";`

> 扫描并登记项目绑定。

### 原 L173 · 文档注释
关联代码：`pub const PROJECT_ENV_LIST: &str = "project_env.list_bound_projects";`

> 列出已绑定项目。

### 原 L175 · 文档注释
关联代码：`pub const PROJECT_ENV_REMOVE: &str = "project_env.remove_bound_project";`

> 移除项目绑定。

### 原 L177 · 文档注释
关联代码：`pub const PROJECT_ENV_SYNC: &str = "project_env.sync_project";`

> 同步项目运行时版本。

### 原 L180 · 文档注释
关联代码：`pub const AGENTS_LIST: &str = "agents.list_agents";`

> 列出当前生效的 agent 定义（设置页展示）。

### 原 L182 · 文档注释
关联代码：`pub const AGENTS_GET: &str = "agents.get_agent";`

> 读取单个 agent 定义的完整信息与磁盘原文。

### 原 L184 · 文档注释
关联代码：`pub const AGENTS_SAVE: &str = "agents.save_agent";`

> 保存 agent 定义（表单字段或源码原文）。

### 原 L186 · 文档注释
关联代码：`pub const AGENTS_DELETE: &str = "agents.delete_agent";`

> 删除指定来源的 agent 定义。

### 原 L188 · 文档注释
关联代码：`pub const AGENTS_RENDER: &str = "agents.render_agent";`

> 把表单字段渲染为 Markdown 原文（无副作用）。

### 原 L190 · 文档注释
关联代码：`pub const AGENTS_PARSE: &str = "agents.parse_agent";`

> 把 Markdown 原文解析为表单字段（无副作用）。

### 原 L193 · 文档注释
关联代码：`pub const SUBAGENT_CANCEL: &str = "subagent.cancel";`

> 取消某个子会话上仍在跑的 subagent 任务。

### 原 L196 · 文档注释
关联代码：`pub const SKILLS_ENV: &str = "skills.get_skills_env";`

> 检测 skills 运行环境。

### 原 L198 · 文档注释
关联代码：`pub const SKILLS_LIST_AGENTS: &str = "skills.list_skill_agents";`

> 列出可安装 skills 的目标 agent。

### 原 L200 · 文档注释
关联代码：`pub const SKILLS_LIST_INSTALLED: &str = "skills.list_installed_skills";`

> 列出已安装的 skills。

### 原 L202 · 文档注释
关联代码：`pub const SKILLS_GET_CONTENT: &str = "skills.get_skill_content";`

> 读取某个 skill 的 SKILL.md 全文。

### 原 L204 · 文档注释
关联代码：`pub const SKILLS_PREVIEW_SOURCE: &str = "skills.preview_skill_source";`

> 预览安装来源。

### 原 L206 · 文档注释
关联代码：`pub const SKILLS_DETECT_LEGACY: &str = "skills.detect_legacy_skills";`

> 扫描旧版 skills。

### 原 L208 · 文档注释
关联代码：`pub const SKILLS_IMPORT_LEGACY: &str = "skills.import_legacy_skills";`

> 迁移旧版 skills。

### 原 L210 · 文档注释
关联代码：`pub const SKILLS_INSTALL: &str = "skills.install_skills";`

> 安装 skills。

### 原 L212 · 文档注释
关联代码：`pub const SKILLS_REMOVE: &str = "skills.remove_skill";`

> 卸载 skill。

### 原 L214 · 文档注释
关联代码：`pub const SKILLS_CHECK_UPDATES: &str = "skills.check_skill_updates";`

> 检查 skills 更新。

### 原 L216 · 文档注释
关联代码：`pub const SKILLS_UPDATE: &str = "skills.update_skills";`

> 应用 skills 更新。

### 原 L218 · 文档注释
关联代码：`pub const SKILLS_MARKET_TOP: &str = "skills.list_market_top_skills";`

> 列出市场热门 skills。

### 原 L220 · 文档注释
关联代码：`pub const SKILLS_MARKET_SEARCH: &str = "skills.search_market_skills";`

> 搜索市场 skills。

### 原 L223 · 文档注释
关联代码：`pub const TOOL_LIST: &str = "tool.list_tools";`

> 列出所有已注册工具。

### 原 L225 · 文档注释
关联代码：`pub const TOOL_TOGGLE: &str = "tool.toggle_tool";`

> 启用或禁用某个工具。

### 原 L227 · 文档注释
关联代码：`pub const TOOL_RESET: &str = "tool.reset_tools";`

> 把内置工具恢复到出厂启用状态。

### 原 L229 · 文档注释
关联代码：`pub const TOOL_RESPOND_APPROVAL: &str = "tool.respond_tool_approval";`

> 回复一次工具审批请求。

### 原 L231 · 文档注释
关联代码：`pub const CLARIFICATION_RESPOND: &str = "clarification.respond";`

> 回复一次澄清请求。

### 原 L233 · 文档注释
关联代码：`pub const CLARIFICATION_LIST_PENDING: &str = "clarification.list_pending";`

> 列出某会话尚未回答的澄清请求（供前端刷新后重放）。

### 原 L235 · 文档注释
关联代码：`pub const CLARIFICATION_GET_PENDING: &str = "clarification.get_pending";`

> 读取会话当前待答澄清；没有时返回 `null`。

### 原 L238 · 文档注释
关联代码：`pub const SHELL_LIST_PROCESSES: &str = "shell.list_processes";`

> 列出后台 shell 进程。

### 原 L240 · 文档注释
关联代码：`pub const SHELL_KILL_PROCESS: &str = "shell.kill_process";`

> 结束一个后台 shell 进程。

### 原 L243 · 文档注释
关联代码：`pub const TOOLCHAIN_LIST_RUNTIMES: &str = "toolchain.list_runtimes";`

> 重新探测全部运行时。

### 原 L245 · 文档注释
关联代码：`pub const TOOLCHAIN_GET_CACHED_RUNTIMES: &str = "toolchain.get_cached_runtimes";`

> 读取运行时探测缓存。

### 原 L247 · 文档注释
关联代码：`pub const TOOLCHAIN_REFRESH_RUNTIME: &str = "toolchain.refresh_runtime";`

> 重新探测指定运行时。

### 原 L249 · 文档注释
关联代码：`pub const TOOLCHAIN_INSTALL_RUNTIME: &str = "toolchain.install_runtime";`

> 安装指定运行时版本。

### 原 L251 · 文档注释
关联代码：`pub const TOOLCHAIN_LIST_AVAILABLE_VERSIONS: &str = "toolchain.list_available_versions";`

> 列出可下载的运行时版本。

### 原 L253 · 文档注释
关联代码：`pub const TOOLCHAIN_REFRESH_VERSION_CACHE: &str = "toolchain.refresh_version_cache";`

> 强制刷新版本缓存。

### 原 L255 · 文档注释
关联代码：`pub const TOOLCHAIN_LIST_INSTALLED_VERSIONS: &str = "toolchain.list_installed_versions";`

> 列出已安装版本。

### 原 L257 · 文档注释
关联代码：`pub const TOOLCHAIN_SWITCH_VERSION: &str = "toolchain.switch_runtime_version";`

> 切换运行时版本。

### 原 L259 · 文档注释
关联代码：`pub const TOOLCHAIN_UNINSTALL_VERSION: &str = "toolchain.uninstall_runtime_version";`

> 卸载已安装版本。

### 原 L261 · 文档注释
关联代码：`pub const TOOLCHAIN_OPEN_VERSION_DIR: &str = "toolchain.open_version_directory";`

> 打开版本安装目录。

### 原 L263 · 文档注释
关联代码：`pub const TOOLCHAIN_GET_INSTALL_DIR: &str = "toolchain.get_runtime_install_dir";`

> 读取运行时安装目录。

### 原 L265 · 文档注释
关联代码：`pub const TOOLCHAIN_SET_INSTALL_DIR: &str = "toolchain.set_runtime_install_dir";`

> 修改运行时安装目录。

### 原 L267 · 文档注释
关联代码：`pub const TOOLCHAIN_VALIDATE_RUNTIME: &str = "toolchain.validate_runtime";`

> 检查运行时可用性。

### 原 L269 · 文档注释
关联代码：`pub const TOOLCHAIN_GET_VERSION_MANAGERS: &str = "toolchain.get_version_managers";`

> 列出外部版本管理器。

### 原 L271 · 文档注释
关联代码：`pub const TOOLCHAIN_SET_ACTIVE_MANAGER: &str = "toolchain.set_active_manager";`

> 设置活动版本管理器。

### 原 L273 · 文档注释
关联代码：`pub const TOOLCHAIN_GET_ACTIVE_MANAGER: &str = "toolchain.get_active_manager";`

> 读取活动版本管理器。

### 原 L275 · 文档注释
关联代码：`pub const TOOLCHAIN_INSTALL_MANAGER_TOOL: &str = "toolchain.install_manager_tool";`

> 安装版本管理器可执行文件。

### 原 L277 · 文档注释
关联代码：`pub const TOOLCHAIN_SUGGEST_RUNTIME: &str = "toolchain.suggest_runtime_for_command";`

> 从命令推断运行时。

### 原 L279 · 文档注释
关联代码：`pub const TOOLCHAIN_SET_DEFAULT: &str = "toolchain.set_runtime_default";`

> 设置运行时默认版本。

### 原 L281 · 文档注释
关联代码：`pub const TOOLCHAIN_GET_DEFAULT: &str = "toolchain.get_runtime_default";`

> 读取运行时默认版本。

### 原 L283 · 文档注释
关联代码：`pub const TOOLCHAIN_RESOLVE_VERSION: &str = "toolchain.resolve_version";`

> 解析版本规格。

### 原 L285 · 文档注释
关联代码：`pub const TOOLCHAIN_CHECK_UPDATES: &str = "toolchain.check_runtime_updates";`

> 检查运行时更新。

### 原 L287 · 文档注释
关联代码：`pub const TOOLCHAIN_DETECT_PATH_CONFLICTS: &str = "toolchain.detect_path_conflicts";`

> 检测 PATH 冲突。

### 原 L289 · 文档注释
关联代码：`pub const TOOLCHAIN_BATCH_INSTALL: &str = "toolchain.batch_install_runtimes";`

> 批量安装运行时。

### 原 L291 · 文档注释
关联代码：`pub const TOOLCHAIN_DISK_USAGE: &str = "toolchain.get_runtime_disk_usage";`

> 统计运行时磁盘占用。

### 原 L294 · 文档注释
关联代码：`pub const MCP_LIST_CONNECTIONS: &str = "mcp.list_mcp_connections";`

> 列出所有 MCP 连接。

### 原 L296 · 文档注释
关联代码：`pub const MCP_ADD_SERVER: &str = "mcp.add_mcp_server";`

> 新增 MCP server。

### 原 L298 · 文档注释
关联代码：`pub const MCP_REMOVE_SERVER: &str = "mcp.remove_mcp_server";`

> 移除 MCP server。

### 原 L300 · 文档注释
关联代码：`pub const MCP_CONNECT_SERVER: &str = "mcp.connect_mcp_server";`

> 连接 MCP server。

### 原 L302 · 文档注释
关联代码：`pub const MCP_DISCONNECT_SERVER: &str = "mcp.disconnect_mcp_server";`

> 断开 MCP server。

### 原 L304 · 文档注释
关联代码：`pub const MCP_RESTART_SERVER: &str = "mcp.restart_mcp_server";`

> 重启 MCP server。

### 原 L306 · 文档注释
关联代码：`pub const MCP_SERVER_LOGS: &str = "mcp.get_mcp_server_logs";`

> 读取 MCP server 日志。

### 原 L308 · 文档注释
关联代码：`pub const MCP_UPDATE_TOOL_CONFIG: &str = "mcp.update_mcp_tool_config";`

> 更新 MCP 工具配置。

### 原 L310 · 文档注释
关联代码：`pub const MCP_UPDATE_STARTUP_POLICY: &str = "mcp.update_mcp_startup_policy";`

> 更新 MCP 启动策略。

### 原 L312 · 文档注释
关联代码：`pub const MCP_CONNECTION_STATS: &str = "mcp.get_mcp_connection_stats";`

> 读取 MCP 连接统计。

### 原 L315 · 文档注释
关联代码：`pub const LIFECYCLE_GET_SESSION_SUMMARIES: &str = "lifecycle.get_session_summaries";`

> 列出会话摘要。

### 原 L317 · 文档注释
关联代码：`pub const LIFECYCLE_FORCE_SUMMARY: &str = "lifecycle.force_generate_summary";`

> 强制生成会话摘要。

### 原 L319 · 文档注释
关联代码：`pub const LIFECYCLE_GET_CONFIG: &str = "lifecycle.get_lifecycle_config";`

> 读取生命周期配置。

### 原 L321 · 文档注释
关联代码：`pub const LIFECYCLE_UPDATE_CONFIG: &str = "lifecycle.update_lifecycle_config";`

> 更新生命周期配置。

### 原 L324 · 文档注释
关联代码：`pub const WORKFLOW_LIST: &str = "workflow.list_workflows";`

> 列出工作流定义。

### 原 L326 · 文档注释
关联代码：`pub const WORKFLOW_RUN: &str = "workflow.run_workflow";`

> 运行一个工作流。

### 原 L328 · 文档注释
关联代码：`pub const WORKFLOW_LIST_RUNS: &str = "workflow.list_workflow_runs";`

> 列出工作流执行记录。

### 原 L330 · 文档注释
关联代码：`pub const WORKFLOW_PAUSE_SCHEDULE: &str = "workflow.pause_workflow_schedule";`

> 暂停工作流调度。

### 原 L332 · 文档注释
关联代码：`pub const WORKFLOW_RESUME_SCHEDULE: &str = "workflow.resume_workflow_schedule";`

> 恢复工作流调度。

### 原 L334 · 文档注释
关联代码：`pub const WORKFLOW_GET_RUN_DETAIL: &str = "workflow.get_workflow_run_detail";`

> 读取工作流执行详情。

### 原 L336 · 文档注释
关联代码：`pub const WORKFLOW_SET_VAR: &str = "workflow.set_workflow_var";`

> 设置工作流变量。

### 原 L338 · 文档注释
关联代码：`pub const WORKFLOW_DELETE_VAR: &str = "workflow.delete_workflow_var";`

> 删除工作流变量。

### 原 L340 · 文档注释
关联代码：`pub const WORKFLOW_LIST_VARS: &str = "workflow.list_workflow_vars";`

> 列出工作流变量。

### 原 L342 · 文档注释
关联代码：`pub const WORKFLOW_SET_SECRET: &str = "workflow.set_workflow_secret";`

> 设置工作流密钥。

### 原 L344 · 文档注释
关联代码：`pub const WORKFLOW_DELETE_SECRET: &str = "workflow.delete_workflow_secret";`

> 删除工作流密钥。

### 原 L346 · 文档注释
关联代码：`pub const WORKFLOW_LIST_SECRETS: &str = "workflow.list_workflow_secrets";`

> 列出工作流密钥 key。

### 原 L348 · 文档注释
关联代码：`pub const WORKFLOW_GENERATE: &str = "workflow.generate_workflow";`

> AI 生成工作流。

## `crates/protocol/tests/boundaries.rs`

### 原 L1 · 模块文档
关联代码：`fn manifest(name: &str) -> String {`

> 结构红线：这些约束一旦破了，Phase B 就无法进行。

## `crates/protocol/tests/initialize.rs`

### 原 L1 · 模块文档
关联代码：`use agent_protocol::initialize::{pipe_name_for, InitializeParams, InitializeResult};`

> `initialize` 载荷与管道命名的契约测试。
