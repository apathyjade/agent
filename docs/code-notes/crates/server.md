# 代码说明：server

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/server/src/connection.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 单条连接的读循环。
> stdio 与命名管道共用这一段：逐行读帧，每个请求交给独立任务处理，因此同一
> 连接上的后续请求不会被上面的回合阻塞。响应先写、补发帧后写。

### 原 L15 · 文档注释
关联代码：`pub async fn serve_stream<R>(`

> 在一条连接上服务直到对端关闭。
> 读侧关闭后立即返回，不等待已派发的请求完成；未完成任务随 `JoinSet`
> 一起中止，连接层可立刻摘除 hub 订阅。

### 原 L53 · 行注释
关联代码：`Err(error) => writer.write_line(jsonrpc::encode(&Message::Error { id: 0, error })),`

> 解析失败的帧没有可用的 id；按 JSON-RPC 惯例用 0 占位。

## `crates/server/src/dispatch.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 方法分派。
> 每个协议方法最终落到 [`agent_api`] 的同一份实现上；本层只负责解包参数、
> 把错误翻译成 JSON-RPC 错误码、以及决定是否需要写回响应。
> 分派结果用 [`Outcome`] 表达：响应与「本连接需要补发的事件」分开，调用方
> 先写响应再写补发帧，客户端因此可以先完成握手再消费事件。

### 原 L30 · 文档注释
关联代码：`#[derive(Default)]`

> 一次分派的产物。

### 原 L33 · 文档注释
关联代码：`pub response: Option<Message>,`

> 需要回给请求方的响应；非请求消息为 `None`。

### 原 L35 · 文档注释
关联代码：`pub replay: Vec<EventFrame>,`

> 握手时按 `since_seq` 补发的历史事件帧，按序号升序。

### 原 L39 · 文档注释
关联代码：`pub struct Server {`

> 服务端实例：持有装配根与事件泵。

### 原 L46 · 文档注释
关联代码：`pub fn new(state: Arc<AppState>, sink: Arc<ProtocolEventSink>) -> Self {`

> 绑定装配根与事件泵。

### 原 L51 · 文档注释
关联代码：`pub fn state(&self) -> &AppState {`

> 装配根只读视图，供方法实现使用。

### 原 L56 · 文档注释
关联代码：`pub fn sink(&self) -> &Arc<ProtocolEventSink> {`

> 事件泵，供需要写入历史的组件使用。

### 原 L61 · 文档注释
关联代码：`pub async fn handle(&self, msg: Message) -> Outcome {`

> 处理一帧消息。
> 只有请求需要响应；客户端发来的响应/事件一律忽略。

### 原 L569 · 文档注释
关联代码：`fn initialize(`

> 握手：报告协议版本、是否有回合在进行、事件流末尾序号，并按需补发。

## `crates/server/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod pipe;`

> `agent-server`：常驻 agent 进程的协议实现。
> 本 crate 不依赖 tauri，也不链接桌面端资源；它只把 [`agent_api`] 的装配根
> 接到 stdio 或本地 IPC（Windows 命名管道 / Unix 域套接字）上的 JSON-RPC 帧流。

## `crates/server/src/main.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> `agent-server` 入口：NDJSON + JSON-RPC 上的常驻 agent。
> 两种传输后端：`--stdio` 给测试与编辑器嵌入用，`--pipe` 给常驻 daemon 用
> （Windows 命名管道 / Unix 域套接字，经 `interprocess` 统一）。
> stdout 只在 stdio 模式下是协议通道，日志与诊断一律走 stderr。
> 退出码：`2` 参数错误或传输不可用，`3` 同名端点已被占用。抢占端点发生在
> 打开数据库之前，因此第二个实例不会碰同一个 SQLite 文件。

### 原 L31 · 文档注释
关联代码：`#[arg(long, conflicts_with = "pipe")]`

> 使用 stdin/stdout 通信。

### 原 L34 · 文档注释
关联代码：`#[arg(long, value_name = "NAME")]`

> 监听本地 IPC 端点 `<NAME>`（Windows 命名管道 / Unix socket 路径）。

### 原 L37 · 文档注释
关联代码：`#[arg(long)]`

> 启动后运行后台初始化；`--pipe` 默认开启，`--stdio` 默认关闭。

### 原 L40 · 文档注释
关联代码：`#[arg(long, value_name = "DIR")]`

> 数据根目录；实际数据在 `<DIR>/agent`。

### 原 L43 · 文档注释
关联代码：`#[arg(long, value_name = "DIR")]`

> 配置根目录；实际配置在 `<DIR>/agent`。

### 原 L46 · 文档注释
关联代码：`#[arg(long, value_name = "DIR")]`

> 资源目录；缺省时用可执行文件所在目录。

### 原 L89 · 文档注释
关联代码：`fn bootstrap_enabled(explicit: bool, default_on: bool) -> bool {`

> 是否运行后台初始化：`--bootstrap` 显式开启，pipe 默认开启；环境变量可强制关闭。

### 原 L97 · 文档注释
关联代码：`async fn run_stdio(paths: Paths, bootstrap: bool) -> Result<ExitCode, Box<dyn std::error::Error>> {`

> stdio 后端：一条连接，出口就是 stdout。

### 原 L105 · 行注释
关联代码：`let background = state.background.clone();`

> 退出前取消仍在跑的子代理任务，避免后台回合继续写库。

### 原 L120 · 文档注释
关联代码：`async fn run_pipe(`

> 本地 IPC 后端（Windows 命名管道 / Unix 域套接字）：先抢端点，再开库；抢不到直接以 3 退出。

### 原 L144 · 行注释
关联代码：`let background = state.background.clone();`

> 退出前取消仍在跑的子代理任务，避免后台回合继续写库。

### 原 L163 · 文档注释
关联代码：`fn spawn_bootstrap(state: &Arc<AppState>, enabled: bool) {`

> 后台初始化不阻塞监听：daemon 先对外可用，订阅与探测在后台完成。

### 原 L174 · 文档注释
关联代码：`fn resolve_paths(args: &Args) -> Paths {`

> 把 CLI 参数翻译成装配根需要的三个目录。
> `--data-dir` / `--config-dir` 是「根」，真正的数据/配置在 `<root>/agent`，
> 与桌面端 `dirs::data_dir()/agent` 的结构保持一致。

## `crates/server/src/methods/agents.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::agents::SaveAgentInput;`

> `agents.*` 方法：agent 目录的查询与管理。

### 原 L34 · 文档注释
关联代码：`pub async fn list_agents(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出当前生效的 agent 定义（内置 + 全局 + 项目）。

### 原 L40 · 文档注释
关联代码：`pub async fn get_agent(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取单个 agent 定义的完整信息与磁盘原文。

### 原 L47 · 文档注释
关联代码：`pub async fn save_agent(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 保存 agent 定义（表单字段或源码原文）。

### 原 L67 · 文档注释
关联代码：`pub async fn delete_agent(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除指定来源的 agent 定义。

### 原 L75 · 文档注释
关联代码：`pub async fn render_agent(_state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 把表单字段渲染为 Markdown 原文（无副作用）。

### 原 L82 · 文档注释
关联代码：`pub async fn parse_agent(_state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 把 Markdown 原文解析为表单字段（无副作用）。

## `crates/server/src/methods/clarification.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `clarification.*` 方法。

### 原 L10 · 文档注释
关联代码：`pub async fn list_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出某会话尚未回答的澄清请求，供前端刷新后重放。

### 原 L17 · 文档注释
关联代码：`pub async fn get_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取会话最近一条仍在澄清中的记录；没有时返回 `null`。
> 返回形状沿用旧的待答澄清 RPC：`{ question, round, max_rounds }`，
> 其中 `question` 取最近一条问答的提问。

### 原 L34 · 文档注释
关联代码：`pub async fn respond(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 回复一次澄清请求。
> `outcome` 缺失或无法解析为 [`ClarificationOutcome`] 时返回参数错误；
> 未知请求 id 的 `NotFound` 由 [`internal`] 映射为内部错误。

## `crates/server/src/methods/lifecycle.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::lifecycle::LifecycleConfig;`

> `lifecycle.*` 方法。

### 原 L10 · 文档注释
关联代码：`fn struct_field<T: serde::de::DeserializeOwned>(params: &Value, key: &str) -> Result<T, RpcError> {`

> 取指定 key 下的结构体参数。

### 原 L19 · 文档注释
关联代码：`pub async fn get_session_summaries(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出会话摘要。

### 原 L28 · 文档注释
关联代码：`pub async fn force_generate_summary(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 强制生成会话摘要。

### 原 L36 · 文档注释
关联代码：`pub async fn get_lifecycle_config(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 读取生命周期配置。

### 原 L44 · 文档注释
关联代码：`pub async fn update_lifecycle_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 更新生命周期配置。

## `crates/server/src/methods/mcp.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `mcp.*` 方法。

### 原 L12 · 文档注释
关联代码：`pub async fn list_mcp_connections(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出所有 MCP 连接。

### 原 L20 · 文档注释
关联代码：`pub async fn add_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 新增 MCP server。

### 原 L34 · 文档注释
关联代码：`pub async fn remove_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 移除 MCP server。

### 原 L42 · 文档注释
关联代码：`pub async fn connect_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 连接 MCP server。

### 原 L50 · 文档注释
关联代码：`pub async fn disconnect_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 断开 MCP server 连接。

### 原 L58 · 文档注释
关联代码：`pub async fn restart_mcp_server(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 重启 MCP server。

### 原 L66 · 文档注释
关联代码：`pub async fn get_mcp_server_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取 MCP server 日志。

### 原 L74 · 文档注释
关联代码：`pub async fn update_mcp_tool_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 更新 MCP 工具配置。

### 原 L88 · 文档注释
关联代码：`pub async fn update_mcp_startup_policy(`

> 更新 MCP 启动策略。

### 原 L117 · 文档注释
关联代码：`pub async fn get_mcp_connection_stats(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取 MCP 连接统计。

## `crates/server/src/methods/memory.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `memory.*` 方法。

### 原 L9 · 文档注释
关联代码：`pub async fn get_memory_config(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 读取记忆配置。

### 原 L15 · 文档注释
关联代码：`pub async fn update_memory_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 更新记忆配置；配置不完整或校验失败映射为参数错误。

### 原 L31 · 文档注释
关联代码：`pub async fn read_memory_file(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取全局与工作区记忆文件。

### 原 L40 · 文档注释
关联代码：`pub async fn write_memory_file(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 覆盖写指定作用域的记忆文件。

## `crates/server/src/methods/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod agents;`

> 协议方法实现。
> 每个模块把一类协议方法翻译成 [`agent_api`] 的调用；参数校验与错误码映射
> 都在这里完成，`dispatch` 只负责按方法名路由。

## `crates/server/src/methods/model.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `model.*` 方法。
> 模型清单来自 provider 缓存，这里不再提供新增/删除/更新模型的入口；
> 只保留列出与默认模型读写。

### 原 L12 · 文档注释
关联代码：`pub async fn get_models(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出可用模型。

### 原 L20 · 文档注释
关联代码：`pub async fn set_default_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 把指定 `(provider, 模型)` 设为默认模型。

### 原 L32 · 文档注释
关联代码：`pub async fn get_default_model(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 读取当前默认模型引用。

## `crates/server/src/methods/params.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::AppError;`

> JSON-RPC 参数校验的共享辅助。
> 参数缺失或类型不符统一返回 `-32602`；业务错误经 [`internal`] 映射，
> `Busy` 单独保留 `1001` 以便客户端区分「稍后重试」。

### 原 L10 · 文档注释
关联代码：`pub fn required_str(params: &Value, key: &str) -> Result<String, RpcError> {`

> 取必需字符串参数。

### 原 L19 · 文档注释
关联代码：`pub fn optional_str(params: &Value, key: &str) -> Result<Option<String>, RpcError> {`

> 取可选字符串参数；缺省与 `null` 都视为未提供。

### 原 L28 · 文档注释
关联代码：`pub fn optional_bool(params: &Value, key: &str) -> Result<Option<bool>, RpcError> {`

> 取可选布尔参数；缺省与 `null` 都视为未提供。

### 原 L37 · 文档注释
关联代码：`pub fn optional_u32(params: &Value, key: &str) -> Result<Option<u32>, RpcError> {`

> 取可选 u32 参数；缺省与 `null` 都视为未提供。

### 原 L49 · 文档注释
关联代码：`pub fn optional_string_array(params: &Value, key: &str) -> Result<Option<Vec<String>>, RpcError> {`

> 取可选字符串数组参数；缺省与 `null` 都视为未提供。

### 原 L63 · 文档注释
关联代码：`pub fn required_string_array(params: &Value, key: &str) -> Result<Vec<String>, RpcError> {`

> 取必需字符串数组参数。

### 原 L68 · 文档注释
关联代码：`pub fn optional_i64(params: &Value, key: &str) -> Result<Option<i64>, RpcError> {`

> 取可选 i64 参数；缺省与 `null` 都视为未提供。

### 原 L76 · 文档注释
关联代码：`pub fn required_bool(params: &Value, key: &str) -> Result<bool, RpcError> {`

> 取必需布尔参数。

### 原 L84 · 文档注释
关联代码：`pub fn invalid_params(key: &str) -> RpcError {`

> 构造参数错误。

### 原 L92 · 文档注释
关联代码：`pub fn internal(error: AppError) -> RpcError {`

> 业务错误 → 协议错误：忙额外保留 `1001`，其余一律内部错误。

### 原 L101 · 文档注释
关联代码：`pub fn serialization_failure(error: &serde_json::Error) -> RpcError {`

> 结果序列化失败只可能是内部缺陷。

## `crates/server/src/methods/persona.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `persona.*` 方法。

### 原 L12 · 文档注释
关联代码：`fn struct_param<T: serde::de::DeserializeOwned>(params: &Value) -> Result<T, RpcError> {`

> 反序列化 `params` 下的结构体参数；字段缺失由结构体自身默认值处理。

### 原 L21 · 文档注释
关联代码：`pub async fn create_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 新建人设。

### 原 L30 · 文档注释
关联代码：`pub async fn list_personas(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出全部人设。

### 原 L38 · 文档注释
关联代码：`pub async fn get_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 按 id 读取人设。

### 原 L46 · 文档注释
关联代码：`pub async fn update_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 更新人设。

### 原 L56 · 文档注释
关联代码：`pub async fn delete_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除人设。

### 原 L64 · 文档注释
关联代码：`pub async fn resolve_persona(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 解析应对消息使用的人设。

### 原 L77 · 文档注释
关联代码：`pub async fn bind_persona_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 绑定人设到项目。

### 原 L90 · 文档注释
关联代码：`pub async fn unbind_persona_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 解除人设与项目的绑定。

## `crates/server/src/methods/project_env.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `project_env.*` 方法。

### 原 L9 · 文档注释
关联代码：`pub async fn scan_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 扫描项目运行时需求。

### 原 L17 · 文档注释
关联代码：`pub async fn add_bound_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 扫描并登记项目绑定。

### 原 L25 · 文档注释
关联代码：`pub async fn list_bound_projects(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出已绑定项目。

### 原 L33 · 文档注释
关联代码：`pub async fn remove_bound_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 移除项目绑定。

### 原 L41 · 文档注释
关联代码：`pub async fn sync_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 同步项目运行时版本。

## `crates/server/src/methods/project.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `project.*` 方法。

### 原 L9 · 文档注释
关联代码：`pub async fn list_projects(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出全部项目。

### 原 L17 · 文档注释
关联代码：`pub async fn create_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 新建项目。

### 原 L29 · 文档注释
关联代码：`pub async fn list_project_files(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出项目目录文件。

### 原 L37 · 文档注释
关联代码：`pub async fn delete_project(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除项目。

### 原 L45 · 文档注释
关联代码：`pub async fn get_project_sessions(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出某项目下的会话。

### 原 L54 · 文档注释
关联代码：`pub async fn get_project_changes(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出项目相对 HEAD 的改动文件。

### 原 L63 · 文档注释
关联代码：`pub async fn get_project_diff(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 输出项目单文件 diff。

### 原 L75 · 文档注释
关联代码：`pub async fn get_project_tree(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 项目文件树。

### 原 L87 · 文档注释
关联代码：`pub async fn search_project_files(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 按子串搜索项目文件。

### 原 L101 · 文档注释
关联代码：`pub async fn read_project_file(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取项目单文件内容。

### 原 L113 · 文档注释
关联代码：`pub async fn get_project_file_pair(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取项目单文件旧/新全文对。

### 原 L125 · 文档注释
关联代码：`pub async fn project_git_status(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 查询项目 Git 概览。

### 原 L134 · 文档注释
关联代码：`pub async fn project_git_init(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 初始化项目 Git 仓库。

### 原 L143 · 文档注释
关联代码：`pub async fn project_git_branches(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出项目分支。

### 原 L152 · 文档注释
关联代码：`pub async fn project_git_log(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取项目提交历史。

### 原 L162 · 文档注释
关联代码：`pub async fn project_git_commit(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 提交项目工作区改动。

### 原 L172 · 文档注释
关联代码：`pub async fn project_git_branch_create(`

> 创建项目分支。

### 原 L185 · 文档注释
关联代码：`pub async fn project_git_branch_switch(`

> 切换项目分支。

### 原 L198 · 文档注释
关联代码：`pub async fn project_git_branch_delete(`

> 删除项目分支。

### 原 L211 · 文档注释
关联代码：`pub async fn project_git_pull(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 拉取项目远端更新。

### 原 L220 · 文档注释
关联代码：`pub async fn project_git_push(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 推送项目本地提交到远端。

## `crates/server/src/methods/prompt.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `prompt.*` 方法。

### 原 L9 · 文档注释
关联代码：`pub async fn create_system_prompt(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 新建提示词模板。

### 原 L21 · 文档注释
关联代码：`pub async fn list_system_prompts(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出提示词模板。

### 原 L29 · 文档注释
关联代码：`pub async fn delete_system_prompt(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除提示词模板。

### 原 L37 · 文档注释
关联代码：`pub async fn set_default_system_prompt(`

> 设为唯一默认提示词模板。

### 原 L48 · 文档注释
关联代码：`pub async fn get_default_system_prompt(`

> 读取默认提示词模板。

### 原 L59 · 文档注释
关联代码：`pub async fn list_prompt_catalog(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出全部提示词及生效正文。

### 原 L65 · 文档注释
关联代码：`pub async fn save_prompt_override(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 写入一层提示词覆盖。

### 原 L78 · 文档注释
关联代码：`pub async fn reset_prompt_override(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除单条提示词覆盖。

### 原 L87 · 文档注释
关联代码：`pub async fn reset_all_prompt_overrides(`

> 清空一层的全部提示词覆盖。

### 原 L98 · 文档注释
关联代码：`fn parse_scope(params: &Value) -> Result<agent_core::prompts::OverrideScope, RpcError> {`

> 解析 `scope` 参数（`global` / `project`）。

### 原 L104 · 文档注释
关联代码：`fn prompt_failure(error: agent_core::prompts::PromptError) -> RpcError {`

> 提示词错误一律按参数错误返回：调用方给错 id 或空正文。

## `crates/server/src/methods/provider.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> `provider.*` 方法。

### 原 L15 · 文档注释
关联代码：`fn optional_serde<T: serde::de::DeserializeOwned>(`

> 取可选参数并按 serde 反序列化为目标类型；缺省与 `null` 视为未提供。

### 原 L28 · 文档注释
关联代码：`fn optional_client(params: &Value) -> Result<Option<ClientKind>, RpcError> {`

> 解析可选的协议族参数。

### 原 L33 · 文档注释
关联代码：`fn optional_headers(params: &Value) -> Result<Option<BTreeMap<String, String>>, RpcError> {`

> 解析可选的附加请求头。

### 原 L38 · 文档注释
关联代码：`fn optional_models(params: &Value) -> Result<Option<Vec<ProviderModelInput>>, RpcError> {`

> 解析可选的手填模型清单。

### 原 L43 · 文档注释
关联代码：`pub async fn list_providers(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出所有内置 provider 的配置状态。

### 原 L51 · 文档注释
关联代码：`pub async fn setup_provider(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 完整配置一个 provider。

### 原 L69 · 文档注释
关联代码：`pub async fn update_provider_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 增量更新 provider 配置。

### 原 L87 · 文档注释
关联代码：`pub async fn remove_provider(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 移除一个 provider。

### 原 L95 · 文档注释
关联代码：`pub async fn get_provider_models(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出某 provider 在配置中登记的全部模型。

### 原 L103 · 文档注释
关联代码：`pub async fn fetch_models(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 从 provider 的 `/models` 拉取并缓存模型清单。

### 原 L112 · 文档注释
关联代码：`pub async fn get_available_models(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 按 provider 分组返回配置中的全部模型。

## `crates/server/src/methods/session.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `session.*` 方法。
> 参数校验集中在这里：缺失或类型不符统一返回 `-32602`；业务错误经
> [`internal`] 映射，`Busy` 单独保留 `1001` 以便客户端区分「稍后重试」。

### 原 L11 · 文档注释
关联代码：`pub async fn create_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 新建会话。

### 原 L28 · 文档注释
关联代码：`pub async fn list_sessions(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出会话。

### 原 L41 · 文档注释
关联代码：`pub async fn list_children(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出某个父会话的全部子会话（含运行状态）。

### 原 L51 · 文档注释
关联代码：`pub async fn send_message_stream(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 发送消息并流式接收回合。
> 事件通过 `EventSink` 主动推送；本方法的返回值是回合结束时的最终文本，
> 与桌面端 `invoke("send_message_stream")` 的语义一致。

### 原 L70 · 文档注释
关联代码：`pub async fn get_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取单个会话；不存在返回 `null`。

### 原 L78 · 文档注释
关联代码：`pub async fn delete_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除会话。

### 原 L87 · 文档注释
关联代码：`pub async fn archive_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 归档会话；返回合并结果。

### 原 L91 · 行注释
关联代码：`let outcome = agent_api::session::archive_session(state, id, commit_message)`

> 阻塞的 git 与数据库阶段已在 api 内通过 spawn_blocking 移出 Tokio worker。

### 原 L98 · 文档注释
关联代码：`pub async fn session_git_status(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 查询会话 worktree 的 Git 状态。

### 原 L107 · 文档注释
关联代码：`pub async fn session_delete_preflight(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除会话前的风险预检。

### 原 L116 · 文档注释
关联代码：`pub async fn update_session_title(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 修改会话标题。

### 原 L128 · 文档注释
关联代码：`pub async fn update_session_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 修改会话模型。

### 原 L141 · 文档注释
关联代码：`pub async fn update_session_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 修改会话附加配置。

### 原 L153 · 文档注释
关联代码：`pub async fn update_session_task_mode(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 修改会话任务模式（auto / todo / dag）。

### 原 L165 · 文档注释
关联代码：`pub async fn get_session_task_state(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取会话当前任务状态；没有记录返回 `null`。

### 原 L174 · 文档注释
关联代码：`pub async fn clear_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 清空会话消息。

### 原 L182 · 文档注释
关联代码：`pub async fn cancel_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 取消会话正在运行的回合。

### 原 L194 · 文档注释
关联代码：`pub async fn send_message(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 同步发送消息并等待完整回合。

### 原 L208 · 文档注释
关联代码：`pub async fn get_messages(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取会话消息。

### 原 L216 · 文档注释
关联代码：`pub async fn get_request_context(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取上一次请求上下文；不存在返回 `null`。

### 原 L225 · 文档注释
关联代码：`pub async fn get_session_turn_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出会话历史回合。

### 原 L234 · 文档注释
关联代码：`pub async fn get_session_turn_log(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取单个回合日志；不存在返回 `null`。

### 原 L242 · 文档注释
关联代码：`pub async fn get_session_llm_traces(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出某回合的全部 LLM 调用摘要。

### 原 L251 · 文档注释
关联代码：`pub async fn get_session_llm_trace(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取单次 LLM 调用的完整原文；不存在返回 `null`。

### 原 L259 · 文档注释
关联代码：`fn required_str(params: &Value, key: &str) -> Result<String, RpcError> {`

> 取必需字符串参数。

### 原 L268 · 文档注释
关联代码：`fn optional_str(params: &Value, key: &str) -> Result<Option<String>, RpcError> {`

> 取可选字符串参数；缺省与 `null` 都视为未提供。

### 原 L277 · 文档注释
关联代码：`fn optional_bool(params: &Value, key: &str) -> Result<Option<bool>, RpcError> {`

> 取可选布尔参数；缺省与 `null` 都视为未提供。

### 原 L286 · 文档注释
关联代码：`fn invalid_params(key: &str) -> RpcError {`

> 构造参数错误。

### 原 L294 · 文档注释
关联代码：`fn internal(error: AppError) -> RpcError {`

> 业务错误 → 协议错误：忙额外保留 `1001`，其余一律内部错误。

### 原 L303 · 文档注释
关联代码：`fn serialization_failure(error: &serde_json::Error) -> RpcError {`

> 结果序列化失败只可能是内部缺陷。

## `crates/server/src/methods/settings.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> `settings.*` 方法。

### 原 L11 · 文档注释
关联代码：`pub async fn update_settings(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 批量写入键值设置。

### 原 L24 · 文档注释
关联代码：`pub async fn get_settings(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 读取全部设置。

## `crates/server/src/methods/skills.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `skills.*` 方法。

### 原 L12 · 文档注释
关联代码：`pub async fn get_skills_env(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 检测 skills 运行环境。

### 原 L20 · 文档注释
关联代码：`pub async fn list_skill_agents(_state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出可安装 skills 的目标 agent。

### 原 L26 · 文档注释
关联代码：`pub async fn list_installed_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出已安装的 skills。

### 原 L38 · 文档注释
关联代码：`pub async fn get_skill_content(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取某个 skill 的 SKILL.md 全文。

### 原 L51 · 文档注释
关联代码：`pub async fn preview_skill_source(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 预览安装来源里可安装的 skills。

### 原 L59 · 文档注释
关联代码：`pub async fn detect_legacy_skills(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 扫描旧版 skills。

### 原 L67 · 文档注释
关联代码：`pub async fn import_legacy_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 迁移旧版 skills。

### 原 L80 · 文档注释
关联代码：`pub async fn install_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 安装 skills。

### 原 L96 · 文档注释
关联代码：`pub async fn remove_skill(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 卸载 skill。

### 原 L109 · 文档注释
关联代码：`pub async fn check_skill_updates(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 检查 skills 更新。

### 原 L121 · 文档注释
关联代码：`pub async fn update_skills(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 应用 skills 更新。

### 原 L133 · 文档注释
关联代码：`pub async fn list_market_top_skills(_state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出市场热门 skills。

### 原 L141 · 文档注释
关联代码：`pub async fn search_market_skills(_state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 搜索市场 skills。

## `crates/server/src/methods/subagent.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `subagent.*` 方法：后台子代理任务管理。

### 原 L9 · 文档注释
关联代码：`pub async fn cancel(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 按子会取消尚在跑的 subagent 任务。
> 返回 `cancelled: false` 表示该会话当前没有在跑的任务（已结束或从未开始），
> 不是错误。

## `crates/server/src/methods/tool.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `tool.*` 方法。

### 原 L9 · 文档注释
关联代码：`pub async fn list_tools(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出所有已注册工具。

### 原 L15 · 文档注释
关联代码：`pub async fn toggle_tool(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 启用或禁用某个工具。

### 原 L27 · 文档注释
关联代码：`pub async fn reset_tools(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 把内置工具恢复到出厂启用状态。

### 原 L35 · 文档注释
关联代码：`pub async fn list_shell_processes(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出后台 shell 进程。

### 原 L41 · 文档注释
关联代码：`pub async fn kill_shell_process(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 结束一个后台 shell 进程。

### 原 L49 · 文档注释
关联代码：`pub async fn respond_tool_approval(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 回复一次工具审批请求。

## `crates/server/src/methods/toolchain.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `toolchain.*` 方法。

### 原 L10 · 文档注释
关联代码：`pub async fn list_runtimes(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 重新探测全部运行时。

### 原 L18 · 文档注释
关联代码：`pub async fn get_cached_runtimes(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 读取运行时探测缓存。

### 原 L26 · 文档注释
关联代码：`pub async fn refresh_runtime(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 重新探测指定运行时。

### 原 L34 · 文档注释
关联代码：`pub async fn install_runtime(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 安装指定版本。

### 原 L46 · 文档注释
关联代码：`pub async fn list_available_versions(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出可下载的版本。

### 原 L55 · 文档注释
关联代码：`pub async fn refresh_version_cache(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 强制刷新版本缓存。

### 原 L64 · 文档注释
关联代码：`pub async fn list_installed_versions(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出本机已安装版本。

### 原 L73 · 文档注释
关联代码：`pub async fn switch_runtime_version(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 切换运行时版本。

### 原 L85 · 文档注释
关联代码：`pub async fn uninstall_runtime_version(`

> 卸载已安装版本。

### 原 L100 · 文档注释
关联代码：`pub async fn open_version_directory(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 打开版本安装目录。

### 原 L112 · 文档注释
关联代码：`pub async fn get_runtime_install_dir(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 读取运行时安装目录。

### 原 L120 · 文档注释
关联代码：`pub async fn set_runtime_install_dir(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 修改运行时安装目录。

### 原 L128 · 文档注释
关联代码：`pub async fn validate_runtime(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 检查运行时可用性。

### 原 L137 · 文档注释
关联代码：`pub async fn get_version_managers(_state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 列出外部版本管理器。

### 原 L146 · 文档注释
关联代码：`pub async fn set_active_manager(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 设置活动的版本管理器。

### 原 L158 · 文档注释
关联代码：`pub async fn get_active_manager(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取活动的版本管理器。

### 原 L167 · 文档注释
关联代码：`pub async fn install_manager_tool(_state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 下载安装版本管理器可执行文件。

### 原 L178 · 文档注释
关联代码：`pub async fn suggest_runtime_for_command(`

> 从命令推断运行时。

### 原 L190 · 文档注释
关联代码：`pub async fn set_runtime_default(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 设置运行时默认版本。

### 原 L202 · 文档注释
关联代码：`pub async fn get_runtime_default(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取运行时默认版本。

### 原 L211 · 文档注释
关联代码：`pub async fn resolve_version(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 解析版本规格。

### 原 L223 · 文档注释
关联代码：`pub async fn check_runtime_updates(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 检查运行时更新。

### 原 L231 · 文档注释
关联代码：`pub async fn detect_path_conflicts(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 检测 PATH 冲突。

### 原 L239 · 文档注释
关联代码：`pub async fn batch_install_runtimes(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 批量安装运行时。

### 原 L254 · 文档注释
关联代码：`pub async fn get_runtime_disk_usage(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 统计运行时磁盘占用。

## `crates/server/src/methods/workflow.rs`

### 原 L1 · 模块文档
关联代码：`use agent_api::state::AppState;`

> `workflow.*` 方法。

### 原 L9 · 文档注释
关联代码：`pub async fn list_workflows(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出工作流定义。

### 原 L17 · 文档注释
关联代码：`pub async fn run_workflow(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 运行一个工作流。

### 原 L25 · 文档注释
关联代码：`pub async fn list_workflow_runs(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出工作流执行记录。

### 原 L33 · 文档注释
关联代码：`pub async fn pause_workflow_schedule(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 暂停工作流调度。

### 原 L41 · 文档注释
关联代码：`pub async fn resume_workflow_schedule(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 恢复工作流调度。

### 原 L49 · 文档注释
关联代码：`pub async fn get_workflow_run_detail(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 读取工作流执行详情。

### 原 L57 · 文档注释
关联代码：`pub async fn set_workflow_var(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 设置工作流变量。

### 原 L69 · 文档注释
关联代码：`pub async fn delete_workflow_var(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除工作流变量。

### 原 L77 · 文档注释
关联代码：`pub async fn list_workflow_vars(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出工作流变量。

### 原 L85 · 文档注释
关联代码：`pub async fn set_workflow_secret(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 设置工作流密钥（不回传值）。

### 原 L97 · 文档注释
关联代码：`pub async fn delete_workflow_secret(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> 删除工作流密钥。

### 原 L105 · 文档注释
关联代码：`pub async fn list_workflow_secrets(state: &AppState, _params: &Value) -> Result<Value, RpcError> {`

> 列出工作流密钥 key。

### 原 L113 · 文档注释
关联代码：`pub async fn generate_workflow(state: &AppState, params: &Value) -> Result<Value, RpcError> {`

> AI 生成工作流。

## `crates/server/src/pipe.rs`

### 原 L1 · 模块文档
关联代码：`use std::future::Future;`

> 本地 IPC 传输（Windows 命名管道 / Unix 域套接字）。
> 经 `interprocess::local_socket` 统一两端：Windows 映射到命名管道（首个实例带
> `FILE_FLAG_FIRST_PIPE_INSTANCE`，天然单例），Unix 映射到文件系统域套接字
> （权限 `0600`，监听器 Drop 时自动 unlink，崩溃残留的陈旧 socket 在 `listen`
> 时探测并回收）。
> 一个 daemon 监听一个端点，每个客户端连接对应一个独立流。所有连接共享同一
> [`Server`] 与事件泵：请求各走各的连接，事件经 [`BroadcastWriter`] 扇出到
> 全部连接。

### 原 L32 · 文档注释
关联代码：`#[cfg(windows)]`

> Windows 命名管道前缀：协议层生成的端点名带此前缀。

### 原 L35 · 文档注释
关联代码：`#[cfg(windows)]`

> `ERROR_ACCESS_DENIED`：同名命名管道首个实例已被另一 daemon 占住。

### 原 L39 · 文档注释
关联代码：`fn endpoint_name(name: &str) -> io::Result<Name<'_>> {`

> 把协议层端点字符串翻译成 `interprocess` 本地套接字名字。

### 原 L59 · 文档注释
关联代码：`pub fn is_already_serving(error: &std::io::Error) -> bool {`

> 创建失败是否意味着「已有 daemon 在服务同一端点」。
> Windows 命名管道首个实例被占用时返回 `ERROR_ACCESS_DENIED`；Unix 域套接字
> 已存在活跃监听者时返回 `AddrInUse`。

### 原 L71 · 文档注释
关联代码：`pub struct Listener {`

> 已绑定的监听器；`serve` 之前不会打开数据库，抢占失败可直接退出。

### 原 L77 · 文档注释
关联代码：`pub fn listen(name: String) -> io::Result<Listener> {`

> 抢占端点。失败信息交给调用方决定退出码。

### 原 L84 · 行注释
关联代码：`#[cfg(unix)]`

> Unix 崩溃残留：AddrInUse 且探测连接失败时删除陈旧 socket 再重试一次。

### 原 L101 · 文档注释
关联代码：`fn create_listener(name: &str) -> io::Result<LocalListener> {`

> 用统一配置创建监听器：Unix 附加 `0600` 权限。

### 原 L110 · 文档注释
关联代码：`#[cfg(unix)]`

> 判断并回收陈旧 Unix socket；返回 `true` 表示已删除旧文件可重试创建。
> 能连上说明有活跃 daemon（不能动它的 socket 文件）；连不上说明是残留文件。

### 原 L133 · 文档注释
关联代码：`pub async fn serve(self, server: Arc<Server>, hub: Arc<BroadcastWriter>) -> io::Result<()> {`

> 循环接受连接，直到进程退出。

### 原 L139 · 文档注释
关联代码：`pub async fn serve_with_shutdown<F>(`

> 循环接受连接，直到关闭信号触发；退出时中止并回收全部连接任务。

### 原 L150 · 行注释
关联代码：`let mut accept_task = tokio::spawn(accept_loop(self.inner, server, hub));`

> accept 循环独立成任务：interprocess 的 accept 不假设可反复取消，
> 只在停机时整体 abort（丢弃内部 JoinSet 同时中止全部连接任务）。

### 原 L171 · 文档注释
关联代码：`async fn accept_loop(`

> 接受连接并派生每连接任务；已结束的连接任务就地回收。

### 原 L185 · 文档注释
关联代码：`async fn run_connection(conn: LocalStream, server: Arc<Server>, hub: Arc<BroadcastWriter>) {`

> 一条连接的读循环与写任务。
> 读侧退出或写侧失败（含 outbox 溢出）都会立刻结束该任务并从 hub 摘除订阅。

### 原 L194 · 行注释
关联代码：`let write_loop = async {`

> 写侧独占写半边；读循环只往 outbox 里塞行，两边互不阻塞。

### 原 L223 · 行注释
关联代码：`hub.remove(id);`

> 无论哪一侧先结束，都立即摘除广播订阅并清理连接任务。

### 原 L228 · 文档注释
关联代码：`async fn write_all<W>(write_half: &mut W, line: &str) -> io::Result<()>`

> 写一行并带 `\n`。

## `crates/server/src/sink.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::VecDeque;`

> 协议帧的出口与事件泵。
> stdout 只能出现协议帧，因此所有写操作都收敛到 [`LineWriter`]；日志一律走
> stderr。事件泵给每条事件分配全局递增 `seq`，客户端据此判断是否丢帧。

### 原 L16 · 文档注释
关联代码：`pub trait LineWriter: Send + Sync {`

> 按行写出协议帧的出口。
> 实现必须线程安全：事件泵与请求响应可能来自不同任务。

### 原 L20 · 文档注释
关联代码：`fn write_line(&self, line: String);`

> 写出一整行（实现负责补行尾换行并刷新）。

### 原 L24 · 文档注释
关联代码：`pub struct StdoutLineWriter {`

> 写到进程 stdout 的出口。

### 原 L30 · 文档注释
关联代码：`pub fn shared() -> Arc<dyn LineWriter> {`

> 构造并返回可共享的句柄。

### 原 L44 · 行注释
关联代码：`let _ = writeln!(out, "{line}");`

> 管道已断开时无处可说，只能静默丢弃。

### 原 L50 · 文档注释
关联代码：`pub const HISTORY_CAPACITY: usize = 2000;`

> 事件历史默认保留条数。断线重连时最多补发这么多条。

### 原 L53 · 文档注释
关联代码：`pub const OUTBOX_CAPACITY: usize = 1024;`

> 每条连接发送队列上限；超过视为慢客户端并断开。

### 原 L56 · 文档注释
关联代码：`pub struct ProtocolEventSink {`

> 把业务事件编码成协议事件帧，并保留最近若干帧供补发。

### 原 L65 · 文档注释
关联代码：`pub fn new(out: Arc<dyn LineWriter>, capacity: usize) -> Self {`

> 绑定一个出口；`seq` 从 1 开始，历史最多保留 `capacity` 帧。

### 原 L75 · 文档注释
关联代码：`pub fn since(&self, seq: u64) -> Vec<EventFrame> {`

> 取序号大于 `seq` 的历史帧，用于断线补发。
> 若 `seq` 已被淘汰，返回的帧不会接续客户端持有的序号；调用方应结合
> [`Self::last_seq`] 判断缺口，而不是假定补发是连续的。

### 原 L91 · 文档注释
关联代码：`pub fn last_seq(&self) -> u64 {`

> 当前事件流的最大序号；没有事件时为 0。

### 原 L105 · 行注释
关联代码：`let frame = {`

> 序号分配与入历史放在同一把锁里，保证 `since` 看到的总是连续前缀。

### 原 L131 · 文档注释
关联代码：`pub struct BroadcastWriter {`

> 把写入分发给所有订阅者的广播出口。
> 事件泵只往这里写一份，由它复制给每条连接。断开的连接用 [`Self::remove`]
> 摘掉，之后不再收到任何行。

### 原 L141 · 文档注释
关联代码：`pub fn new() -> Arc<Self> {`

> 构造并返回可共享的句柄。

### 原 L149 · 文档注释
关联代码：`pub fn add(&self, writer: Arc<dyn LineWriter>) -> u64 {`

> 订阅一条出口，返回订阅号用于后续摘除。

### 原 L159 · 文档注释
关联代码：`pub fn remove(&self, id: u64) {`

> 摘除一条已断开的订阅；重复摘除是安全的。

### 原 L167 · 文档注释
关联代码：`pub fn len(&self) -> usize {`

> 当前订阅者数量。

### 原 L175 · 文档注释
关联代码：`pub fn is_empty(&self) -> bool {`

> 是否没有订阅者。

### 原 L183 · 行注释
关联代码：`let targets: Vec<Arc<dyn LineWriter>> = self`

> 复制一份订阅者快照再写，避免持锁调用写端导致长时间阻塞广播。

### 原 L197 · 文档注释
关联代码：`pub struct ChannelWriter {`

> 把行塞进有界通道的出口，供单条连接的写任务消费。
> `write_line` 不阻塞事件泵；队列满时标记溢出并通过 watch 通知连接摘除，
> 由连接层断开慢客户端而不是静默丢帧。

### 原 L208 · 文档注释
关联代码：`pub fn new() -> (Arc<Self>, mpsc::Receiver<String>, watch::Receiver<bool>) {`

> 构造出口、对应的接收端与溢出通知接收端。

### 原 L223 · 文档注释
关联代码：`pub fn overflowed(&self) -> bool {`

> 是否已因队列满判定为慢连接。

### 原 L289 · 行注释
关联代码：`hub.remove(slow_id);`

> 慢连接断开后从广播中摘除，不再影响其他订阅者。

## `crates/server/tests/domain_clarification.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> 澄清域（clarification）的协议方法：参数校验与待答查询。

### 原 L66 · 行注释
关联代码：`let outcome = server`

> 会话没有待答澄清时返回 null。

### 原 L81 · 行注释
关联代码：`let outcome = server`

> 缺少 session_id 返回参数错误。

## `crates/server/tests/domain_config.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> 配置域（model / provider / settings）的协议方法：happy path 与参数校验。

## `crates/server/tests/domain_content.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> 内容域（memory / persona / prompt）的协议方法：happy path 与参数校验。

### 原 L112 · 行注释
关联代码：`let current = result_of(`

> 校验失败后配置保持不变。

## `crates/server/tests/domain_execution.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> 回合执行域（execution / lifecycle / workflow）的协议方法：
> happy path 与参数校验。
> 计划执行依赖外部模型，无法在单元测试里跑通，这里只覆盖不需要模型的
> 只读/轻量路径。

### 原 L70 · 行注释
关联代码：`let config = server`

> 生命周期配置默认可读。

## `crates/server/tests/domain_project.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 项目域（project / project_env）的协议方法：happy path 与参数校验。

### 原 L63 · 文档注释
关联代码：`fn git(dir: &Path, args: &[&str]) -> String {`

> 执行 git CLI 命令并返回 stdout（测试夹具，失败直接 panic）。

### 原 L162 · 行注释
关联代码：`git(&repo, &["init", "-b", "main"]);`

> 配置仓库局部身份，确保 git_init 的首次提交可落盘。

## `crates/server/tests/domain_session.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> `session.*` 会话增删改查与回合日志方法。

### 原 L49 · 文档注释
关联代码：`fn git(dir: &Path, args: &[&str]) -> String {`

> 执行 git CLI 命令并返回 stdout（测试夹具，失败直接 panic）。

### 原 L67 · 文档注释
关联代码：`fn init_repo(dir: &Path) {`

> 初始化带首次提交的 main 仓库（配置仓库局部身份）。

### 原 L78 · 文档注释
关联代码：`async fn project_with_repo(server: &Server, root: &Path, name: &str) -> String {`

> 创建带 Git 仓库的项目并返回项目 id。

## `crates/server/tests/domain_skills_tool.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> skills / tool 域的协议方法：happy path 与参数校验。

## `crates/server/tests/domain_toolchain_mcp.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> toolchain / mcp 域的协议方法：happy path 与参数校验。

## `crates/server/tests/handshake.rs`

### 原 L7 · 文档注释
关联代码：`fn spawn_server(dir: &Path) -> Client {`

> 用隔离目录拉起真实 `agent-server` 二进制。

### 原 L53 · 文档注释
关联代码：`#[tokio::test]`

> 客户端握手助手直接返回强类型结果，便于调用方判断兼容性。

## `crates/server/tests/initialize.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> `initialize` 握手：状态上报与 `since_seq` 补发。

### 原 L13 · 文档注释
关联代码：`#[derive(Default)]`

> 收下所有写出的行，测试里不需要断言内容。

### 原 L28 · 文档注释
关联代码：`fn test_server(dir: &std::path::Path) -> (Arc<Server>, Arc<ProtocolEventSink>, Arc<AppState>) {`

> 在隔离目录里装配真实 [`AppState`]，并挂上可补发的事件泵。

### 原 L52 · 文档注释
关联代码：`fn result_of(outcome: &agent_server::dispatch::Outcome) -> Value {`

> 取响应里的 result 字段。

### 原 L103 · 行注释
关联代码：`let first = server`

> 第一次握手只建立游标，不补发历史。

### 原 L111 · 行注释
关联代码：`for i in 1..=3 {`

> 握手完成后到订阅补发前广播的事件落在窗口内。

## `crates/server/tests/pipe.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 本地 IPC 传输（Windows 命名管道 / Unix 域套接字）：往返、单例选举、多客户端共享。

### 原 L10 · 文档注释
关联代码：`fn unique_pipe_name() -> String {`

> 每个测试用独立端点，避免并行测试互相踩。

### 原 L43 · 文档注释
关联代码：`async fn connect_with_retry(name: &str) -> Client {`

> daemon 创建端点有延迟，连接需要重试。

### 原 L71 · 行注释
关联代码：`let mut second = spawn_daemon(&name, dir.path());`

> 第二个进程抢同一个名字：必须在开库之前失败并退出 3。

### 原 L79 · 行注释
关联代码：`let listed = client`

> 第一个实例仍在服务。

### 原 L114 · 文档注释
关联代码：`#[tokio::test]`

> 停机信号到达后监听循环退出并释放端点。

### 原 L155 · 行注释
关联代码：`let relisten = pipe::listen(name).expect("pipe name should be released after shutdown");`

> 端点已释放，可再次抢占。

### 原 L160 · 文档注释
关联代码：`#[tokio::test]`

> 重复监听同一端点必须报告「已占用」，且首个监听器释放后可重新监听。

### 原 L181 · 文档注释
关联代码：`#[tokio::test]`

> 客户端断开后 daemon 不应崩溃：断开全部连接后再连一次仍可用。

### 原 L209 · 文档注释
关联代码：`#[cfg(unix)]`

> Unix 崩溃残留的 socket 文件无人监听，应被识别为陈旧并回收。

### 原 L217 · 行注释
关联代码：`let _stale = std::os::unix::net::UnixListener::bind(&name).expect("bind stale socket");`

> std 的 UnixListener 在 Drop 时不会 unlink，模拟进程崩溃留下的僵尸 socket。

### 原 L230 · 文档注释
关联代码：`#[test]`

> AddrInUse 是跨平台的「端点已被占用」错误，必须与 Windows 的 ACCESS_DENIED 等价。

## `crates/server/tests/session_roundtrip.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> `session.*` 方法的端到端测试。
> 拉起真实 `agent-server` 二进制，验证协议往返与事件帧顺序。流式生成需要
> 真实模型凭据，因此那一条标 `#[ignore]`。

### 原 L13 · 文档注释
关联代码：`fn init_repo(dir: &Path) {`

> 初始化带首次提交的 main 仓库（配置仓库局部身份）。

### 原 L33 · 文档注释
关联代码：`fn spawn_server(dir: &Path) -> Client {`

> 用隔离目录拉起真实 `agent-server` 二进制。

### 原 L46 · 文档注释
关联代码：`#[tokio::test]`

> 建会话后立刻能在列表里查到，不需要模型凭据。

### 原 L98 · 文档注释
关联代码：`#[tokio::test]`

> 缺失必填参数返回 `-32602`。

### 原 L115 · 文档注释
关联代码：`#[ignore = "requires a configured LLM provider"]`

> 真实模型回合：事件帧按 `turn_id` 归组且带递增 `seq`。

## `crates/server/tests/sink_events.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::{Arc, Mutex};`

> 事件历史与多连接扇出的契约测试。

### 原 L10 · 文档注释
关联代码：`#[derive(Clone, Default)]`

> 把写完的行收集到内存，便于断言。
