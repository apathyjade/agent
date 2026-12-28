# 代码说明：api

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/api/src/agents.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::PathBuf;`

> agent 目录的查询与管理：列表展示来源与状态，支持按来源新建、更新、改名与删除定义。

### 原 L16 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize)]`

> 单个 agent 的展示信息。

### 原 L19 · 文档注释
关联代码：`pub id: String,`

> 稳定 id（子路径形态，如 `team/reviewer`）。

### 原 L21 · 文档注释
关联代码：`pub description: String,`

> 面向模型与用户的一句话说明。

### 原 L23 · 文档注释
关联代码：`pub mode: String,`

> 运行模式：`primary` / `subagent` / `all`。

### 原 L25 · 文档注释
关联代码：`pub source: String,`

> 定义来源：`builtin` / `global` / `project`。

### 原 L27 · 文档注释
关联代码：`#[serde(skip_serializing_if = "Option::is_none")]`

> 项目定义的绝对路径；仅 `source = project` 时有值。

### 原 L30 · 文档注释
关联代码：`#[serde(skip_serializing_if = "Option::is_none")]`

> 模型覆盖（`provider/model`）；未覆盖时为 `None`。

### 原 L33 · 文档注释
关联代码：`pub hidden: bool,`

> 是否隐藏（隐藏项不进入子代理可见列表）。

### 原 L35 · 文档注释
关联代码：`pub disabled: bool,`

> 是否被显式禁用。

### 原 L37 · 文档注释
关联代码：`pub skills: Vec<String>,`

> 绑定的技能 id 列表（始终序列化为数组）。

### 原 L39 · 文档注释
关联代码：`pub mcp_servers: Vec<String>,`

> 绑定的 MCP server 列表（始终序列化为数组）。

### 原 L43 · 文档注释
关联代码：`pub fn summarize(catalog: &AgentCatalog) -> Vec<AgentSummary> {`

> 把目录投影成按 id 升序的展示列表。

### 原 L76 · 文档注释
关联代码：`pub fn list_agents(state: &AppState) -> Vec<AgentSummary> {`

> 列出当前生效的全部 agent 定义。

### 原 L84 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize)]`

> 管理抽屉的完整信息：结构化字段 + 来源 + 原始 Markdown。

### 原 L100 · 文档注释
关联代码：`pub source: String,`

> 定义来源：`builtin` / `global` / `project`。

### 原 L102 · 文档注释
关联代码：`#[serde(skip_serializing_if = "Option::is_none")]`

> 可写来源定义文件的绝对路径；内置项为 `None`。

### 原 L105 · 文档注释
关联代码：`pub editable: bool,`

> 是否可编辑（内置项只读）。

### 原 L107 · 文档注释
关联代码：`pub raw: String,`

> 当前磁盘原文；内置项为字段渲染结果。

### 原 L111 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 保存 agent 定义的输入。

### 原 L114 · 文档注释
关联代码：`pub source: String,`

> 目标来源：`global` 或 `project`。

### 原 L116 · 文档注释
关联代码：`pub id: String,`

> 目标 id（相对路径，不含 `.md`）。

### 原 L118 · 文档注释
关联代码：`pub original_id: Option<String>,`

> 原名：`None` 表示新建；与 `id` 相同为更新；不同为同来源改名。

### 原 L120 · 文档注释
关联代码：`pub mode: String,`

> 保存模式：`fields` 或 `raw`。

### 原 L130 · 文档注释
关联代码：`fn root_for(state: &AppState, source: &str) -> Result<PathBuf, AppError> {`

> 可写来源对应的目录根。

### 原 L141 · 文档注释
关联代码：`pub fn get_agent(state: &AppState, id: &str) -> Result<AgentDetail, AppError> {`

> 读取单个 agent 的完整信息（当前生效目录中的那一条）。

### 原 L194 · 文档注释
关联代码：`pub fn save_agent(state: &AppState, input: SaveAgentInput) -> Result<AgentDetail, AppError> {`

> 保存 agent 定义：按模式渲染或校验原文，写盘后重载目录并返回最新详情。

### 原 L206 · 行注释
关联代码：`document::parse_markdown(&raw).map_err(invalid)?;`

> 往返自检：渲染结果必须能被解析，避免写出不可读的定义。

### 原 L249 · 行注释
关联代码：`let _ = store::delete_agent_file(&root, &input.id);`

> 新文件已写入但旧文件删除失败：回滚新文件，保持目录一致。

### 原 L262 · 文档注释
关联代码：`pub fn delete_agent(state: &AppState, source: &str, id: &str) -> Result<bool, AppError> {`

> 删除指定来源的 agent 定义文件；存在并被删除返回 `true`。

### 原 L273 · 文档注释
关联代码：`pub fn render_agent(fields: &AgentFields) -> Result<String, AppError> {`

> 将表单字段渲染为 Markdown 原文（无副作用）。

### 原 L278 · 文档注释
关联代码：`pub fn parse_agent_fields(raw: &str) -> Result<AgentFields, AppError> {`

> 解析 Markdown 原文为表单字段（无副作用）。

## `crates/api/src/blocking.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 把同步阻塞工作（SQLite IO、git2、文件清理）移出 Tokio worker 线程。
> 统一通过 `spawn_blocking` 执行：数据库连接用 `Arc<Mutex<Database>>` 的
> `lock_owned()` 在 async 侧取得拥有所有权的守卫，再整体移进阻塞线程，
> 避免在阻塞线程里再次 await 锁。

### 原 L13 · 文档注释
关联代码：`pub async fn run_db<T, F>(db: &Arc<Mutex<Database>>, work: F) -> Result<T>`

> 在阻塞线程池中持有数据库连接并执行闭包。

### 原 L25 · 文档注释
关联代码：`pub async fn run_blocking<T, F>(work: F) -> Result<T>`

> 在阻塞线程池中执行任意同步工作（常见是 git2 与文件系统清理）。

### 原 L36 · 文档注释
关联代码：`fn join_error(error: tokio::task::JoinError) -> AppError {`

> 阻塞任务 panic 或被取消时转成统一错误。

## `crates/api/src/bootstrap.rs`

### 原 L1 · 模块文档
关联代码：`use crate::state::AppState;`

> 启动后的后台初始化。
> daemon 与桌面端 `Local` 模式共用同一份实现，避免两边种子/探测逻辑漂移。
> 每一步只记日志、不向上传播错误：单个子系统初始化失败不应该让进程起不来。

### 原 L8 · 文档注释
关联代码：`pub async fn run(state: &AppState) {`

> 运行全部后台初始化。
> 顺序是有意的：
> 1. 先写种子数据，后续步骤（尤其 MCP 与归档）读到的就是最终数据；
> 2. 运行时探测结果会被 MCP 与工具链 UI 直接读取，必须先落缓存；
> 3. MCP 自动连接依赖运行时探测出的 Node/Python 等，必须排在探测之后；
> 4. 生命周期配置决定归档阈值，归档检查必须排在它之后。

### 原 L16 · 行注释
关联代码：`let export_result = {`

> 1. 旧 SQLite 记忆一次性导出为全局 Markdown；标记写 setting，幂等。

### 原 L24 · 行注释
关联代码：`let global_marker =`

> 全局搜索守卫标记：写入临时文件供调试与 UI 展示（不影响程序行为）。

### 原 L37 · 行注释
关联代码：`state.toolchain.detect_all().await;`

> 2. 探测本机运行时并写入缓存，供界面首屏快速读取。

### 原 L40 · 行注释
关联代码：`let mcp_configs = {`

> 3. 自动连接配置里标记为自启的 MCP server。
>    必须先于归档检查之后的所有 UI 读取，否则列表会短暂为空。

### 原 L48 · 行注释
关联代码：`state.lifecycle.load_config().await;`

> 4. 载入会话生命周期配置（摘要/归档阈值）。

### 原 L51 · 行注释
关联代码：`if let Err(e) =`

> 5. 按生命周期配置归档过期会话；必须在配置载入之后。

## `crates/api/src/clarification.rs`

### 原 L1 · 模块文档
关联代码：`use serde::Serialize;`

> 澄清回复入口。
> 前端通过 RPC 回复一次澄清请求，本入口把结果路由回进程内的
> [`ClarificationBroker`]。只依赖 broker 而不是整个 `AppState`，便于单测。

### 原 L14 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize)]`

> 待答澄清的查询结果，字段与既有 `clarification.get_pending` 返回形状一致。

### 原 L22 · 文档注释
关联代码：`pub async fn get_pending(`

> 读取会话最近一条仍在澄清中的记录并提取最近一次提问。
> 没有待答记录时返回 `Ok(None)`；数据库读取在阻塞线程池执行。

### 原 L54 · 文档注释
关联代码：`pub fn list_pending(`

> 列出某会话下尚未回答的澄清请求，供前端刷新/重连后重放。

### 原 L62 · 文档注释
关联代码：`pub fn respond(`

> 回复一次澄清请求。
> 找不到对应请求（已回复或已取消）时返回 `NotFound`，前端据此收起弹窗。

### 原 L91 · 文档注释
关联代码：`async fn first_request_id(sink: &RecordingSink) -> String {`

> 轮询事件出口直到出现第一条 `clarification_request`，返回其请求 id。

### 原 L137 · 行注释
关联代码：`let outcome = tokio::time::timeout(Duration::from_secs(1), waiting)`

> 这里只是测试侧防挂起保护；生产路径没有任何超时。

## `crates/api/src/config.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 应用配置（`config.json`）。
> 这是唯一一份跨进程持久化的应用级配置：模型列表、启用的工具、MCP
> server 定义、工作流变量与运行时安装设置。会话级配置不在这里，
> 它们在 SQLite 里。
> 兼容性约定：所有新增字段都必须带 `#[serde(default)]`，且结构体不能加
> `deny_unknown_fields`——用户机器上的旧配置必须永远能加载，不能因为一个
> 废弃字段就让应用起不来。

### 原 L20 · 文档注释
关联代码：`fn is_opencode_url(url: &str) -> bool {`

> 该 base URL 是否指向 OpenCode 网关（Zen / Go）。

### 原 L25 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]`

> 系统默认模型 / 功能模型的引用：provider id + 发给 provider 的模型名。

### 原 L32 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]`

> provider 拉取到的模型缓存项。

### 原 L41 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 单个 provider 的凭证 + 模型缓存（v2 起取代按模型分散存储的凭证）。
> v3 起额外保存展示名、协议与附加请求头；未存储的预设 provider 由
> [`ProviderSpec`] 补齐默认值。header 值与 api_key 同为只写。

### 原 L48 · 文档注释
关联代码：`#[serde(default)]`

> 用户自定义展示名；为空时回退预设 label 或 id。

### 原 L51 · 文档注释
关联代码：`#[serde(default)]`

> 覆盖预设的底层客户端协议；`None` 时按id查预设，未知则 OpenAI 兼容。

### 原 L58 · 文档注释
关联代码：`#[serde(default)]`

> 附加请求头（只写；对外只暴露键名）。

### 原 L70 · 文档注释
关联代码：`pub fn resolved_client(&self) -> ClientKind {`

> 实际生效的客户端协议：配置覆盖 → 预设 → OpenAI 兼容兜底。
> 旧配置可能把 OpenCode Go 存成 `openai-compatible` + opencode.ai 地址；
> 这里按 base URL 识别为 [`ClientKind::OpenCodeGo`]，否则请求缺少
> `x-opencode-session` 会被网关以 400 拒绝。

### 原 L87 · 文档注释
关联代码：`pub fn display_name(&self) -> String {`

> 展示名：自定义名 → 预设 label → id。

### 原 L104 · 文档注释
关联代码：`fn de_legacy_models<'de, D>(deserializer: D) -> std::result::Result<Vec<ModelConfig>, D::Error>`

> 反序列化旧版按模型存储的 `models` 列表。
> v1 配置里的模型条目没有 `client` / `headers` 字段；按 provider id 查预设
> 补出协议，未匹配预设时回退 OpenAI 兼容，保证旧配置能加载。

### 原 L137 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 应用级配置，序列化为 `<config_dir>/agent/config.json`。
> 字段全部是「用户可见设置」；运行时状态（缓存、连接句柄）不放这里。
> 写入只通过 [`AppConfig::save`]，避免并发调用方各自持有过期副本。

### 原 L143 · 文档注释
关联代码：`#[serde(`

> 旧版按模型存的配置；仅用于 v1→v2 迁移，不再序列化。

### 原 L151 · 文档注释
关联代码：`#[serde(default)]`

> provider 凭证 + 模型缓存（v2 起为唯一数据源）。

### 原 L154 · 文档注释
关联代码：`#[serde(default)]`

> 系统默认模型；非聊天功能回退用。

### 原 L157 · 文档注释
关联代码：`pub enabled_tools: Vec<String>,`

> 全局启用的工具名，与 `ToolRegistry` 中的注册名一致。

### 原 L159 · 文档注释
关联代码：`#[serde(default)]`

> 配置 schema 版本，用于一次性迁移；缺字段视为 0（旧配置）。

### 原 L162 · 文档注释
关联代码：`#[serde(default)]`

> 已配置的 MCP server，启动时按 `startup` 策略决定是否自动连接。

### 原 L165 · 文档注释
关联代码：`#[serde(default)]`

> 工作流变量，注入到步骤参数时可见。

### 原 L168 · 文档注释
关联代码：`#[serde(default)]`

> 工作流密钥，只在执行期使用，读取接口永远不回传值。

### 原 L171 · 文档注释
关联代码：`#[serde(default)]`

> 内置运行时的自定义安装目录。
> 为 None 时使用 `<app_data_dir>/agent/runtimes/`。

### 原 L175 · 文档注释
关联代码：`#[serde(default)]`

> 下载运行时时使用的可选 HTTP 代理，例如 "http://127.0.0.1:7890"。

### 原 L178 · 文档注释
关联代码：`#[serde(default)]`

> 每种运行时的当前版本管理器。
> Key = 运行时类型字符串（如 "node"），Value = 管理器 id（如 "fnm"）。

### 原 L182 · 文档注释
关联代码：`#[serde(default)]`

> 每种运行时持久化的默认版本。
> Key = 运行时类型字符串（如 "node"），Value = 精确版本（如 "20.18.3"）。

### 原 L186 · 文档注释
关联代码：`#[serde(default)]`

> 统一回合执行器（TurnHarness）的预算配置。

### 原 L189 · 文档注释
关联代码：`#[serde(default)]`

> 记忆子系统配置（薄文件记忆 / 通用 MCP 桥）。

### 原 L192 · 文档注释
关联代码：`#[serde(skip)]`

> 配置文件所在目录；仅在进程内使用，不序列化。
> 由 [`AppConfig::load_from`] 注入，`save()` 据此写回同一目录。为空时
> 回退到系统默认配置目录。

### 原 L200 · 文档注释
关联代码：`fn push_unique(list: &mut Vec<String>, name: &str) {`

> 追加一个不重复的工具名。

### 原 L207 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]`

> 统一回合执行器的预算配置。
> 所有字段带 `#[serde(default)]`，缺失 `harness` 段的旧配置按默认值加载。

### 原 L213 · 文档注释
关联代码：`pub per_segment_turns: u32,`

> 单段工具循环允许的最大回合数。

### 原 L215 · 文档注释
关联代码：`pub max_segments: u32,`

> 单次用户请求最多执行的段数。

### 原 L217 · 文档注释
关联代码：`pub total_turns: u32,`

> 单次用户请求累计的最大回合数。

### 原 L219 · 文档注释
关联代码：`pub wall_time_limit_secs: u64,`

> 墙钟总预算（秒）；0 表示不限制。

### 原 L235 · 文档注释
关联代码：`pub const fn to_budget(&self) -> crate::turn_harness::HarnessBudget {`

> 转换为执行内核使用的纯值预算。

### 原 L310 · 文档注释
关联代码：`pub fn default_config_dir() -> PathBuf {`

> 系统默认的配置目录：`<config_dir>/agent`。

### 原 L317 · 文档注释
关联代码：`fn config_path_in(config_dir: &std::path::Path) -> PathBuf {`

> 指定目录下的配置文件位置。

### 原 L322 · 文档注释
关联代码：`fn write_atomic(path: &std::path::Path, content: &[u8]) -> Result<()> {`

> 原子写文件：先写同目录唯一临时文件并刷盘，再 rename 覆盖目标。
> 任何阶段的失败都会清理临时文件，已存在的目标文件保持原样（rename 成功前
> 不会被截断或部分写入）。

### 原 L356 · 文档注释
关联代码：`pub fn fallback_workspace_dir(paths: &crate::state::Paths) -> PathBuf {`

> 没有任何工作区设置时的兜底根目录：`<config_dir>/agent/workspace`，按需创建。
> 绝不回退到进程 CWD（开发模式下那是 src-tauri），文件类工具与 shell 都以它为根。

### 原 L371 · 文档注释
关联代码：`pub fn runtime_options(&self) -> agent_runtime::toolchain::RuntimeOptions {`

> 投影出独立工具链引擎需要的纯设置值。
> CLI 侧不持有 `AppConfig`，只拿这份快照，避免把 Tauri 相关类型带进
> `runtime` 层。

### 原 L386 · 文档注释
关联代码：`pub fn load() -> Result<Self> {`

> 从磁盘加载配置；文件不存在时写出一份默认配置并返回它。
> 解析失败视为错误而不是静默重置：用户的模型与 key 配置不能被悄悄
> 覆盖。

### 原 L394 · 文档注释
关联代码：`pub fn load_from(config_dir: &std::path::Path) -> Result<Self> {`

> 从指定目录加载 `config.json`；文件不存在时写出一份默认配置并返回它。

### 原 L401 · 行注释
关联代码：`config.config_dir = Some(config_dir.to_path_buf());`

> `config_dir` 不序列化，反序列化后必须重新注入，否则迁移写回会落到默认目录。

### 原 L422 · 行注释
关联代码：`let backup = config_path.with_extension("json.bak");`

> 迁移前备份原配置，失败可回滚。

### 原 L475 · 文档注释
关联代码：`fn migrate_legacy_tool_names(&mut self) -> bool {`

> 覆盖写回磁盘；父目录不存在时自动创建。
> 把旧的内置工具名迁移到 rig-tools 的名字；返回是否发生改动。
> `file_system` 拆成文件类工具，`code_executor` 落到 `shell`；
> `calculator` / `web_search` / `run_workflow` 没有替代，直接丢弃。

### 原 L513 · 文档注释
关联代码：`fn migrate_builtin_tools_v1(&mut self) -> bool {`

> v0 → v1：把本版新增的内置工具加入启用列表；只跑一次。

### 原 L527 · 文档注释
关联代码：`fn migrate_shell_control_tools(&mut self) -> bool {`

> v3 → v4：把后台进程控制工具加入老用户的启用列表；只跑一次。

### 原 L541 · 文档注释
关联代码：`fn migrate_project_overview_tool(&mut self) -> bool {`

> v4 → v5：把项目概况工具加入启用列表；只跑一次。

### 原 L557 · 文档注释
关联代码：`fn migrate_remember_tool(&mut self) -> bool {`

> v5 → v6：把 `remember` 工具加入启用列表；只跑一次。

### 原 L569 · 文档注释
关联代码：`pub fn get_provider(&self, id: &str) -> Option<&ProviderConfig> {`

> 按 id 取 provider。

### 原 L574 · 文档注释
关联代码：`pub fn get_provider_mut(&mut self, id: &str) -> Option<&mut ProviderConfig> {`

> 按 id 取可变 provider。

### 原 L579 · 文档注释
关联代码：`pub fn upsert_provider(&mut self, provider: ProviderConfig) {`

> 插入或覆盖 provider（按 id）。

### 原 L588 · 文档注释
关联代码：`pub fn migrate_config(&mut self) {`

> v1→v2：把按模型存凭证的 `models` 归并为按 provider 存凭证的 `providers`；
> v2→v3：为已存 provider 补齐展示名与协议元数据。
> 幂等：`schema_version >= 3` 直接返回。

### 原 L657 · 文档注释
关联代码：`pub fn resolved_model_configs(&self) -> Vec<ModelConfig> {`

> 把 provider 凭证 + 缓存模型展开成瞬态 [`ModelConfig`]，供注册表构造。
> 每个 `(provider, 模型名)` 生成一条，`id` 与 `name` 都取模型名，使下游
> 以裸模型名为键的解析继续可用；provider 歧义在会话解析处再用缓存消解。

### 原 L694 · 文档注释
关联代码：`pub fn default_model_id(&self, models: &[ModelConfig]) -> Option<String> {`

> 系统设置的默认模型，且必须存在于当前可用模型清单内。
> 运行时注册表的兜底模型只认这里；清单里找不到就返回 `None`，
> 不再回退到「列表里第一个可用模型」。

### 原 L716 · 文档注释
关联代码：`pub fn set_default_model_ref(&mut self, provider: &str, model_id: &str) -> bool {`

> 按 `(provider, 模型名)` 设置默认模型；返回该模型是否在 provider 缓存中。
> `provider` 为空时取第一个包含该模型名的 provider；找不到返回 `false`，
> 且不改动现有默认值。

### 原 L774 · 行注释
关联代码：`let target = dir.path().join("config.json");`

> 目标路径被同名目录占用，rename 必失败；用目录模拟不可覆盖的旧目标。

### 原 L797 · 行注释
关联代码：`let mut provider = ProviderConfig {`

> 旧配置把它存成了 openai-compatible + opencode.ai 地址；必须按地址
> 识别为原生 OpenCode Go，否则请求缺少 x-opencode-session 被 400 拒绝。

### 原 L812 · 行注释
关联代码：`provider.base_url = "https://api.deepseek.com/v1/chat/completions".to_string();`

> 其它地址保持原协议不变。

### 原 L819 · 行注释
关联代码：`let json = r#"{`

> `intent` 配置段已随旧路由栈退役；`AppConfig` 没有 `deny_unknown_fields`，
> 旧配置里的路由字段必须被忽略，而不是让用户的配置变成启动错误。

### 原 L841 · 行注释
关联代码：`let json = r#"{ "models": [], "enabled_tools": [], "intent": {} }"#;`

> 旧配置没有 harness 段，必须按默认预算加载。

### 原 L868 · 行注释
关联代码：`config.enabled_tools.retain(|name| name != "now");`

> 只跑一次：用户后来关掉不会被再次打开。

### 原 L887 · 行注释
关联代码：`config.enabled_tools.retain(|name| name != "shell_kill");`

> 幂等：已是 v4 时再跑一次不变，用户关掉后不会重新打开。

### 原 L896 · 行注释
关联代码：`let mut config = AppConfig {`

> v4 旧配置缺失 project_overview：补齐并升到 5。

### 原 L909 · 行注释
关联代码：`config`

> 幂等：v5 后再跑不再追加，用户关掉也不会被重新打开。

### 原 L922 · 行注释
关联代码：`let mut config = AppConfig {`

> v4 旧配置已含 project_overview：不重复追加，仍升到 5。

### 原 L951 · 行注释
关联代码：`let mut config = AppConfig {`

> v5 旧配置缺失 remember：补齐并升到 6。

### 原 L962 · 行注释
关联代码：`config.enabled_tools.retain(|name| name != "remember");`

> 幂等：v6 后再跑不再追加，用户关掉也不会被重新打开。

### 原 L971 · 行注释
关联代码：`let json = r#"{ "models": [], "enabled_tools": [] }"#;`

> 旧配置没有 memory 段，必须按默认 `file` provider 加载。

### 原 L1048 · 行注释
关联代码：`config.migrate_config();`

> 幂等

## `crates/api/src/dag_runner.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> DAG 任务模式调度器：在 [`ToolLoop`] 之上按依赖图执行隔离、静默的节点回合。
> 节点执行不创建子会话、不写父会话消息、不推送流式事件；
> 状态变更仅经 [`TaskStateStore::save`] 落库并触发 `task_state_updated`。

### 原 L30 · 文档注释
关联代码：`const NODE_RESULT_MAX_CHARS: usize = 2000;`

> 单节点持久化结果的最大字符数。

### 原 L32 · 文档注释
关联代码：`const NODE_ERROR_MAX_CHARS: usize = 500;`

> 单节点错误文本的最大字符数。

### 原 L34 · 文档注释
关联代码：`const UPSTREAM_INPUT_MAX_CHARS: usize = 2000;`

> 注入直接上游结果时的单节点最大字符数。

### 原 L36 · 文档注释
关联代码：`const NODE_SUMMARY_MAX_CHARS: usize = 200;`

> 汇总结果中单节点摘要的最大字符数。

### 原 L38 · 文档注释
关联代码：`const TOTAL_SUMMARY_MAX_CHARS: usize = 4000;`

> 返回给主模型的汇总文本总长上限。

### 原 L41 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> 节点状态。

### 原 L45 · 文档注释
关联代码：`Pending,`

> 等待上游完成。

### 原 L47 · 文档注释
关联代码：`Running,`

> 正在执行。

### 原 L49 · 文档注释
关联代码：`Completed,`

> 执行成功。

### 原 L51 · 文档注释
关联代码：`Failed,`

> 执行失败。

### 原 L53 · 文档注释
关联代码：`Skipped,`

> 因上游失败或取消而跳过。

### 原 L57 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 单个节点的持久化状态。

### 原 L72 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 写入 `session_task_state` 的 DAG 载荷。

### 原 L81 · 文档注释
关联代码：`struct NodeRuntime {`

> 节点执行时叠加角色能力后的运行参数。

### 原 L89 · 文档注释
关联代码：`fn merge_role_permissions(policy: &mut RunPolicy, permissions: &[PermissionRule]) {`

> 把角色权限规则合并进运行策略：已有系统硬拒绝（`Deny`）不可放宽。

### 原 L106 · 文档注释
关联代码：`pub(crate) fn role_max_turns(role: &ResolvedRole, max_turns: usize) -> usize {`

> 角色步数上限收紧运行时回合上限。

### 原 L114 · 文档注释
关联代码：`fn node_runtime(context: &RunContext, role: &ResolvedRole, max_turns: usize) -> NodeRuntime {`

> 把角色能力叠加到节点运行参数：模型、回合上限与工具权限。

### 原 L138 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 解析后的角色执行边界。

### 原 L146 · 文档注释
关联代码：`pub model: Option<ModelSpec>,`

> 角色声明的模型覆盖。

### 原 L148 · 文档注释
关联代码：`pub steps: Option<usize>,`

> 角色声明的回合步数上限。

### 原 L150 · 文档注释
关联代码：`pub permissions: Vec<PermissionRule>,`

> 角色声明的三态权限规则。

### 原 L152 · 文档注释
关联代码：`pub skills: Vec<String>,`

> 角色声明的技能列表。

### 原 L156 · 文档注释
关联代码：`#[derive(Clone)]`

> 单次 DAG 运行所需的上下文快照。

### 原 L169 · 文档注释
关联代码：`pub skills: Arc<agent_features::skills::SkillsService>,`

> 渲染角色技能附录所用服务。

### 原 L171 · 文档注释
关联代码：`pub max_iterations: usize,`

> 单节点回合上限。

### 原 L173 · 文档注释
关联代码：`pub total_turns: usize,`

> 整图共享回合总预算。

### 原 L177 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq)]`

> 单个节点的执行结果：最终输出与本次实际消耗的模型回合数。

### 原 L184 · 文档注释
关联代码：`#[async_trait]`

> 节点执行器抽象；生产实现驱动 [`ToolLoop`] 非流式入口，测试用替身。

### 原 L197 · 文档注释
关联代码：`fn model_turns_from_messages(messages: &[Message], max_turns: usize) -> usize {`

> 按本次可用回合上限执行隔离节点，并统计实际消耗的模型回合。

### 原 L207 · 文档注释
关联代码：`pub struct HarnessNodeExecutor {`

> 生产节点执行器：隔离的静默 `ToolLoop::run` 回合。

### 原 L246 · 行注释
关联代码：`let mut allowed_tools = allowed_tools;`

> 节点回合不能再次开启任务执行器：无论上限是否为空，都显式剔除任务工具。

### 原 L287 · 文档注释
关联代码：`pub struct HarnessDagRunner {`

> `TaskExecutor` 的生产实现：按依赖图调度。

### 原 L321 · 行注释
关联代码：`Ok(TaskRunOutcome {`

> 节点计数已在摘要文本里，这里只回传摘要。

### 原 L331 · 文档注释
关联代码：`fn default_serial_role(prompts: &PromptCatalog) -> ResolvedRole {`

> 默认串行角色：回退到 `EDITOR` 并强制串行。

### 原 L353 · 文档注释
关联代码：`pub(crate) fn resolve_role(`

> 按请求解析角色：目录优先，其次角色配置，最后回退默认串行角色。

### 原 L410 · 文档注释
关联代码：`pub(crate) fn intersect_tools(`

> 角色声明的工具边界与会话上限取交集。

### 原 L429 · 文档注释
关联代码：`fn upstream_of(node: &DagNode, edges: &[DagEdge]) -> Vec<String> {`

> 节点的直接上游：`needs` ∪ `edges.to == node.id`。

### 原 L445 · 文档注释
关联代码：`fn node_input(`

> 拼接节点输入：图 rationale + 本节点 instruction + 直接上游结果摘要。

### 原 L478 · 文档注释
关联代码：`async fn tools_are_read_only(`

> 当前暴露的全部启用工具是否都是只读。
> 勾选集合只决定免确认，未勾选工具经用户确认后仍可执行，因此判断并发安全
> 必须覆盖所有已启用工具，不能只看勾选列表。

### 原 L497 · 文档注释
关联代码：`fn mark_pending_skipped(payload: &mut DagPayload) {`

> 把未开始的节点标记为跳过。

### 原 L506 · 文档注释
关联代码：`fn completed_summary(payload: &DagPayload) -> String {`

> 成功摘要：首行计数 + 每节点单行摘要，按字符截断。

### 原 L527 · 文档注释
关联代码：`fn failure_summary(payload: &DagPayload) -> String {`

> 失败摘要：失败节点 id、错误摘要与跳过数量。

### 原 L558 · 文档注释
关联代码：`fn budget_exhausted_summary(payload: &DagPayload, total_turns: usize) -> String {`

> 整图回合预算耗尽时的失败摘要：明确原因并统计未完成节点。

### 原 L576 · 文档注释
关联代码：`async fn persist_state(`

> 持久化状态并同步取消快照。

### 原 L594 · 文档注释
关联代码：`struct AbortOnDrop {`

> 父 future 被 drop 时中止所有节点任务，并尽力把未完成节点记为 `skipped`。

### 原 L663 · 文档注释
关联代码：`async fn run_dag(`

> 执行整张 DAG 并返回摘要。

### 原 L763 · 行注释
关联代码：`type PendingResolved = (ResolvedRole, Option<Vec<String>>);`

> 收敛待执行节点所需的角色与工具上限，避免过长的元组类型。

### 原 L962 · 文档注释
关联代码：`#[derive(Clone)]`

> 传给测试替身执行器的调用参数。

### 原 L969 · 文档注释
关联代码：`#[derive(Clone)]`

> 测试替身收到的调用记录。

### 原 L981 · 文档注释
关联代码：`struct FakeExecutor {`

> 可编程的测试节点执行器，同时统计并发度。

### 原 L1056 · 文档注释
关联代码：`#[derive(Default)]`

> 记录每次 `save` 的测试存储。

### 原 L1100 · 行注释
关联代码：`let mut tools = ToolRegistry::new();`

> 并发调度测试只启用只读工具，避免写工具使节点退化为串行。

## `crates/api/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod agents;`

> tauri 无关的应用装配根与命令实现层。
> 这里承载 [`AppState`] 与各域命令的纯 Rust 实现：`desktop` 用
> `#[tauri::command]` 包装它们，`agent-server` 用 JSON-RPC method 包装它们。
> 本 crate 及其依赖都不认识 Tauri。

## `crates/api/src/lifecycle.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::{AppError, Result};`

> 会话生命周期的纯 Rust 实现。
> 覆盖摘要查询 / 强制生成，以及生命周期配置的读写。自动摘要与自动归档
> 的触发逻辑在 `agent_features::session::lifecycle`，这里只做入口。

### 原 L13 · 文档注释
关联代码：`pub async fn get_session_summaries(`

> 列出某会话已生成的全部摘要，按时间倒序。

### 原 L22 · 文档注释
关联代码：`pub async fn force_generate_summary(state: &AppState, session_id: String) -> Result<()> {`

> 忽略阈值，强制为会话生成一次摘要。
> 仍然受「消息太少不值得总结」等内部条件约束；会话不存在时返回
> `NotFound`。

### 原 L41 · 文档注释
关联代码：`pub async fn get_lifecycle_config(state: &AppState) -> Result<LifecycleConfig> {`

> 读取当前生命周期配置（摘要间隔、归档阈值等）。

### 原 L46 · 文档注释
关联代码：`pub async fn update_lifecycle_config(state: &AppState, config: LifecycleConfig) -> Result<()> {`

> 覆盖生命周期配置并落盘。
> 立即写入内存状态；正在进行的归档检查使用新值，不回溯已归档会话。

## `crates/api/src/mcp.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> MCP（Model Context Protocol）连接管理的纯 Rust 实现。
> 负责 server 的增删、连接生命周期、工具级配置与健康统计。MCP 工具会
> 动态注册进 `ToolRegistry`，与内置工具走同一套调用路径。

### 原 L14 · 文档注释
关联代码：`pub async fn list_mcp_connections(state: &AppState) -> Result<Vec<ConnectionInfo>> {`

> 列出所有 MCP 连接及其当前状态（`ready` / `degraded` / `failed` 等）。

### 原 L19 · 文档注释
关联代码：`pub async fn add_mcp_server(`

> 新增 MCP server：校验运行时、立即连接、成功后才写入配置。
> `runtime` 为空或 `"auto"` 表示不指定运行时；其他取值必须能解析且通过
> 可用性校验，否则返回 `InvalidInput`。返回连接信息。

### 原 L30 · 行注释
关联代码：`if let Some(ref rt_str) = runtime {`

> 指定了运行时就先校验可用性。

### 原 L54 · 行注释
关联代码：`state.mcp.connect(&config).await?;`

> 先连接；连不上就不落配置。

### 原 L57 · 行注释
关联代码：`{`

> 写入配置。

### 原 L64 · 行注释
关联代码：`let infos = state.mcp.list_connections().await;`

> 返回连接信息。

### 原 L71 · 文档注释
关联代码：`pub async fn remove_mcp_server(state: &AppState, id: String) -> Result<()> {`

> 断开并从配置中移除 MCP server。

### 原 L73 · 行注释
关联代码：`state.mcp.disconnect(&id).await?;`

> 先断开连接。

### 原 L76 · 行注释
关联代码：`{`

> 再从配置里删除。

### 原 L86 · 文档注释
关联代码：`pub async fn connect_mcp_server(state: &AppState, id: String) -> Result<()> {`

> 按配置连接一个已登记的 MCP server；`id` 不存在时返回 `NotFound`。

### 原 L101 · 文档注释
关联代码：`pub async fn disconnect_mcp_server(state: &AppState, id: String) -> Result<()> {`

> 断开连接但保留配置，之后仍可 [`connect_mcp_server`]。

### 原 L106 · 文档注释
关联代码：`pub async fn restart_mcp_server(state: &AppState, id: String) -> Result<()> {`

> 重启 MCP server：先断开、等待 200ms 让进程干净退出，再重新连接。

### 原 L118 · 行注释
关联代码：`state.mcp.disconnect(&id).await?;`

> 必须先断开，再重连。

### 原 L120 · 行注释
关联代码：`tokio::time::sleep(std::time::Duration::from_millis(200)).await;`

> 留一点时间确保旧进程完全退出。

### 原 L125 · 文档注释
关联代码：`pub async fn get_mcp_server_logs(state: &AppState, id: String) -> Result<Vec<String>> {`

> 读取某个 MCP 连接的 stderr 日志（供排查启动失败）。

### 原 L130 · 文档注释
关联代码：`pub async fn update_mcp_tool_config(`

> 更新某个 MCP 工具的配置（启用状态与确认模式）。
> `confirmation` 是 `ConfirmationMode::parse` 能识别的字符串（如 `always`、
> `never`）。配置真正发生变化且连接处于 `ready`/`degraded` 时，会自动
> 热重载该 server；连接不存在时静默返回 `Ok`。

### 原 L170 · 行注释
关联代码：`if needs_reconnect {`

> 配置确实变了且 server 正在运行：热重载使其生效。

### 原 L198 · 文档注释
关联代码：`pub async fn update_mcp_startup_policy(`

> 更新某个 MCP server 的启动策略。
> 每个参数都是可选的：`None` 表示保持原值。`priority` 传负数表示清空为
> `None`（不参与启动排序）。server 不存在时静默返回 `Ok`。

### 原 L233 · 文档注释
关联代码：`pub async fn get_mcp_connection_stats(state: &AppState, id: String) -> Result<ConnectionStats> {`

> 读取某个 MCP 连接的健康与调用统计；连接不存在时返回 `NotFound`。

## `crates/api/src/memory.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> 记忆域的纯 Rust 实现。
> 记忆是工作区/全局目录下的薄 Markdown 文件（`memory/MEMORY.md`），
> 也可通过配置选择通用 MCP 桥 provider。`desktop` 与 `agent-server`
> 都只做参数转发，不复制这里的逻辑。

### 原 L23 · 文档注释
关联代码：`pub(crate) const MEMORY_RECALL_TIMEOUT_SECS: u64 = 10;`

> 每轮记忆召回的硬超时（秒）；超时按「无记忆」降级，不阻塞回合。

### 原 L26 · 文档注释
关联代码：`pub struct StateMemoryWriter {`

> 让 `remember` 工具经当前共享配置调用 [`MemoryService`] 的适配器。

### 原 L28 · 文档注释
关联代码：`pub config: Arc<Mutex<crate::config::AppConfig>>,`

> 共享应用配置；每次写入时现取 `memory` 段，改配置立即生效。

### 原 L30 · 文档注释
关联代码：`pub memory: MemoryService,`

> 共享记忆服务。

### 原 L45 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]`

> 记忆文件的作用域。

### 原 L49 · 文档注释
关联代码：`Project,`

> 当前工作区级记忆文件。

### 原 L51 · 文档注释
关联代码：`Global,`

> 全局记忆文件。

### 原 L55 · 文档注释
关联代码：`#[derive(Clone, Debug, Serialize)]`

> 读写记忆文件时返回的视图。

### 原 L58 · 文档注释
关联代码：`pub global_path: String,`

> 全局记忆文件路径。

### 原 L60 · 文档注释
关联代码：`pub global_content: String,`

> 全局记忆文件内容；不存在时为空串。

### 原 L62 · 文档注释
关联代码：`pub project_path: Option<String>,`

> 工作区记忆文件路径；无法解析工作区时为 `None`。

### 原 L64 · 文档注释
关联代码：`pub project_content: Option<String>,`

> 工作区记忆文件内容；无工作区时为 `None`。

### 原 L68 · 文档注释
关联代码：`pub fn export_legacy_memories(db: &Database, global_config_dir: &Path) -> Result<bool> {`

> 一次性把旧 SQLite `memories` 表导出到全局记忆文件。
> 幂等：setting `legacy_memory_exported` 为 `"1"` 时直接跳过（返回 `false`）；
> 首次运行无论有没有旧数据都会写入标记，避免重复检查。返回是否实际导出了内容。

### 原 L85 · 文档注释
关联代码：`pub async fn get_memory_config(state: &AppState) -> MemoryConfig {`

> 读取当前记忆配置。

### 原 L91 · 文档注释
关联代码：`pub async fn update_memory_config(state: &AppState, config: MemoryConfig) -> Result<MemoryConfig> {`

> 更新并持久化记忆配置。
> 先校验新配置，再替换内存中的值并保存；保存失败时回滚旧值并返回错误。

### 原 L105 · 文档注释
关联代码：`pub async fn resolve_memory_workspace(`

> 解析记忆文件使用的额外工作区路径。
> 参数指向存在的目录时直接采用；否则回退到全局 `default_workspace`（若存在目录）；
> 都没有则返回 `None`。

### 原 L128 · 文档注释
关联代码：`pub async fn read_memory_files(`

> 读取全局与（可选）工作区记忆文件。

### 原 L152 · 文档注释
关联代码：`pub async fn write_memory_file_for_scope(`

> 覆盖写指定作用域的记忆文件，返回实际写入路径。
> `project` 作用域必须先解析出工作区，否则返回 `InvalidInput`。

## `crates/api/src/model.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::{AppError, Result};`

> 模型配置的纯 Rust 实现。
> v2 起模型清单是 provider 缓存的派生数据，不再单独持久化：`get_models`
> 把 `(provider, 模型名)` 展开成瞬态列表，默认模型用 [`ModelRef`] 表达。
> `desktop` 与 `agent-server` 都只做参数转发，不复制这里的逻辑。

### 原 L12 · 文档注释
关联代码：`pub async fn get_models(state: &AppState) -> Result<Vec<ModelInfo>> {`

> 列出模型（仅限 provider 注册表中已注册的）。
> 注册意味着「有有效 API key 或本身无需 key」，因此这里天然过滤掉了配置里
> 残留的失效模型。

### 原 L28 · 文档注释
关联代码：`pub async fn set_default_model(state: &AppState, provider: String, id: String) -> Result<()> {`

> 把指定 `(provider, 模型)` 设为默认模型；不在 provider 缓存中时返回 `NotFound`。

### 原 L39 · 行注释
关联代码：`state.providers.lock().await.set_default_model_id(Some(&id));`

> 运行时注册表的兜底模型立即跟随系统设置，不必等重启。

### 原 L44 · 文档注释
关联代码：`pub async fn get_default_model(state: &AppState) -> Result<Option<crate::config::ModelRef>> {`

> 读取当前默认模型引用；未设置时返回 `Ok(None)`。

## `crates/api/src/overview.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::{BTreeMap, HashSet};`

> 项目概况服务层：审批、单飞、后台刷新、失败冷却、模型调用与合并事件。
> 纯逻辑（指纹、L1 事实、快照存储、提示词组装）在 `agent_features::overview`，
> 这里只负责把它们与模型调用、审批通道和数据库串起来。

### 原 L23 · 文档注释
关联代码：`const RETRY_COOLDOWN_SECS: i64 = 600;`

> 失败冷却时间：同一指纹在 10 分钟内不重复尝试。

### 原 L25 · 文档注释
关联代码：`const DEFAULT_MODEL_TIMEOUT_SECS: u64 = 180;`

> 默认模型调用硬超时（秒）。

### 原 L28 · 文档注释
关联代码：`#[async_trait::async_trait]`

> 模型调用抽象：生产走默认模型，测试可注入假实现。

### 原 L31 · 文档注释
关联代码：`async fn complete(&self, prompt_id: &str, user_prompt: String) -> Result<String, String>;`

> 按提示词 id 与 user prompt 调用模型，返回模型原文。

### 原 L35 · 文档注释
关联代码：`pub struct DefaultOverviewModel {`

> 生产模型实现：使用系统默认模型与当前提示词快照。

### 原 L42 · 文档注释
关联代码：`pub fn new(`

> 用共享 provider 注册表与提示词快照构造。

### 原 L67 · 行注释
关联代码：`provider.prompt(&system_prompt, &user_prompt, None),`

> 概览生成没有会话上下文，不设缓存路由键。

### 原 L76 · 文档注释
关联代码：`#[derive(Clone)]`

> 后台任务所需的共享句柄（不持有触发会话资源）。

### 原 L85 · 文档注释
关联代码：`fn lock_store(mutex: &StdMutex<()>) -> MutexGuard<'_, ()> {`

> 取存储锁；锁中毒时取回内部值，避免单个失败拖垮全部后续请求。

### 原 L93 · 文档注释
关联代码：`pub struct OverviewService {`

> 项目概况服务。

### 原 L98 · 文档注释
关联代码：`inflight: Arc<Mutex<HashSet<String>>>,`

> 单飞 key：规范化 workspace root。

### 原 L100 · 文档注释
关联代码：`store_lock: Arc<StdMutex<()>>,`

> 串行化 store 读改写（只包同步文件操作，不跨 await 持有）。

### 原 L105 · 文档注释
关联代码：`pub fn new(`

> 生产构造：模型走默认 provider。

### 原 L116 · 文档注释
关联代码：`pub fn with_model(`

> 测试 / 依赖注入构造：模型可替换。

### 原 L140 · 文档注释
关联代码：`pub fn on_branch_merged(`

> 归档合并成功后调用：优先提升会话快照，否则把基线快照标 stale 并写入变更信号。

### 原 L153 · 文档注释
关联代码：`async fn resolve_branch_key(&self, root: &Path, session_id: Option<&str>) -> String {`

> 解析快照使用的分支 key：会话分支 → git 当前分支 → `"*"`。

### 原 L233 · 行注释
关联代码：`let old = match old {`

> 无快照：首次生成必须审批，拒绝时不落文件。

### 原 L272 · 行注释
关联代码：`if !is_stale && !request.refresh {`

> 非 stale 且不强制刷新：直接投影旧快照。

### 原 L283 · 行注释
关联代码：`if request.refresh {`

> 强制刷新：审批后同步重生成，即使指纹未变。

### 原 L329 · 行注释
关联代码：`if in_cooldown(&old, &current) {`

> stale 懒刷新：先看失败冷却。

### 原 L349 · 行注释
关联代码：`let key = normalize_key(&root);`

> 单飞：同一 workspace root 同时只允许一个后台刷新。

### 原 L415 · 文档注释
关联代码：`async fn run_generate(`

> 同步生成并落盘一份新快照。

### 原 L478 · 文档注释
关联代码：`async fn record_failure(`

> 记录一次失败：保留旧 sections，只更新失败字段。

### 原 L503 · 文档注释
关联代码：`fn change_signal_for(old: &OverviewProfile, current: &Fingerprints) -> String {`

> 生成变更信号：指纹差异 + 合并事件带入的信号。

### 原 L515 · 文档注释
关联代码：`fn in_cooldown(old: &OverviewProfile, current: &Fingerprints) -> bool {`

> 是否命中同一指纹的失败冷却。

### 原 L531 · 文档注释
关联代码：`fn normalize_key(root: &Path) -> String {`

> 规范化工作区根，用于单飞 key。

### 原 L546 · 文档注释
关联代码：`fn project_sections(`

> 按 section 过滤投影分节；不给 section 时固定返回 5 节。

## `crates/api/src/persona.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::Result;`

> 人设域的纯 Rust 实现。
> 人设 = 角色提示词 + 关联记忆 + 可选模型覆盖。会话可以绑定人设，也可以
> 由 [`resolve_persona`] 按消息内容自动匹配。`desktop` 与 `agent-server`
> 都只做参数转发，不复制这里的逻辑。

### 原 L14 · 文档注释
关联代码：`#[derive(serde::Deserialize)]`

> 选择人设的两种传参形态：按 id，或按名称对象。

### 原 L22 · 文档注释
关联代码：`pub async fn create_persona(state: &AppState, params: CreatePersonaParams) -> Result<PersonaInfo> {`

> 新建人设，返回落库后的完整记录。

### 原 L27 · 文档注释
关联代码：`pub async fn list_personas(state: &AppState) -> Result<Vec<PersonaInfo>> {`

> 列出全部人设（含内置）。

### 原 L32 · 文档注释
关联代码：`pub async fn get_persona(state: &AppState, id: String) -> Result<PersonaInfo> {`

> 按 id 读取单个人设；不存在时返回 `NotFound`。

### 原 L37 · 文档注释
关联代码：`pub async fn update_persona(`

> 更新人设的指定字段；未提供的字段保持原值。

### 原 L46 · 文档注释
关联代码：`pub async fn delete_persona(state: &AppState, id: String) -> Result<()> {`

> 删除人设；关联的记忆不会被删除，只解除关联。

### 原 L51 · 文档注释
关联代码：`pub async fn resolve_persona(`

> 为一条消息解析应当使用的人设。
> `active_persona_id` 是会话当前绑定的人设（`None` 表示没有）。返回人设
> 本体与选择方式：`manual`（会话绑定）、`auto`（按内容匹配）、`default`
> （内置默认）。四种解析结果都没有时返回 `NotFound`。

### 原 L83 · 文档注释
关联代码：`#[derive(serde::Serialize)]`

> [`resolve_persona`] 的返回体。

### 原 L87 · 文档注释
关联代码：`pub mode: String,`

> 选择方式：`manual` / `auto` / `default`。

### 原 L91 · 行注释
关联代码：`pub async fn bind_persona_project(`

> ── 项目绑定 ──

### 原 L93 · 文档注释
关联代码：`pub async fn bind_persona_project(`

> 把人设绑定到项目目录。
> `auto_select`：`Some(true)` 表示在该项目里自动选中此人设，`None` 等价于
> `false`（仅登记绑定关系）。

### 原 L109 · 文档注释
关联代码：`pub async fn unbind_persona_project(`

> 解除人设与项目目录的绑定。

## `crates/api/src/project_env.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::Result;`

> 项目运行时绑定的纯 Rust 实现。
> 这些操作是应用特有的：它们把项目目录登记进应用数据库，并持久化扫描
> 出的运行时版本需求。工具链引擎本身在 `agent_runtime::toolchain`。

### 原 L13 · 文档注释
关联代码：`pub async fn scan_project(_state: &AppState, path: String) -> Result<ProjectScanResult> {`

> 扫描项目目录，识别 `.nvmrc`、`rust-toolchain.toml` 等文件里的版本要求。
> 只读：不写数据库、不安装任何东西。

### 原 L21 · 文档注释
关联代码：`pub async fn add_bound_project(state: &AppState, path: String) -> Result<BoundProject> {`

> 扫描并登记一个项目（扫描 + 持久化），返回含 id 与需求的绑定记录。

### 原 L26 · 文档注释
关联代码：`pub async fn list_bound_projects(state: &AppState) -> Result<Vec<BoundProject>> {`

> 列出所有已绑定项目及其运行时需求。
> 与 `list_projects` 的区别：这里返回的是**运行时绑定**（`BoundProject`），
> 带扫描出的版本要求，供工具链页面使用；`list_projects` 只返回工作区记录。

### 原 L34 · 文档注释
关联代码：`pub async fn remove_bound_project(state: &AppState, id: String) -> Result<()> {`

> 按 id 移除项目绑定。
> 只删除绑定记录与需求快照，不会删除项目目录，也不卸载任何运行时。

### 原 L41 · 文档注释
关联代码：`pub async fn sync_project(state: &AppState, id: String) -> Result<SyncResult> {`

> 把项目的运行时版本同步到需求版本（缺失的版本会先安装）。
> 返回逐步执行结果；部分失败时 `success=false` 并带 `error`，但已成功的
> 步骤不会回滚。

## `crates/api/src/project.rs`

### 原 L1 · 模块文档
关联代码：`use chrono::Utc;`

> 项目（工作区）的纯 Rust 实现。
> 项目只是一条「名字 + 路径」记录，用于把会话分组、给 planner 提供工作
> 目录。运行时绑定属于另一套机制，见 `project_env`。

### 原 L22 · 文档注释
关联代码：`pub async fn list_projects(state: &AppState) -> Result<Vec<Project>> {`

> 列出全部项目。

### 原 L28 · 文档注释
关联代码：`pub async fn create_project(state: &AppState, name: String, path: String) -> Result<Project> {`

> 新建项目。`path` 不做存在性校验，允许先登记后创建目录。

### 原 L45 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 项目目录文件：名字、相对路径、是否目录、大小。

### 原 L54 · 文档注释
关联代码：`pub async fn list_project_files(`

> 列出项目目录文件（深度 3，最多 200 条，目录排在前）。

### 原 L99 · 文档注释
关联代码：`pub async fn delete_project(state: &AppState, id: String) -> Result<()> {`

> 删除项目。
> 属于该项目的会话不会被删除，只会把 `project_id` 置空（解除关联）。

### 原 L104 · 行注释
关联代码：`db.set_sessions_project_null(&id)?;`

> 先解除会话关联：把该项目的会话 `project_id` 置为 NULL。

### 原 L109 · 文档注释
关联代码：`pub async fn get_project_sessions(state: &AppState, project_id: String) -> Result<Vec<DbSession>> {`

> 列出某项目下的全部会话（含已归档），不含子代理子会话。

### 原 L119 · 文档注释
关联代码：`fn validate_relative_path(path: &str) -> Result<()> {`

> 校验前端传入的相对路径，禁止 `..` 越界。

### 原 L132 · 文档注释
关联代码：`async fn open_project_git(state: &AppState, project_id: &str) -> Result<GitIntegration> {`

> 读取项目路径并打开 git 集成。

### 原 L142 · 文档注释
关联代码：`pub async fn get_project_changes(`

> 列出项目相对 HEAD 有改动的文件；非 git 仓库返回空列表。

### 原 L151 · 文档注释
关联代码：`pub async fn get_project_diff(`

> 输出项目单个文件相对 HEAD 的 diff；非 git 仓库返回占位文本。

### 原 L162 · 文档注释
关联代码：`async fn project_root(state: &AppState, project_id: &str) -> Result<std::path::PathBuf> {`

> 读取项目记录并返回项目根目录（与 `get_project_changes` 一致）。

### 原 L171 · 文档注释
关联代码：`pub async fn get_project_tree(`

> 项目文件树（只读）。

### 原 L181 · 文档注释
关联代码：`pub async fn search_project_files(`

> 按子串搜索项目文件（只读）。

### 原 L192 · 文档注释
关联代码：`pub async fn read_project_file(`

> 读取项目内单个文件的内容（只读，256KB 截断）。

### 原 L203 · 文档注释
关联代码：`pub async fn get_project_file_pair(`

> 读取项目单文件相对 HEAD 的旧/新全文对（只读），供前端 diff 组件使用。

### 原 L214 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 会话当前 Git 状态（分支绑定、基线、worktree 改动与归档标记）。

### 原 L226 · 文档注释
关联代码：`pub async fn project_git_status(state: &AppState, project_id: &str) -> Result<GitStatusInfo> {`

> 查询项目 Git 概览；未初始化仓库返回 `initialized = false`。

### 原 L235 · 文档注释
关联代码：`pub async fn init_project_git(state: &AppState, project_id: &str) -> Result<GitStatusInfo> {`

> 初始化项目 Git 仓库并提交现有文件；已初始化时幂等返回当前状态。

### 原 L242 · 文档注释
关联代码：`pub async fn project_git_branches(state: &AppState, project_id: &str) -> Result<Vec<BranchInfo>> {`

> 列出项目本地与远端分支。

### 原 L248 · 文档注释
关联代码：`pub async fn project_git_log(`

> 读取项目最近若干条提交记录。

### 原 L258 · 文档注释
关联代码：`pub async fn project_git_commit(`

> 提交项目工作区全部改动；空提交信息直接拒绝。

### 原 L273 · 文档注释
关联代码：`pub async fn project_git_create_branch(`

> 在项目仓库创建分支。

### 原 L283 · 文档注释
关联代码：`pub async fn project_git_switch_branch(`

> 切换项目工作区分支；工作区有未提交改动且目标分支不同时拒绝（不自动 stash）。

### 原 L298 · 文档注释
关联代码：`pub async fn project_git_delete_branch(`

> 删除项目仓库分支。

### 原 L308 · 文档注释
关联代码：`pub async fn project_git_pull(state: &AppState, project_id: &str) -> Result<String> {`

> 仅快进拉取远端更新。

### 原 L314 · 文档注释
关联代码：`pub async fn project_git_push(state: &AppState, project_id: &str) -> Result<String> {`

> 推送当前分支；只应由用户显式点击触发，API 不做自动调用。

### 原 L320 · 文档注释
关联代码：`fn count_unmerged_commits(worktree: &Path, base_commit: &str) -> usize {`

> 统计 worktree 相对基线新增的提交数；无法解析时按 0 计。

### 原 L336 · 文档注释
关联代码：`pub(crate) fn session_worktree_parts(session: &DbSession) -> Result<(Vec<String>, usize, bool)> {`

> 读取会话 worktree 的脏文件列表、未合并提交数以及是否存在 worktree 目录。
> 无 worktree 字段或目录不存在时返回空列表、0 与 `false`。

### 原 L356 · 文档注释
关联代码：`pub async fn session_git_status(state: &AppState, session_id: &str) -> Result<SessionGitStatus> {`

> 读取会话的 Git 状态：分支绑定、worktree 未提交改动与未合并提交数。

### 原 L375 · 文档注释
关联代码：`fn validate_project_relative_path(path: &str) -> Result<()> {`

> 校验项目内文件相对路径：拒绝绝对路径与 `..` 段。

### 原 L421 · 行注释
关联代码：`assert!(agent_features::workspace::tree::read_file(dir.path(), "../outside.txt").is_err());`

> 越界路径必须被拒绝。

## `crates/api/src/prompt_registry.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::PathBuf;`

> 提示词注册表：列出生效正文、写入/删除全局与项目覆盖层。
> 写操作完成后立即重载快照并广播 `prompt_catalog_updated`，不等待
> 文件监听的防抖窗口，保证同一回合内后续读取看到新正文。

### 原 L13 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize)]`

> 一条提示词在 UI 上的完整视图。

### 原 L20 · 文档注释
关联代码：`pub source: String,`

> `builtin` / `global` / `project`。

### 原 L22 · 文档注释
关联代码：`pub path: Option<String>,`

> 覆盖文件路径；内置默认没有路径。

### 原 L25 · 文档注释
关联代码：`pub invalid: bool,`

> 该 id 存在被忽略的无效覆盖文件。

### 原 L29 · 文档注释
关联代码：`pub fn list_catalog(state: &AppState) -> Vec<PromptCatalogItem> {`

> 列出全部生效提示词，按分类与 id 排序。

### 原 L48 · 文档注释
关联代码：`pub fn save_override(`

> 写入一层覆盖；关键类别拒绝空白正文。

### 原 L67 · 文档注释
关联代码：`pub fn reset_override(`

> 删除单个覆盖；返回是否真的删掉了。

### 原 L84 · 文档注释
关联代码：`pub fn reset_all_overrides(state: &AppState, scope: OverrideScope) -> Result<usize, PromptError> {`

> 清空一层覆盖；返回删除数量。

## `crates/api/src/prompt.rs`

### 原 L1 · 模块文档
关联代码：`use chrono::Utc;`

> 系统提示词库的纯 Rust 实现。
> 与「会话自己的系统提示词」不同：这里是可复用的提示词模板，其中最多
> 一条被标记为默认值，新建会话时使用。`desktop` 与 `agent-server` 都只做
> 参数转发，不复制这里的逻辑。

### 原 L15 · 文档注释
关联代码：`pub async fn create_system_prompt(`

> 新建提示词模板。新模板**不会**自动成为默认值。

### 原 L34 · 文档注释
关联代码：`pub async fn list_system_prompts(state: &AppState) -> Result<Vec<SystemPrompt>> {`

> 列出全部提示词模板。

### 原 L40 · 文档注释
关联代码：`pub async fn delete_system_prompt(state: &AppState, id: String) -> Result<()> {`

> 删除提示词模板；删除默认模板后「默认」为空，而不是自动转移给别的模板。

### 原 L46 · 文档注释
关联代码：`pub async fn set_default_system_prompt(state: &AppState, id: String) -> Result<()> {`

> 把指定模板设为唯一默认值（其余模板的 `is_default` 会被清空）。

### 原 L52 · 文档注释
关联代码：`pub async fn get_default_system_prompt(state: &AppState) -> Result<Option<SystemPrompt>> {`

> 读取默认提示词模板；未设置时返回 `Ok(None)`。

## `crates/api/src/provider_fetch.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 从 provider 的 `/models` 拉取模型清单并规范化。
> 各家返回形状不同：OpenAI 兼容是 `{"data":[{"id":..}]}`，Gemini 是
> `{"models":[{"name":"models/.."}]}`，Ollama 是 `{"models":[{"name":".."}]}`。

### 原 L13 · 文档注释
关联代码：`pub fn normalize_models(client: ClientKind, body: &Value) -> Vec<CachedModel> {`

> 把 provider 返回的模型清单 JSON 规范化成 [`CachedModel`]。
> 按 [`ClientKind`] 分派形状：OpenAI 系（含 Anthropic 的 `data[].id`）用
> `data[].id`；Gemini 用 `models[].name`（去掉 `models/` 前缀）；Ollama 用
> `models[].name`。字段缺失或形状不符时返回空 vec，不 panic。

### 原 L47 · 行注释
关联代码：`ClientKind::OpenAi`

> OpenAI / Anthropic / Groq / DeepSeek / Moonshot / OpenAiCompatible / OpenCodeGo 都用 `data[].id`。

### 原 L62 · 文档注释
关联代码：`fn origin_of(url: &str) -> String {`

> 从 URL 取出 `scheme://host[:port]`，用于拼接原生模型清单端点。

### 原 L76 · 文档注释
关联代码：`fn openai_models_base(url: &str) -> String {`

> OpenAI 兼容的模型清单前缀：去掉已知的 `/chat/completions` 后缀。

### 原 L85 · 文档注释
关联代码：`fn anthropic_models_base(url: &str) -> String {`

> Anthropic 的模型清单前缀：去掉 `/messages` 后缀。

### 原 L94 · 文档注释
关联代码：`fn apply_headers(`

> 把附加请求头追加到请求构造器上（后写覆盖同名头）。
> header 值属于只写凭证，调用方不得把它写入日志或错误信息。

### 原 L107 · 文档注释
关联代码：`pub async fn fetch_models(`

> 从 provider 的 `/models` 拉取模型清单。
> `base_url` 为空时直接报错（预设默认地址由调用方补齐）。失败返回错误，
> 调用方应保留旧缓存。

## `crates/api/src/provider.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::{BTreeMap, HashMap};`

> Provider（模型服务商）配置的纯 Rust 实现。
> provider 只保存凭证（`api_key` + `base_url` + 附加 headers）与从 `/models`
> 拉取的缓存；内置预设只是模板，用户可添加任意自定义 provider。模型清单是
> 派生数据，会话里按 `(provider, model)` 选择。

### 原 L20 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 前端展示用的 provider 状态。
> 只暴露 header 键名（`header_keys`），绝不包含 header 值与 api_key。

### 原 L27 · 文档注释
关联代码：`pub client: ClientKind,`

> 实际使用的底层协议。

### 原 L29 · 文档注释
关联代码：`pub configured: bool,`

> 是否已配置完成（无需 key 的 provider 与自定义 provider 恒为 true）。

### 原 L31 · 文档注释
关联代码：`pub enabled: bool,`

> 用户是否启用了该 provider。

### 原 L34 · 文档注释
关联代码：`pub header_keys: Vec<String>,`

> 附加请求头键名（不含值）。

### 原 L36 · 文档注释
关联代码：`pub is_custom: bool,`

> 是否为不在内置预设中的自定义 provider。

### 原 L43 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 可选择的模型条目。

### 原 L61 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, Default)]`

> RPC 传入的模型条目（新增/编辑自定义 provider 时手填或预置）。

### 原 L71 · 文档注释
关联代码：`pub fn validate_provider_id(id: &str) -> Result<()> {`

> 校验 provider id：非空、首字符 `[a-z0-9]`、其余 `[a-z0-9_-]`、长度 ≤64。

### 原 L88 · 文档注释
关联代码：`pub fn merge_models(existing: &mut Vec<CachedModel>, fetched: Vec<CachedModel>) {`

> 非破坏合并模型清单：保留已有 id 的条目（含手填名称与 context_window），
> 只追加远程返回的新 id。

### 原 L98 · 文档注释
关联代码：`pub fn build_provider_statuses(config: &AppConfig) -> Vec<ProviderStatus> {`

> 纯函数：从配置计算全部 provider 的展示状态（不触发网络）。
> 先输出全部预设（若配置中有覆盖则合并覆盖项），再追加不在预设中的自定义
> provider。

### 原 L111 · 行注释
关联代码：`let configured = stored.is_some() && (!spec.requires_api_key || !api_key.is_empty());`

> 预设必须先有持久化配置条目才算已配置；否则本地预设（无需 API Key）
> 移除后会因「无需 key」重新变成已配置，导致永远删不掉。

### 原 L190 · 文档注释
关联代码：`pub async fn list_providers(state: &AppState) -> Result<Vec<ProviderStatus>> {`

> 列出所有 provider 的配置状态（不触发网络）。

### 原 L196 · 文档注释
关联代码：`async fn resync_registry(state: &AppState) {`

> 把 provider 缓存展开进运行时注册表（按裸模型名建客户端）。

### 原 L206 · 行注释
关联代码：`registry.set_default_model_id(default_model_id.as_deref());`

> 默认模型也跟着配置走：删掉或被禁用时自动清空，避免指向不存在的 id。

### 原 L210 · 文档注释
关联代码：`pub async fn fetch_provider_models(`

> 从 provider 的 `/models` 拉取模型清单并合并写入配置缓存。
> 非预设且未存储的 id 直接报错；预设未存储时先 upsert 再合并保存（首次拉取
> 覆盖预设模板）。网络失败返回错误且不改动旧缓存。已有模型条目的名称与
> `context_window` 不被覆盖或删除。key 优先用 provider 级钥匙串。

### 原 L272 · 行注释
关联代码：`config.upsert_provider(ProviderConfig {`

> 预设首次拉取：落地一份最小配置，后续由用户补 key/启用。

### 原 L299 · 文档注释
关联代码：`fn convert_models(inputs: Vec<ProviderModelInput>) -> Vec<CachedModel> {`

> 把手填模型条目转换为缓存模型（name 为空时回退 id）。

### 原 L319 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 完整配置（或更新）一个 provider：存 key + url + 元数据，并拉取模型缓存。
> `Option` 字段为 `Some` 时覆盖（headers 传 `Some(空 map)` 清空），`None`
> 保留原值。`_enabled_models` 为兼容旧 RPC 保留，已被忽略。

### 原 L370 · 行注释
关联代码：`entry.api_key = if key_stored {`

> keychain 成功就不落明文；失败才回落到配置。

### 原 L381 · 行注释
关联代码：`let _ = fetch_provider_models(state, &provider).await;`

> 拉取失败保留旧缓存；随后把最新配置同步进注册表（fetch 内部也会同步）。

### 原 L387 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 增量更新 provider 配置；`None` 字段保持原值。

### 原 L414 · 文档注释
关联代码：`pub async fn remove_provider(state: &AppState, provider: String) -> Result<()> {`

> 移除一个 provider：删除配置、keychain 并同步注册表。

### 原 L434 · 文档注释
关联代码：`pub async fn get_provider_models(`

> 列出某 provider 的缓存模型（缺缓存时回退内置目录）。

### 原 L461 · 文档注释
关联代码：`pub async fn get_available_models(`

> 按 provider 分组返回全部缓存模型（供会话模型选择器）。

## `crates/api/src/session/harness.rs`

### 原 L1 · 模块文档
关联代码：`use super::*;`

> 统一 harness 回合循环、段收尾与流式事件适配。

### 原 L5 · 文档注释
关联代码：`pub(crate) struct SegmentOutcome {`

> 一段执行的汇总结果，供段循环构造 [`SegmentSummary`]。

### 原 L14 · 文档注释
关联代码：`pub(crate) fn merge_stream_end(current: SegmentEnd, incoming: SegmentEnd) -> SegmentEnd {`

> 合并流事件对应的段结束原因：`Failed` 为粘性，不会被后续 `TurnLimitReached` 覆盖。

### 原 L83 · 文档注释
关联代码：`pub(crate) fn segment_summary(outcome: &SegmentOutcome, pending: Vec<String>) -> SegmentSummary {`

> 用段结果与当前待办构造决策摘要。

### 原 L95 · 文档注释
关联代码：`pub(crate) fn failed_outcome(error: &AppError) -> SegmentOutcome {`

> 构造流启动失败时的段结果，使错误进入统一的 tracker 决策与终态路径。

### 原 L106 · 文档注释
关联代码：`#[derive(Debug, Default)]`

> 段内模型回合计数：一条模型回复（含同轮多个并行工具调用）只计 1 回合。

### 原 L114 · 文档注释
关联代码：`fn on_content(&mut self) {`

> 文本增量属于当前回合；若上一回合已结束则开始新回合。

### 原 L119 · 文档注释
关联代码：`fn on_tool_call(&mut self) {`

> 工具调用属于当前回合（同一回复里的多个调用不重复计回合）。

### 原 L124 · 文档注释
关联代码：`fn on_tool_result(&mut self) {`

> 工具结果返回意味着本轮助手回复结束，下一条文本/工具调用进入下一回合。

### 原 L136 · 文档注释
关联代码：`fn turns(&self) -> usize {`

> 可计费回合数：至少 1，避免无模型输出的异常段零计费。

### 原 L142 · 文档注释
关联代码：`pub(crate) async fn consume_segment_stream(`

> 消费一段流式事件：落库工具调用/结果并写日志；`app_handle` 为 `None` 时
> 不向前端推任何实时事件（非流式路径复用同一套持久化逻辑）。

### 原 L176 · 行注释
关联代码：`tool_starts.insert(`

> 先把 assistant 的工具调用落库，保证顺序是
> assistant(call) → tool(result) → assistant(final)。

### 原 L204 · 行注释
关联代码：`persist_tool_result(state, &sess_id, &tool_result).await;`

> 工具结果落库后才能进入会话历史。

### 原 L263 · 行注释
关联代码：`emit_phase(ui, &sess_id, "thinking");`

> 工具结果返回后模型会继续思考 —— 重新上报 thinking 阶段。

### 原 L273 · 行注释
关联代码：`log::warn!("streaming segment reached max turns limit");`

> 工具循环触达上限：按段结束处理，等待随后的 Done。

### 原 L284 · 行注释
关联代码：`if !saw_done {`

> 通道异常关闭且未收到 Done：不得当作成功收尾。

### 原 L296 · 行注释
关联代码：`let elapsed_ms = model_started.elapsed().as_millis() as u64;`

> 模型生成耗时（含多轮工具往返）与输出规模。

### 原 L332 · 文档注释
关联代码：`#[derive(Clone, Copy)]`

> 下一段简报的模板类型。

### 原 L340 · 文档注释
关联代码：`pub(crate) fn next_briefing(`

> 根据决策与当前进度生成下一段简报（续跑 / 收尾核对 / 瞬时错误重试模板）。

### 原 L369 · 文档注释
关联代码：`pub(crate) fn append_briefing(messages: &mut Vec<Message>, last_text: &str, briefing: &str) {`

> 把续跑简报追加到消息列表：有上一段输出时先补 assistant 文本，再追加 user 简报。

### 原 L377 · 文档注释
关联代码：`async fn run_harness(state: &AppState, ui: Option<&Ui>, turn: &PreparedTurn) -> Result<String> {`

> 统一回合执行核心：流式与非流式共用段循环与收尾决策。
> `ui` 为 `Some` 时推送实时事件，为 `None` 时只返回最终回答。

### 原 L386 · 行注释
关联代码：`log_turn(`

> 记录完整提示词：模型调用的完整输入（messages）。

### 原 L468 · 行注释
关联代码：`if !tail.is_empty() {`

> 流式已输出本段正文；未完成收尾只补发提示，避免重复正文。

### 原 L492 · 文档注释
关联代码：`pub(crate) async fn execute_harness_streaming(`

> 统一回合执行器的流式路径：按段循环运行工具循环并推送实时事件。

### 原 L501 · 文档注释
关联代码：`pub(crate) async fn execute_harness_non_streaming(`

> 统一回合执行器的非流式路径：复用同一核心但不推实时事件。

### 原 L509 · 文档注释
关联代码：`pub(crate) fn compose_finish_content(`

> 合并本段正文与收尾提示，返回（最终内容，需额外补发给流的尾部）。
> 未完成收尾保留模型最后一段输出，只把提示追加在末尾；流式路径正文已发过，
> 尾部只返回提示部分，避免整段重复。正常完成时收尾文本就是最终回答。

### 原 L539 · 文档注释
关联代码：`pub(crate) fn tool_status(is_error: bool) -> &'static str {`

> 根据工具是否失败，计算上报给前端的工具调用状态。
> 状态值与前端 `ChatArea.tsx` 的渲染分支一一对应：
> `completed` 显示绿色对勾，`failed` 显示红色叉号。

### 原 L551 · 文档注释
关联代码：`pub(crate) async fn persist_tool_call(`

> 先于工具结果落库，历史顺序才能保持
> `assistant(call)` → `tool(result)` → `assistant(final)`。

### 原 L591 · 文档注释
关联代码：`pub(crate) async fn persist_tool_result(`

> 把一条工具结果写入消息表。
> 写入失败不中断流式响应，但必须留下日志：静默丢弃会让工具输出从会话
> 历史里消失，模型下一轮就看不到自己刚查到的内容。

### 原 L621 · 文档注释
关联代码：`pub(crate) fn emit_phase(app_handle: &Ui, session_id: &str, phase: &str) {`

> 发送一个只携带阶段名的空 chunk（文本与工具调用字段都为空）。

### 原 L635 · 文档注释
关联代码：`pub(crate) fn emit_content(app_handle: &Ui, session_id: &str, text: String) {`

> 发送一个增量文本 chunk，不改变当前阶段。

### 原 L649 · 文档注释
关联代码：`pub(crate) fn emit_tool_status(`

> 发送一次工具调用状态变化，`phase` 为 `None` 时保持前端当前阶段。

### 原 L668 · 文档注释
关联代码：`pub(crate) fn emit_done(app_handle: &Ui, session_id: &str, content: String, phase: &str) {`

> 发送结束 chunk；`phase` 取 `completed` 或 `failed`。

### 原 L682 · 行注释
关联代码：`pub(crate) fn persona_info(resolution: &PersonaResolution) -> Option<&PersonaInfo> {`

> ── 零散共享辅助 ──────────────────────────────────────────────────────────

### 原 L684 · 文档注释
关联代码：`pub(crate) fn persona_info(resolution: &PersonaResolution) -> Option<&PersonaInfo> {`

> 从人设解析结果中取出人设本体；未命中时返回 `None`。

### 原 L694 · 文档注释
关联代码：`pub(crate) fn persona_block(resolution: &PersonaResolution) -> Option<String> {`

> 人设提示词块：`你的当前角色：<emoji> <title>` 加人设正文。

### 原 L704 · 文档注释
关联代码：`pub(crate) fn persona_model_name(resolution: &PersonaResolution) -> Option<String> {`

> 人设自带的模型名；空串视为未指定。

### 原 L711 · 文档注释
关联代码：`pub(crate) fn emit_execution_log(app_handle: &Ui, level: &str, step: &str, message: String) {`

> 通过 `execution_log` 事件把一条执行日志推给前端。

## `crates/api/src/session/lifecycle.rs`

### 原 L1 · 模块文档
关联代码：`use super::*;`

> 会话生命周期：归档、删除、风险预检与 git 清理。

### 原 L5 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 归档会话的结果。

### 原 L33 · 文档注释
关联代码：`#[derive(Serialize)]`

> `branch_merged` 事件负载。

### 原 L43 · 文档注释
关联代码：`pub(crate) enum ArchiveGitStep {`

> 归档 Git 阶段的结果（同步阶段内创建并释放 git 句柄，不跨 await 持有）。

### 原 L56 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 同步执行归档的 Git 阶段：提交 worktree 改动、预检主工作区、合并会话分支。
> `GitIntegration` 持有非 `Send` 的 `git2::Repository`，必须在本函数内创建并
> 释放，不能跨 `.await` 持有。

### 原 L74 · 行注释
关联代码：`if worktree_path.is_dir() && worktree_git.is_dirty()? {`

> 1) 自动提交 worktree 未提交改动。

### 原 L82 · 行注释
关联代码：`let current = main_git.current_branch()?;`

> 2) 预检主工作区：必须在基线分支且干净（不自动 switch / stash）。

### 原 L96 · 行注释
关联代码：`let worktree_head = worktree_git`

> 3) 判断会话分支是否确有新提交。

### 原 L115 · 行注释
关联代码：`match main_git.merge_branch(branch)? {`

> 4) 合并会话分支回基线分支。

### 原 L151 · 文档注释
关联代码：`pub(crate) fn cleanup_archive_git(`

> 归档成功后清理 worktree 与分支（同步阶段，同样不跨 await）。

### 原 L168 · 文档注释
关联代码：`pub(crate) async fn cleanup_archive_git_blocking(`

> 在阻塞线程池清理归档后的 worktree 与分支。

### 原 L180 · 文档注释
关联代码：`pub(crate) fn record_branch_merged(`

> 发出 `branch_merged` 事件并通知概况服务记录变更信号。

### 原 L222 · 文档注释
关联代码：`pub async fn archive_session(`

> 归档会话：把会话 worktree 的改动合并回基线分支，成功后清理并标记归档。
> 主工作区不在基线分支或有未提交改动时拒绝；合并冲突时回滚主工作区并保留
> 会话分支与 worktree，返回 [`ArchiveOutcome::Conflict`]。旧会话（无 worktree）
> 只标记归档。

### 原 L374 · 文档注释
关联代码：`pub async fn list_archived_sessions(state: &AppState) -> Result<Vec<DbSession>> {`

> 只列出已归档会话，供归档视图使用；不含子代理子会话。

### 原 L384 · 文档注释
关联代码：`pub async fn get_session(state: &AppState, id: String) -> Result<Option<DbSession>> {`

> 按 id 读取单个会话；不存在时返回 `Ok(None)`（而不是错误），
> 便于前端在会话被删除后做幂等处理。

### 原 L391 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, Default)]`

> 删除 / 放弃会话前需要确认的风险信息。

### 原 L399 · 文档注释
关联代码：`pub async fn session_delete_risk(state: &AppState, id: &str) -> Result<SessionDeleteRisk> {`

> 读取删除会话前需要确认的风险：worktree 未提交改动与未合并提交数。

### 原 L419 · 文档注释
关联代码：`pub async fn delete_session(state: &AppState, id: String, force: bool) -> Result<()> {`

> 永久删除会话及其消息；存在未提交改动或未合并提交时需要 `force`。
> 删除前清理会话 worktree（失败时退回直接删目录）与分支。

## `crates/api/src/session/mod.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 会话 IPC 命令：会话 CRUD、消息收发与「回合」装配。
> 这里是整个应用最核心的对外接口。两个发送入口共用
> [`prepare_turn`] 完成路由、模型解析与提示词组装，再按
> 直接走 fast 执行路径——流式与非流式的区别
> 只在于是否把中间过程 emit 给前端。
> 边界：本模块负责「一个回合」的编排，具体推理在 `agent::fast_loop` 与
> `agent::orchestrator`；本模块不实现工具、不直接调用 LLM provider。

### 原 L51 · 文档注释
关联代码：`pub(crate) const TURN_PATH_FAST: &str = "fast";`

> 回合执行路径标签：持久化与协议字段兼容值，勿改为其他字面量。

### 原 L54 · 文档注释
关联代码：`fn parse_tool_calls(raw: Option<&str>) -> Vec<rig::message::ToolCall> {`

> 解析持久化的工具调用 JSON（`[{id, name, arguments}]` 或 Rig 的 ToolCall 形态）。

### 原 L62 · 文档注释
关联代码：`fn history_messages(messages: &[DbMessage]) -> Vec<Message> {`

> 把数据库消息还原成 Rig 的对话消息。
> - assistant 行还原 `AssistantContent::ToolCall`；
> - tool 行用真实工具名还原 `Message::tool_result`；
> - 没有对应 assistant 调用的 tool 行直接跳过（旧数据可能残留孤立行）；
> - user / system 原样还原。

### 原 L94 · 行注释
关联代码：`if !pending_calls.remove(&call_id) {`

> 孤立的工具结果无法对应任何调用，喂给模型只会报错。

### 原 L118 · 文档注释
关联代码：`#[allow(dead_code)]`

> 把一轮 transcript 展开成待落库的消息行。
> 只遍历 **content 变体**：`Assistant` 行写文本 + `tool_calls`；`User` 里的
> `ToolResult` 写 `role="tool"` 行；本轮 prompt / 重问反馈跳过。

### 原 L127 · 行注释
关联代码：`let base = Utc::now();`

> 同一轮的多行几乎同时创建；给每行加一点微秒偏移，保证
> `ORDER BY created_at` 还原出 transcript 的顺序。

### 原 L195 · 文档注释
关联代码：`#[allow(dead_code)]`

> 把 transcript 行按顺序写入数据库；单行失败只记日志，不中断整轮。

### 原 L211 · 文档注释
关联代码：`pub(crate) async fn settle_stale_turn(state: &AppState, session_id: &str) -> Option<String> {`

> 结束一个长时间无活动的回合（异常退出残留），避免会话永久卡在 busy。
> 返回被结束的回合 id；没有可清理的回合时返回 `None`。

### 原 L215 · 文档注释
关联代码：`const MAX_IDLE: std::time::Duration = std::time::Duration::from_secs(15 * 60);`

> 超过这个空闲时长就视为残留；正常执行中的回合会不断产生日志。

### 原 L237 · 文档注释
关联代码：`pub(crate) fn user_row(session_id: &str, content: &str) -> DbMessage {`

> 组装一条用户消息行；拆解与发送入口共用同一构造，避免字段漂移。

### 原 L252 · 文档注释
关联代码：`pub(crate) fn assistant_row(session_id: &str, content: String) -> DbMessage {`

> 组装一条最终的 assistant 行（transcript 为空时的兜底）。

### 原 L267 · 文档注释
关联代码：`const MEMORY_PROMPT_LIMIT: i64 = 5;`

> 写入提示词的记忆条数（与 fast 路径保持一致）。

### 原 L270 · 文档注释
关联代码：`pub async fn create_session(`

> 新建会话。
> 会话必须绑定项目，并从项目当前分支与 HEAD 建立独立 worktree 与会话分支
> `ai/<id>`。`persona_id` 为 `None` 时表示不绑定人设。返回值是
> **落库后重新读取**的行。

### 原 L287 · 行注释
关联代码：`let project_path = {`

> 先读项目路径，再在锁外完成 Git 准备，避免长时间占用数据库锁。

### 原 L347 · 行注释
关联代码：`drop(db);`

> 落库失败：尽力回滚 worktree 与分支，不覆盖原始错误。

### 原 L363 · 文档注释
关联代码：`fn is_subagent(session: &DbSession) -> bool {`

> 子代理会话只在父会话内查看，不出现在任何主列表。

### 原 L368 · 文档注释
关联代码：`pub async fn list_sessions(`

> 列出会话，默认不含已归档；子代理子会话永远不返回。
> - `include_archived`：`Some(true)` 时连同归档会话一起返回，`None`/`false` 只返回未归档。
> - `project_id`：`Some(id)` 时只返回该项目下的会话，`None` 表示不按项目过滤。

### 原 L391 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize)]`

> 子会话列表项：会话字段平铺，附加该子会话当前是否有后台任务在跑。

### 原 L399 · 文档注释
关联代码：`pub async fn list_child_sessions(`

> 列出某个父会话的全部子会话（按创建时间升序），并标注运行状态。
> 父会话不存在或没有子会话时返回空数组，不报错。

### 原 L419 · 文档注释
关联代码：`pub async fn update_session_title(state: &AppState, id: String, title: String) -> Result<()> {`

> 修改会话标题（会同时把 `title_source` 标记为手动）。

### 原 L425 · 文档注释
关联代码：`pub async fn update_session_model(`

> 修改会话使用的模型 id。

### 原 L436 · 文档注释
关联代码：`pub async fn update_session_system_prompt(`

> 覆盖会话的系统提示词。传空串表示回到内置默认提示词。

### 原 L446 · 文档注释
关联代码：`pub async fn update_session_config(state: &AppState, id: String, config: String) -> Result<()> {`

> 覆盖会话的 JSON 配置（当前用于 `enabled_tools` 勾选免确认列表）。
> `config` 是序列化后的 JSON 字符串，后端不校验结构，读取方按需解析。

### 原 L454 · 文档注释
关联代码：`pub async fn update_session_task_mode(state: &AppState, id: String, mode: String) -> Result<()> {`

> 修改会话任务模式；只接受 `auto` / `todo` / `dag`。
> 手动选择优先于模型自选：写入后下一回合直接按该模式锁定工具与提示片段，
> 进行中的回合不受影响。

### 原 L469 · 文档注释
关联代码：`pub async fn get_session_task_state(`

> 读取会话当前任务状态；没有记录返回 `None`。
> 载荷是工具写入的 JSON 字符串，前端自行解析；这里不做结构校验，
> 以免旧版本写入的载荷因 schema 演进读不出来。

### 原 L481 · 文档注释
关联代码：`pub async fn clear_session(state: &AppState, session_id: String) -> Result<()> {`

> 清空会话内的全部消息，保留会话本身。

### 原 L487 · 文档注释
关联代码：`pub async fn get_messages(state: &AppState, session_id: String) -> Result<Vec<DbMessage>> {`

> 按时间顺序读取会话的全部消息，供聊天窗口回填历史。

### 原 L493 · 文档注释
关联代码：`pub async fn get_session_turn_logs(`

> 列出某会话的历史回合摘要（按开始时间倒序，最新在前）。

### 原 L502 · 文档注释
关联代码：`pub async fn get_session_turn_log(`

> 读取单个回合的完整日志；不存在时返回 `None`。

### 原 L511 · 文档注释
关联代码：`pub async fn get_session_llm_traces(`

> 列出某回合的全部 LLM 调用摘要，按调用序号升序。

### 原 L520 · 文档注释
关联代码：`pub async fn get_session_llm_trace(`

> 读取单次 LLM 调用的完整原文；不存在时返回 `None`。

### 原 L529 · 文档注释
关联代码：`pub async fn save_request_context(`

> 覆盖保存「上一次请求上下文」的调试快照（key 为 `request_ctx:<session_id>`）。
> 仅用于排查提示词问题，不参与推理。

### 原 L541 · 文档注释
关联代码：`pub async fn get_request_context(state: &AppState, session_id: String) -> Result<Option<String>> {`

> 读取调试用的请求上下文快照；从未保存过时返回 `None`。

### 原 L547 · 文档注释
关联代码：`fn spawn_lifecycle_hooks(state: &AppState, session_id: &str, model_id: &str) {`

> 异步触发回合后的生命周期钩子：自动标题与自动摘要。
> 两者都是尽力而为：失败只丢弃结果，不影响已经返回给用户的回复。

### 原 L693 · 行注释
关联代码：`assert_eq!(`

> 没有既有上限时，角色集合本身成为上限。

### 原 L731 · 文档注释
关联代码：`fn reviewer_def(`

> 子代理测试用 agent 定义；id 固定 `reviewer`。

### 原 L922 · 行注释
关联代码：`fn tool_call(id: &str, name: &str, args: serde_json::Value) -> rig::message::ToolCall {`

> ── task 6：transcript 落库与历史还原 ────────────────────────────────

### 原 L1056 · 文档注释
关联代码：`#[tokio::test]`

> 待办解析：从会话任务状态载荷中取出 pending/in_progress 项。

### 原 L1111 · 文档注释
关联代码：`async fn git_project_id(state: &AppState, repo_dir: &std::path::Path) -> String {`

> 在 `repo_dir` 下建一个已初始化 Git 的项目，返回其 id（供 create_session 绑定）。

### 原 L1144 · 文档注释
关联代码：`fn task_test_turn(state: &AppState, task_mode: &str) -> PreparedTurn {`

> 构造最简回合输入，仅覆盖任务工具注入所需字段。

### 原 L1161 · 文档注释
关联代码：`#[derive(Default)]`

> 只记录保存调用的任务存储。

### 原 L1183 · 文档注释
关联代码：`struct NeverDagRunner;`

> 不应被调用的 DAG 执行器替身。

### 原 L1236 · 文档注释
关联代码：`#[tokio::test]`

> 规划回合注入 `ask_user` 时，子代理会话仍不暴露任何任务工具。

### 原 L1300 · 行注释
关联代码：`let broker = Arc::new(agent_engine::clarify::ClarificationBroker::new(Arc::new(`

> todo 不注入执行器：本测试只验证两工具共享模式锁。

### 原 L1344 · 文档注释
关联代码：`#[tokio::test]`

> 任务 3：工作区根优先取会话 worktree，目录缺失时回退项目路径。

## `crates/api/src/session/prompt.rs`

### 原 L1 · 模块文档
关联代码：`use super::*;`

> 提示词、模型与上下文装配（回合准备）。

### 原 L5 · 行注释
关联代码：`pub(crate) struct PreparedTurn {`

> ── 共享的回合准备 ────────────────────────────────────────────────────────

### 原 L7 · 文档注释
关联代码：`pub(crate) struct PreparedTurn {`

> 流式与非流式两个入口运行一个回合所需的全部输入。
> 只构造一次，才能保证模型解析与提示词组装在两条路径上完全一致。

### 原 L14 · 文档注释
关联代码：`pub workspace: Option<std::path::PathBuf>,`

> 本轮工作区根目录（文件工具与 shell 的相对路径基准）；`None` 为进程 CWD。

### 原 L17 · 文档注释
关联代码：`pub fast_messages: Vec<Message>,`

> 组装好的 fast 路径消息（system/persona/task_protocol/memory/history）。

### 原 L19 · 文档注释
关联代码：`pub user_content: String,`

> 原始用户输入，planner 需要它作为目标。

### 原 L21 · 文档注释
关联代码：`pub turn_id: String,`

> 本回合的日志 id（由 `prepare_turn` 创建或复用）。

### 原 L23 · 文档注释
关联代码：`pub prompt_catalog: Arc<agent_core::prompts::PromptCatalog>,`

> 本回合开始时的提示词快照；热加载不影响已开始的回合。

### 原 L27 · 文档注释
关联代码：`pub(crate) fn log_turn(`

> 记录一条回合日志；`turn_id` 缺失时静默跳过。

### 原 L45 · 文档注释
关联代码：`pub(crate) fn clip_text(text: &str, limit: usize) -> String {`

> 按字符数截断长文本（工具入参与结果落日志时使用）。

### 原 L55 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 解析一个普通回合：把用户消息落库并组装提示词。
> 任务方式由模型在回合中通过 `todo_write` / `plan_dag` 自行选择。

### 原 L68 · 行注释
关联代码：`let existing_user_message = turn_id.and_then(|id| state.turn_logs.user_message_for_turn(id));`

> 拆解阶段可能已经落库本条用户消息；发送时复用，不再重复插入。

### 原 L84 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> [`prepare_turn`] 的主体：输入已就位，是否落过用户消息由调用方决定。

### 原 L97 · 行注释
关联代码：`let turn_id = state`

> 回合开始即建缓冲；已有同 id 缓冲时直接复用。

### 原 L104 · 行注释
关联代码：`let agent_catalog = state.agents.read().ok().map(|guard| Arc::clone(&guard));`

> 偏好角色与工具上限都优先在运行时 agent 目录里解析（Markdown 定义）。

### 原 L109 · 行注释
关联代码：`let subagent_setup = if is_subagent {`

> 子代理回合按 agent 定义解析模型与简报来源；未知 agent 直接失败关闭。

### 原 L123 · 行注释
关联代码：`let workspace = resolve_workspace(state, &inputs.session).await;`

> 子代理按 agent 定义声明的技能渲染附录并拼接到系统提示词。

### 原 L136 · 行注释
关联代码：`let (persona_block, persona_model, persona_name) = if is_subagent {`

> 子代理不解析人设：提示词只来自 agent 定义与任务协议。

### 原 L232 · 文档注释
关联代码：`pub(crate) struct TurnInputs {`

> 一个回合的原始输入：会话与历史消息。

### 原 L238 · 文档注释
关联代码：`pub(crate) async fn load_turn_inputs(`

> 读出会话与完整消息列表，并把本轮用户消息先落库。
> 必须先写后读：`messages` 里要包含本轮用户输入，fast 与 deep 两条路径都
> 直接复用这份列表。

### 原 L260 · 行注释
关联代码：`let existing = existing_user_message_id.and_then(|id| {`

> 拆解已落库时复用原消息；记录不可信（查不到）才回退插入，避免重复。

### 原 L276 · 文档注释
关联代码：`pub(crate) fn resolve_system_prompt(`

> 会话系统提示词；子代理优先用 agent 定义，其余回退会话配置与内置默认值。

### 原 L302 · 文档注释
关联代码：`pub(crate) async fn resolve_persona_context(`

> 解析本轮生效的人设。
> 返回 `(人设提示词块, 人设指定的模型名, 人设名称)`；未命中人设时三者都是 `None`。
> `active_persona_id` 优先于会话绑定的人设。

### 原 L334 · 文档注释
关联代码：`pub(crate) struct SubagentSetup {`

> 子代理回合按 agent 定义解析的执行参数。

### 原 L336 · 文档注释
关联代码：`pub(crate) model_id: Option<String>,`

> agent 定义声明的模型；缺失时回落到会话/人设。

### 原 L338 · 文档注释
关联代码：`pub(crate) max_iterations: Option<usize>,`

> agent 定义声明的回合上限。

### 原 L340 · 文档注释
关联代码：`pub(crate) skills: Vec<String>,`

> agent 定义声明的技能选择器。

### 原 L342 · 文档注释
关联代码：`pub(crate) brief_source: &'static str,`

> `brief`（会话保存了简报）或 `prompt_fallback`（回退为当轮内容）。

### 原 L346 · 文档注释
关联代码：`pub(crate) fn resolve_subagent_setup(`

> 解析子代理回合的 agent 定义与简报；未知 agent 直接失败关闭。

### 原 L364 · 行注释
关联代码：`let brief = session.subagent_brief.as_deref().and_then(|raw| {`

> 简报缺失或损坏时回退为当轮内容，不阻断执行。

### 原 L389 · 文档注释
关联代码：`pub(crate) fn append_skill_appendix(system_prompt: &str, appendix: Option<&str>) -> String {`

> 把技能附录拼接到系统提示词末尾；无附录时原样返回。

### 原 L397 · 文档注释
关联代码：`pub(crate) async fn resolve_turn_model(`

> 模型优先级：子代理定义 > 人设 > 会话，跳过未注册的候选。
> 返回最终模型 id 与被跳过的候选列表（由调用方记日志）。

### 原 L486 · 行注释
关联代码：`if let Some(target) = target {`

> 用正确的 provider 覆盖注册表里同名裸键，避免跨 provider 同名歧义。

### 原 L497 · 文档注释
关联代码：`pub(crate) fn report_skipped_models(state: &AppState, skipped_models: &[String]) {`

> 把被跳过的模型同时写进服务端日志与前端执行日志。

### 原 L513 · 文档注释
关联代码：`pub(crate) async fn resolve_workspace(`

> 本轮工作区根目录，优先级：会话所属项目的 `projects.path` → 全局 `default_workspace` → 兜底目录。
> 目录不存在时记录告警并返回 `None`（退回进程 CWD），不让整轮失败。

### 原 L520 · 行注释
关联代码：`if let Some(worktree) = session.worktree_path.as_deref() {`

> 0) 会话已绑定 worktree 且目录存在：工具直接落在独立 worktree。

### 原 L528 · 行注释
关联代码：`if let Some(project_id) = session.project_id.as_deref() {`

> 1) 会话所属项目的路径：项目即项目空间。

### 原 L544 · 行注释
关联代码：`let candidate = state`

> 2) 无项目的会话：全局 default_workspace；3) 兜底目录。

### 原 L568 · 文档注释
关联代码：`pub(crate) fn session_enabled_tools(session: &DbSession) -> Option<Vec<String>> {`

> 会话配置里的工具勾选列表；`config` 缺失或结构不对时返回 `None`（不限制，
> 所有工具按运行时规则决定是否确认）。

### 原 L579 · 文档注释
关联代码：`pub(crate) fn intersect_ceiling(`

> 把工具上限与允许集取交集；上限为 `None` 时允许集就是新上限。

### 原 L600 · 文档注释
关联代码：`pub(crate) fn resolve_allowed_tools(`

> 工具勾选列表：`会话勾选`，子会话再与 agent 定义收窄取交集；
> 仅决定哪些工具免确认，未勾选的工具仍可用，执行前需用户确认。
> 子会话的 `agent.tools` 是硬边界，只能收紧不能放宽。

### 原 L625 · 文档注释
关联代码：`pub(crate) fn subagent_turn_budget(`

> 子代理工具循环上限：harness 单段预算与 agent 声明取较小值。
> agent 声明缺失时沿用 harness 预算；声明为 0 时按 1 处理，
> 避免工具循环立刻空转结束。

### 原 L645 · 文档注释
关联代码：`pub(crate) async fn load_memory_prompt(`

> 本轮记忆上下文；召回失败或超时静默降级为「无记忆」。
> 每轮必调，不做缓存或节流；超时上限 [`crate::memory::MEMORY_RECALL_TIMEOUT_SECS`]。

### 原 L678 · 文档注释
关联代码：`pub(crate) const FAST_SCAFFOLD_MIN_CHARS: usize = 800;`

> 长消息阈值：超过该字符数的用户输入被视为「复杂」，注入推理脚手架。

### 原 L681 · 文档注释
关联代码：`pub(crate) fn fast_reasoning_scaffold(`

> 轻量推理脚手架：长消息时给 fast 路径补一句内部梳理提示。
> 只在用户输入偏长时注入，避免给短消闲聊加负担。脚手架要求内部推理、
> 不输出，尽量减少额外 token。

### 原 L699 · 文档注释
关联代码：`pub(crate) fn assemble_fast_messages(`

> 组装 fast 路径消息：系统提示词、人设、推理脚手架、记忆、历史。

### 原 L726 · 文档注释
关联代码：`pub(crate) async fn compress_context_if_needed(`

> 模型配置了上下文窗口时压缩历史；未配置则原样返回。

### 原 L757 · 行注释
关联代码：`pub(crate) fn resolve_model_ref(`

> ── 模型解析 ──────────────────────────────────────────────────────────────

### 原 L759 · 文档注释
关联代码：`pub(crate) fn resolve_model_ref(`

> 纯函数：按 `override > persona > session > default` 取第一个非空候选。

### 原 L769 · 文档注释
关联代码：`pub(crate) fn build_model_config(`

> 用 provider 凭证 + 模型名构造瞬态 [`ModelConfig`]，供注册表惰性构建。

### 原 L800 · 文档注释
关联代码：`pub(crate) fn subagent_run_config(`

> 本回合可启动的子代理与运行级权限。
> 子会话不再向下派生子代理，避免无界递归；主会话暴露按 mode 过滤后的
> 可见项。

### 原 L834 · 文档注释
关联代码：`pub(crate) fn build_task_tool_entries(`

> 按任务模式装配条目；执行器只在注入时提供。

### 原 L876 · 文档注释
关联代码：`pub(crate) fn task_tool_entries(`

> 本回合的任务工具条目：按任务模式注入 `todo_write` / `plan_dag`。
> 同一回合的两种工具共享同一个 `TaskTurn` 以执行首次调用锁定；DAG 执行器
> 以当前回合上下文快照构造，节点在隔离的静默回合中运行。

### 原 L887 · 行注释
关联代码：`if turn.session.kind == "subagent" || !turn.tools_enabled {`

> 子会话不再向下编排；工具关闭时不注入任何任务工具。

### 原 L921 · 行注释
关联代码：`let node_executor = Arc::new(crate::dag_runner::HarnessNodeExecutor::new(context.clone()));`

> 两种任务共用节点执行器，各自注入自己的调度执行器。

### 原 L947 · 文档注释
关联代码：`pub(crate) async fn pending_todos(state: &AppState, session_id: &str) -> Vec<String> {`

> 读取会话当前待办载荷中未完成的事项；读取或解析失败时返回空列表。

### 原 L956 · 文档注释
关联代码：`pub(crate) fn build_tool_loop(`

> 按回合配置构造工具循环，并返回实际生效的单段回合上限。
> 流式/非流式与各段共用同一组 builder 参数；实际生效上限供段结束计费使用，
> 避免子代理被 agent 声明进一步收紧时 harness 仍按请求值记账。

### 原 L967 · 行注释
关联代码：`let per_segment_turns = if turn.session.kind == "subagent" {`

> 子代理还要受 agent 声明（steps）约束；主会话不变。

### 原 L974 · 行注释
关联代码：`let max_turns = per_segment_turns.clamp(1, 100);`

> 单段回合上限至少 1，避免预算为 0 时工具循环立刻无效结束。

### 原 L993 · 文档注释
关联代码：`pub(crate) async fn harness_budget(state: &AppState) -> HarnessBudget {`

> 读取当前预算：锁内复制纯值后立即释放配置锁。

## `crates/api/src/session/turn.rs`

### 原 L1 · 模块文档
关联代码：`use super::*;`

> 回合入口：消息收发、取消与流式回合体。

### 原 L5 · 文档注释
关联代码：`pub async fn cancel_session(state: &AppState, session_id: &str) -> Result<()> {`

> 取消会话当前正在运行的回合，并等待其收尾（超时兜底写取消终态）。

### 原 L34 · 文档注释
关联代码：`pub async fn send_message(`

> 发送一条消息并同步等待完整回复（非流式）。
> 返回落库后的 assistant 消息。前端拿不到任何中间过程，适合脚本化调用；
> 桌面聊天窗口应使用 [`send_message_stream`]。
> `tools_enabled`：`None` 等价于 `true`。
> `active_persona_id`：`Some(id)` 覆盖会话绑定的人设，`None` 沿用会话设置。

### 原 L48 · 行注释
关联代码：`let turn_id = match state.turn_logs.reserve(&session_id, None, &content, false) {`

> 原子准入必须先于首个 await，避免并发发送同时看到空闲。

### 原 L71 · 行注释
关联代码：`false,`

> 非流式入口（脚本）只落库，不推实时日志事件。

### 原 L75 · 行注释
关联代码：`let turn = match prepared {`

> 路由/落库失败也要收尾，否则残留回合会让会话永久 busy。

### 原 L138 · 文档注释
关联代码：`pub async fn send_message_stream(`

> 发送一条消息，把回复与执行过程通过 `stream_chunk` / `execution_log` /
> `plan_progress` 事件增量推给前端。
> 返回最终拼接好的完整回复文本；调用方通常只把它当作「回合结束」的信号。
> 与 [`send_message`] 共用 [`prepare_turn`]，两条路径的路由与提示词不会
> 漂移。参数语义同 `send_message`。

### 原 L152 · 行注释
关联代码：`let turn_id = match state`

> 拆解（decompose_message）与随后的普通聊天是同一逻辑回合，前端复用
> 同一个 `turn_id`；原子准入在同一把锁内检查并占位，先于首个 await。

### 原 L215 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> [`send_message_stream`] 的实际回合体：成功后返回回答与路径标签。

### 原 L226 · 行注释
关联代码：`let turn = prepare_turn(`

> 路由完成时才 emit；不要在工作开始前就先播报
> 一个「分类中」的阶段。

### 原 L229 · 行注释
关联代码：`let turn = prepare_turn(`

> 两个入口共用同一个解析器：流式与非流式的路由、配方、模型与上下文
> 不可能出现差异。

### 原 L242 · 行注释
关联代码：`let messages_json = serde_json::to_string(&turn.fast_messages).unwrap_or_default();`

> 调试视图：把组装好的请求存一份（fast 路径形状；deep 路径通过 planner
> 消费同一份会话/系统配置）。

## `crates/api/src/settings.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 通用键值设置的纯 Rust 实现。
> 这是 SQLite `settings` 表的薄封装，用于零散的 UI 偏好与调试快照
> （如 `request_ctx:<session_id>`）。结构化配置请走
> [`AppConfig`](crate::config::AppConfig)。

### 原 L13 · 文档注释
关联代码：`pub async fn update_settings(state: &AppState, settings: HashMap<String, String>) -> Result<()> {`

> 批量写入键值设置；同一事务内逐条 upsert。

### 原 L18 · 行注释
关联代码：`if key == "default_workspace" {`

> 默认工作区变更后立即生效：内置工具的根目录随之切换。

### 原 L32 · 文档注释
关联代码：`pub async fn get_settings(state: &AppState) -> Result<HashMap<String, String>> {`

> 读取全部设置，返回 key → value 映射。

## `crates/api/src/skills.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::Result;`

> Skills 管理的纯 Rust 实现。
> Skills 是从 Git 仓库或本地目录安装的能力包，按 `global` / `project`
> 两种 scope 存放。安装目标 agent 由 `agents` 参数决定（claude、codex 等）。
> `desktop` 的 `#[tauri::command]` 与 `agent-server` 的方法都只是这里的薄包装。

### 原 L18 · 文档注释
关联代码：`const DEFAULT_SCOPE: &str = "global";`

> 调用方未指定 scope 时使用的默认值。

### 原 L21 · 文档注释
关联代码：`pub async fn get_skills_env(state: &AppState) -> Result<CliStatus> {`

> 检测本机 skills 运行环境（CLI 是否可用、版本等）。

### 原 L26 · 文档注释
关联代码：`pub fn list_skill_agents() -> Vec<AgentOption> {`

> 列出可安装 skills 的目标 agent 选项（静态表，无 IO）。

### 原 L31 · 文档注释
关联代码：`pub async fn list_installed_skills(`

> 列出已安装的 skills。
> `scope` 缺省为 `global`；`project_path` 只在 scope 为 `project` 时有意义，
> 其他情况传 `None` 即可。

### 原 L47 · 文档注释
关联代码：`pub async fn get_skill_content(`

> 读取某个 skill 的 SKILL.md 全文。

### 原 L60 · 文档注释
关联代码：`pub async fn render_skill_appendix(`

> 把技能渲染为可注入系统提示的附录；未安装/读取失败只告警跳过。
> 先按全局作用域查找，找不到再按项目作用域尝试（需要 `project_path`）。
> 失败的技能不阻断任务，只写一条告警。

### 原 L72 · 文档注释
关联代码：`pub async fn render_skill_appendix_with(`

> 以 [`SkillsService`] 为入口渲染技能附录，供没有 `AppState` 的执行器复用。

### 原 L94 · 文档注释
关联代码：`pub(crate) fn render_skill_blocks(selectors: &[String], contents: &[(String, String)]) -> String {`

> 只渲染勾选清单中的技能块；缺失或空白项跳过并记告警，不阻断执行。

### 原 L110 · 文档注释
关联代码：`fn format_skill_block(name: &str, content: &str) -> String {`

> 渲染单个技能块：`[skill: <id>]` 标题 + 去首尾空白的正文。

### 原 L119 · 文档注释
关联代码：`pub async fn detect_legacy_skills(state: &AppState) -> Result<Vec<LegacySkill>> {`

> 扫描旧版 skills 目录，列出可迁移项。

### 原 L124 · 文档注释
关联代码：`pub async fn import_legacy_skills(`

> 迁移旧版 skills 到新目录。
> `paths` 是要迁移的源路径；`agents` 是目标 agent；`copy` 为 true 时保留
> 原文件（复制），false 时移动。

### 原 L137 · 文档注释
关联代码：`pub async fn install_skills(`

> 从来源安装指定 skills 到指定 agent 与 scope，返回可展示的结果摘要。
> `skills` 为空表示安装来源里的全部 skills；`copy` 语义同
> [`import_legacy_skills`]。

### 原 L163 · 文档注释
关联代码：`pub async fn remove_skill(`

> 卸载指定 skill，返回可展示的结果摘要。

### 原 L176 · 文档注释
关联代码：`pub async fn check_skill_updates(`

> 检查已安装 skills 是否有上游更新（可能走网络）。

### 原 L188 · 文档注释
关联代码：`pub async fn update_skills(`

> 拉取并应用所有可用更新，返回结果摘要。

### 原 L197 · 文档注释
关联代码：`pub async fn list_market_top_skills(limit: Option<i64>) -> Result<Vec<MarketSkill>> {`

> 获取市场热门 skills；`limit` 为 `None` 时由市场端决定数量。

### 原 L202 · 文档注释
关联代码：`pub async fn search_market_skills(query: String, limit: Option<i64>) -> Result<Vec<MarketSkill>> {`

> 在市场里按关键词搜索 skills；`limit` 语义同
> [`list_market_top_skills`]。

## `crates/api/src/state.rs`

### 原 L1 · 模块文档
关联代码：`use chrono::{DateTime, Utc};`

> 应用全局状态（Tauri managed state）。
> [`AppState`] 是每个 IPC command 拿到的唯一入口：数据库、配置、provider
> 注册表、工具注册表、各 feature manager 都在这里集中构造一次，避免各命令
> 各自 new 出互相看不见的副本。
> 这里只做依赖装配，不含业务规则。构造顺序有依赖关系，见 [`AppState::new`]。

### 原 L30 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 装配根需要的三个目录。注入而不是各自去问系统，是为了让 daemon 的
> `--data-dir` / `--config-dir` / `--resource-dir` 能真正隔离测试与生产。

### 原 L34 · 文档注释
关联代码：`pub data_dir: PathBuf,`

> 数据库与运行时数据根目录（`<data_dir>/agent`）。

### 原 L36 · 文档注释
关联代码：`pub config_dir: PathBuf,`

> 应用配置目录（`<config_dir>/agent`）。

### 原 L38 · 文档注释
关联代码：`pub resource_dir: PathBuf,`

> Tauri 打包资源目录；daemon 模式下由 `--resource-dir` 指定。

### 原 L42 · 文档注释
关联代码：`pub struct AppState {`

> 整个应用共享的运行时状态。
> 所有可变部分都用 `Arc<Mutex<..>>` 包装：Tauri 会跨线程、跨命令并发调用，
> 用 `tokio::sync::Mutex` 而不是 `std::sync::Mutex`，因为多数持有者需要跨
> `.await` 持有锁（例如先查库再调 LLM）。

### 原 L48 · 文档注释
关联代码：`pub paths: Paths,`

> 路径注入：数据库、配置、资源目录的唯一来源。

### 原 L50 · 文档注释
关联代码：`pub events: Arc<dyn agent_core::events::EventSink>,`

> 事件出口。业务层只认识这个 trait，不认识 Tauri。

### 原 L52 · 文档注释
关联代码：`pub db: Arc<Mutex<Database>>,`

> SQLite 连接。所有读写都必须先拿到这把锁。

### 原 L54 · 文档注释
关联代码：`pub config: Arc<Mutex<AppConfig>>,`

> 内存中的配置副本，落盘通过 `save()`。

### 原 L56 · 文档注释
关联代码：`pub providers: Arc<Mutex<ProviderRegistry>>,`

> 已注册的 provider（持有真实 API key 与 HTTP client）。

### 原 L58 · 文档注释
关联代码：`pub tools: Arc<Mutex<ToolRegistry>>,`

> 工具注册表，MCP 动态工具也注册在这里。

### 原 L60 · 文档注释
关联代码：`pub skills: Arc<SkillsService>,`

> skills 的安装、更新与市场查询。

### 原 L62 · 文档注释
关联代码：`pub memory: MemoryService,`

> 记忆的增删改查与召回。
> 薄记忆服务（按配置构造 file / mcp provider）。
> 切换期临时字段；下一阶段会改名并收口为唯一的 `memory`。

### 原 L67 · 文档注释
关联代码：`pub persona: PersonaManager,`

> 人设的增删改查与自动匹配。

### 原 L69 · 文档注释
关联代码：`pub mcp: Arc<McpServerManager>,`

> MCP 连接池与工具注入。

### 原 L71 · 文档注释
关联代码：`pub tool_resolver: Arc<dyn ToolResolver>,`

> 工具按需解析钩子（MCP 按需连接）。

### 原 L73 · 文档注释
关联代码：`pub toolchain: RuntimeServices,`

> 运行时检测、安装、版本切换。

### 原 L75 · 文档注释
关联代码：`pub lifecycle: LifecycleManager,`

> 会话生命周期（摘要、归档、标题）。

### 原 L77 · 文档注释
关联代码：`pub approval: Arc<agent_engine::tools::approval::ToolApprovalService>,`

> 人工确认通道，供 `respond_tool_approval` 命令使用。

### 原 L79 · 文档注释
关联代码：`pub clarification: Arc<agent_engine::clarify::ClarificationBroker>,`

> 澄清通道，供 `clarification.respond` 与 `ask_user` 工具共享。

### 原 L81 · 文档注释
关联代码：`pub turn_logs: Arc<TurnLogBook>,`

> 回合日志收集器：回合进行中只存内存，回合结束才落库。

### 原 L83 · 文档注释
关联代码：`pub llm_traces: Arc<TurnTraceBook>,`

> LLM 原文留痕收集器：与 `turn_logs` 同生命周期，供各调用点投递。

### 原 L85 · 文档注释
关联代码：`pub agents: Arc<std::sync::RwLock<Arc<agent_engine::agents_catalog::agent_def::AgentCatalog>>>,`

> 运行时 agent 目录：内置种子 + 全局/项目文件定义。

### 原 L87 · 文档注释
关联代码：`pub agents_project_root: PathBuf,`

> agent 目录的项目侧根（`<workspace>/agents`），热加载监听用。

### 原 L89 · 文档注释
关联代码：`pub agents_global_root: PathBuf,`

> agent 目录的全局侧根（`<config_dir>/agents`），热加载监听用。

### 原 L91 · 文档注释
关联代码：`pub background: Arc<crate::subagent_runner::BackgroundRuns>,`

> 子代理后台任务表；也是 `subagent` 工具的运行器。

### 原 L93 · 文档注释
关联代码：`pub shell_processes: Arc<ShellProcesses>,`

> 后台 shell 进程表；由 shell / shell_output / shell_kill 与 RPC 共享。

### 原 L95 · 文档注释
关联代码：`pub prompts: agent_core::prompts::PromptStore,`

> 当前提示词快照句柄；热加载后整表替换，读侧只 clone 一次 Arc。

### 原 L97 · 文档注释
关联代码：`pub prompts_global_root: PathBuf,`

> 全局覆盖层父目录（其下 `prompts/` 是提示词覆盖目录）。

### 原 L99 · 文档注释
关联代码：`pub prompts_project_root: PathBuf,`

> 项目覆盖层父目录（工作区根，其下 `prompts/` 是提示词覆盖目录）。

### 原 L101 · 文档注释
关联代码：`pub overview: Arc<crate::overview::OverviewService>,`

> 项目概况服务：审批、单飞、后台刷新与合并事件。

### 原 L103 · 文档注释
关联代码：`watchers: StdMutex<Vec<agent_features::file_watch::WatcherHandle>>,`

> 后台热加载 watcher 的关闭句柄；AppState 释放或显式关闭时统一停止。

### 原 L108 · 文档注释
关联代码：`pub fn new(`

> 构造全部子系统。只应在启动时调用一次。

### 原 L116 · 行注释
关联代码：`let models = config.resolved_model_configs();`

> 配置里的 `api_key` 在 keychain 写入成功时是空串，真实 key 只在
> 操作系统钥匙串里。注册表必须拿解析后的副本，否则每次重启后所有
> 模型都会以空 key 发请求。

### 原 L120 · 行注释
关联代码：`let approval = Arc::new(agent_engine::tools::approval::ToolApprovalService::new(`

> 审批服务必须先于 provider 与工具注册表构造：两者都要拿到同一个通道。

### 原 L125 · 行注释
关联代码：`let clarification = Arc::new(agent_engine::clarify::ClarificationBroker::new(`

> 澄清通道：工具（`ask_user`）与 RPC 回复入口共享同一个 broker。

### 原 L130 · 行注释
关联代码：`providers.set_default_model_id(config.default_model_id(&models).as_deref());`

> 兜底模型只认系统设置；未配置时保持为空，不再猜「第一个可用模型」。

### 原 L133 · 行注释
关联代码：`let workspace_root = db`

> 默认根目录：全局设置有效则用它，否则用应用数据目录下的兜底工作区。

### 原 L141 · 行注释
关联代码：`let global_agents = paths.config_dir.join("agents");`

> 全局 agent 目录与应用状态同源：`<config_dir>/agent/agents`。

### 原 L143 · 行注释
关联代码：`let project_agents = workspace_root.join("agents");`

> 项目侧目录固定在仓库根的 `agents/`，不能拿工作区根去递归扫全部 Markdown。

### 原 L150 · 行注释
关联代码：`let prompts_global_root = paths.config_dir.clone();`

> 提示词覆盖层：全局在 `<config_dir>/prompts`，项目在工作区 `prompts/`。

### 原 L156 · 行注释
关联代码：`let shell_processes = {`

> 后台 shell 进程表：状态变化通过事件出口通知客户端；构造须早于工具注册表。

### 原 L174 · 行注释
关联代码：`let overview = crate::overview::OverviewService::new(`

> 项目概况服务必须先于工具注册表构造，供 `project_overview` 工具注入提供者。

### 原 L181 · 行注释
关联代码：`let tools_arc = {`

> 内置工具的启用状态来自配置；MCP 工具在注册时自行决定，不受影响。

### 原 L202 · 行注释
关联代码：`let config = Arc::new(Mutex::new(config));`

> 配置要在解析器之前变成共享句柄：解析器按需查找 MCP 服务器配置。

### 原 L210 · 行注释
关联代码：`let memory = MemoryService::new(`

> 薄记忆服务：按配置提供 file / mcp provider，并在每次调用时现取配置。
> `new` 是同步装配：此刻注册表无其它持有者，用 `try_lock` 注入写入适配器。

### 原 L260 · 文档注释
关联代码：`pub fn new_shared(`

> 构造并回填子代理运行器的反向引用；需要后台子代理时用这个入口。

### 原 L270 · 文档注释
关联代码：`pub fn spawn_agents_watcher(self: &Arc<Self>) {`

> 启动 agent 目录监听；只保留弱引用，`AppState` 释放后回调自然失效。
> 单独暴露而不是塞进构造器：测试构造的状态不需要后台线程。

### 原 L293 · 行注释
关联代码：`match self.watchers.lock() {`

> 保存关闭句柄，AppState 释放或显式关闭时通知线程退出并 join。

### 原 L303 · 文档注释
关联代码：`pub fn prompt_catalog(&self) -> Arc<agent_core::prompts::PromptCatalog> {`

> 当前提示词快照；调用方 clone 后使用，不跨读取持有锁。

### 原 L308 · 文档注释
关联代码：`pub fn reload_prompts(&self) -> Arc<agent_core::prompts::PromptCatalog> {`

> 重新加载提示词并替换快照（无需等待监听线程）。

### 原 L321 · 文档注释
关联代码：`pub fn reload_agents(&self) -> Arc<agent_engine::agents_catalog::agent_def::AgentCatalog> {`

> 重新加载 agent 目录并替换快照（写盘后立即生效，无需等待监听线程）。

### 原 L334 · 文档注释
关联代码：`pub fn notify_prompts_updated(&self) {`

> 广播提示词目录已更新。

### 原 L340 · 文档注释
关联代码：`pub fn spawn_prompts_watcher(self: &Arc<Self>) {`

> 启动提示词覆盖目录监听；只保留弱引用，`AppState` 释放后回调自然失效。

### 原 L368 · 文档注释
关联代码：`pub fn shutdown_watchers(&self) {`

> 通知并等待所有后台热加载 watcher 退出。

### 原 L386 · 文档注释
关联代码：`const TURN_LOG_MAX_ENTRIES: usize = 200;`

> 单回合最多保留的条目数。

### 原 L388 · 文档注释
关联代码：`const TURN_LOG_MAX_DETAIL_BYTES: usize = 8 * 1024;`

> 单条 `detail` 序列化后的字节上限。

### 原 L390 · 文档注释
关联代码：`const TURN_LOG_MAX_JSON_BYTES: usize = 512 * 1024;`

> 整份 `entries_json` 的字节上限。

### 原 L393 · 文档注释
关联代码：`struct LlmTraceBuffer {`

> 单回合的 LLM 调用原文缓冲。

### 原 L397 · 文档注释
关联代码：`seq: i64,`

> 本回合已分配的调用序号。

### 原 L402 · 文档注释
关联代码：`pub struct TurnTraceBook {`

> 回合内 LLM 原文留痕的收集器。
> 作为 [`agent_core::llm_trace::LlmTraceSink`] 被 router / planner / 执行循环投递：
> `record` 只入内存并发一条**摘要**事件，原文随 `finish` 批量落库，避免每个
> 子调用都去抢一次 DB 锁。回合结束由 [`TurnLogBook::finish`] 统一 drain。

### 原 L408 · 文档注释
关联代码：`events: Option<Arc<dyn agent_core::events::EventSink>>,`

> 为 `None` 时（单测）不推事件。

### 原 L414 · 文档注释
关联代码：`pub fn new(events: Arc<dyn agent_core::events::EventSink>) -> Self {`

> 生产环境构造：实时摘要事件发往前端。

### 原 L422 · 文档注释
关联代码：`#[cfg(test)]`

> 无事件通道的构造，仅供单测使用。

### 原 L431 · 文档注释
关联代码：`pub fn begin(&self, turn_id: &str, session_id: &str, emit: bool) {`

> 为一个回合开启原文缓冲；已存在时保持原状（不重置序号与已有记录）。

### 原 L447 · 文档注释
关联代码：`pub fn drain(&self, turn_id: &str) -> Vec<agent_core::db::models::LlmTraceRecord> {`

> 取出并清空某回合的全部记录，供 `finish` 批量落库。

### 原 L459 · 文档注释
关联代码：`pub fn persist(`

> 批量落库；单条失败只记 `warn`，不影响其它记录与回答返回。

### 原 L479 · 行注释
关联代码：`let buffer = buffers`

> 未显式 begin 时按需建缓冲：finish 仍会 drain 落库，不丢数据。

### 原 L511 · 文档注释
关联代码：`struct TurnLogBuffer {`

> 回合日志的内存缓冲。`emit` 为 false 时只落库、不推实时事件。

### 原 L518 · 文档注释
关联代码：`user_message_id: Option<String>,`

> 本回合已落库的用户消息 id；拆解先落库后，发送入口据此跳过重复插入。

### 原 L525 · 文档注释
关联代码：`pub struct TurnLogBook {`

> 回合日志收集器：`begin` 建缓冲，`push` 追加并推事件，`finish` 落库并清理。
> 用 `std::sync::Mutex` 而不是 tokio 锁：临界区只做内存操作，绝不能跨
> `.await` 持锁；`finish` 先取出并克隆条目，释放锁后才 await 写库。

### 原 L530 · 文档注释
关联代码：`events: Option<Arc<dyn agent_core::events::EventSink>>,`

> 为 `None` 时（单测）不推事件。

### 原 L533 · 文档注释
关联代码：`cancels: StdMutex<HashMap<String, CancelToken>>,`

> 会话取消令牌表：新回合占位时登记，`finish` 时移除。

### 原 L535 · 文档注释
关联代码：`traces: Arc<TurnTraceBook>,`

> 同一回合的 LLM 原文留痕；与日志同生共死，`finish` 时一并落库。

### 原 L540 · 文档注释
关联代码：`pub fn new(events: Arc<dyn agent_core::events::EventSink>) -> Self {`

> 生产环境构造：实时事件发往前端。

### 原 L550 · 文档注释
关联代码：`#[cfg(test)]`

> 无事件通道的构造，仅供单测使用。

### 原 L561 · 文档注释
关联代码：`pub fn traces(&self) -> Arc<TurnTraceBook> {`

> 共享的原文收集器：供调用链构造 [`agent_core::llm_trace::TraceCtx`]。

### 原 L566 · 文档注释
关联代码：`pub fn begin(`

> 开始（或复用）一个回合，返回 `turn_id`。
> 同一 `turn_id` 已存在时直接复用，不覆盖已有条目：前端在
> `decompose_message` → 确认 → `send_message_stream` 之间复用同一个 id。
> 缺省时后端生成 UUID。`emit` 只在新建缓冲时生效。

### 原 L608 · 行注释
关联代码：`self.traces.begin(&id, session_id, emit);`

> 原文留痕与日志共用同一回合生命周期。

### 原 L611 · 行注释
关联代码：`self.push(`

> 回合的第一条永远是「收到提问」，完整正文只进 detail。

### 原 L623 · 文档注释
关联代码：`pub fn reserve(`

> 原子回合准入：把「检查会话是否忙」和「占用回合」放在同一把锁内。
> 同一 `turn_id` 复用（拆解 → 普通聊天）时视为同一逻辑回合直接放行；
> 会话已有其它进行中回合时返回 `Err(active_turn_id)` 且不修改任何状态。

### 原 L674 · 行注释
关联代码：`self.cancels`

> 每个新回合注册全新取消令牌。

### 原 L681 · 行注释
关联代码：`self.push(`

> 回合的第一条永远是「收到提问」，完整正文只进 detail。

### 原 L693 · 文档注释
关联代码：`pub fn cancel_token(&self, session_id: &str) -> CancelToken {`

> 取（或懒创建）会话取消令牌。

### 原 L703 · 文档注释
关联代码：`pub fn cancel_session(&self, session_id: &str) -> bool {`

> 触发会话取消；返回是否存在令牌。

### 原 L718 · 文档注释
关联代码：`pub fn is_cancel_requested(&self, session_id: &str) -> bool {`

> 本会话当前回合是否已请求取消。

### 原 L728 · 文档注释
关联代码：`pub fn push(`

> 追加一条日志；`detail` 会按 8KB 上限截断。
> 实时事件里的 `detail` 一律置空：前端展开明细时再按 `turn_id` 拉完整记录。

### 原 L748 · 行注释
关联代码：`if buffer.entries.len() >= TURN_LOG_MAX_ENTRIES {`

> 超过条数上限后直接丢弃：截断提示会在 finish 时补一条。

### 原 L785 · 文档注释
关联代码：`pub fn set_meta(&self, turn_id: &str, model_id: Option<&str>, persona: Option<&str>) {`

> 记录本次回合的模型与人设，供摘要展示。

### 原 L801 · 文档注释
关联代码：`pub fn set_path(&self, turn_id: &str, path: &str) {`

> 记录本回合的执行路径（fast/deep/planned/autonomous）。

### 原 L812 · 文档注释
关联代码：`pub fn set_user_message(&self, turn_id: &str, message_id: &str) {`

> 记录本回合已落库的用户消息 id（拆解阶段先落库）。

### 原 L823 · 文档注释
关联代码：`pub fn user_message_for_turn(&self, turn_id: &str) -> Option<String> {`

> 取本回合已落库的用户消息 id；没有则 `None`。

### 原 L834 · 文档注释
关联代码：`pub fn turn_for_session(&self, session_id: &str) -> Option<String> {`

> 按会话查找进行中的回合（同一会话同时只应有一个）。

### 原 L846 · 文档注释
关联代码：`pub fn stale_turn_for_session(`

> 查找本会话中空闲超过 `max_idle` 的回合（疑似异常退出后残留）。
> 以最后一条日志的时间为准；没有日志时退回回合开始时间。调用方负责
> 结束这个回合，避免一个报错把会话永久卡在 busy。

### 原 L880 · 文档注释
关联代码：`pub fn has_active_turns(&self) -> bool {`

> 是否有进行中的回合。
> 服务端据此在 `initialize` 里报告 `busy`：有回合时不得静默终止旧 daemon。

### 原 L891 · 文档注释
关联代码：`pub async fn finish(`

> 结束回合：截断超限内容、写库、推 `session_log_done`、移除缓冲。
> 重复调用幂等：第二次找不到缓冲即静默返回 `false`。写库失败只记
> `warn`，不影响回答返回。

### 原 L902 · 行注释
关联代码：`let traces = self.traces.drain(turn_id);`

> 先取出原文记录：即便日志缓冲已不存在（重复 finish），也照常落库。

### 原 L905 · 行注释
关联代码：`let removed = {`

> 锁只用于取走缓冲，取值后立刻释放，避免跨 `.await` 持锁。

### 原 L985 · 文档注释
关联代码：`fn release_sync(&self, turn_id: &str) {`

> 同步移除回合缓冲（仅 Drop 兜底且无 Tokio 运行时可用时使用）。

### 原 L1001 · 文档注释
关联代码：`pub struct TurnGuard {`

> 回合收尾守卫：持有者未显式收尾就退出时，Drop 兜底写失败终态并释放 busy。

### 原 L1010 · 文档注释
关联代码：`pub fn new(turn_logs: Arc<TurnLogBook>, db: Arc<Mutex<Database>>, turn_id: String) -> Self {`

> 为一个已占用的回合创建守卫。

### 原 L1020 · 文档注释
关联代码：`pub async fn finish(mut self, status: &str, path: &str) -> bool {`

> 显式收尾（成功/失败/取消），并阻止 Drop 再次收尾。

### 原 L1037 · 行注释
关联代码：`match tokio::runtime::Handle::try_current() {`

> Drop 不能 await：有运行时则 spawn 兜底收尾；否则同步移除缓冲释放 busy。

### 原 L1049 · 文档注释
关联代码：`fn truncate_chars(text: &str, limit: usize) -> String {`

> 字符级截断（避免切断 UTF-8）。

### 原 L1057 · 文档注释
关联代码：`fn sanitize_detail(detail: Option<Value>) -> Option<Value> {`

> 单条 `detail` 超过 8KB 时替换为截断说明，保留前 2000 字预览。

### 原 L1075 · 文档注释
关联代码：`fn truncation_notice() -> agent_core::db::models::TurnLogEntry {`

> 截断提示条目：`seq` 为 0，表示不是真实的执行步骤。

### 原 L1089 · 文档注释
关联代码：`fn enforce_limits(entries: &mut Vec<agent_core::db::models::TurnLogEntry>) {`

> 施加条数与体积上限：超限丢最旧的条目，并追加一条 notice。

### 原 L1118 · 文档注释
关联代码：`struct McpOnDemandResolver {`

> MCP 按需连接解析器。
> 当执行器遇到尚未注册的工具时，按 `<server>__<tool>` 前缀找到声明了
> `launch_on_demand` 的服务器并连接；连接成功后工具会被注册进注册表。
> 连接流程内部会锁注册表，因此本实现必须只在**未持有注册表锁**时被调用
> （见 `ToolResolver` 的文档）。

### 原 L1134 · 行注释
关联代码：`{`

> 可能刚被其他调用注册好，先查一次，避免重复连接。

### 原 L1142 · 行注释
关联代码：`let config = {`

> 复制配置后立即释放配置锁：连接可能耗时，不能长时间占住配置。

### 原 L1151 · 行注释
关联代码：`if self.mcp.is_connected(&config.id).await {`

> 已连接但工具仍未注册，说明该服务器没有这个工具，重连也没有意义。

### 原 L1200 · 行注释
关联代码：`use super::{`

> ── 回合日志 ──

### 原 L1259 · 行注释
关联代码：`assert!(book`

> 刚活动过的回合不算残留。

### 原 L1263 · 行注释
关联代码：`assert_eq!(`

> 阈值为 0 时任何回合都算残留，并返回正确的 turn id。

### 原 L1269 · 行注释
关联代码：`assert!(book`

> 其它会话不受影响。

### 原 L1311 · 行注释
关联代码：`use super::TurnTraceBook;`

> ── LLM 原文留痕 ──

## `crates/api/src/subagent_runner.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 子代理后台运行：创建子会话、后台跑一个完整回合，并把结果回报父会话。
> `agent` 层只认识 [`SubagentRunner`] 抽象；真正的执行依赖整个 `AppState`，
> 因此实现放在 `api`。`AppState` 与运行器之间用 `Weak` 反向引用，避免
> 「状态持有运行器、运行器持有状态」的引用环。

### 原 L19 · 文档注释
关联代码：`const DELIVERY_ATTEMPTS: usize = 600;`

> 父会话忙碌时，回报最多等待的轮次（每轮 200ms）。

### 原 L22 · 文档注释
关联代码：`const MAX_TRACKED_TASKS: usize = 512;`

> 已结束任务的会话登记上限：登记只用于续跑，超限后按 task id 丢弃最老的。

### 原 L25 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 一个子任务的内存登记项。

### 原 L33 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 被取消的任务信息：用于向父会话回报「已取消」。

### 原 L41 · 文档注释
关联代码：`#[derive(Default)]`

> 子代理后台任务表。

### 原 L44 · 文档注释
关联代码：`state: OnceLock<Weak<AppState>>,`

> 装配完成后回填：运行器需要 `AppState` 才能跑完整回合。

### 原 L46 · 文档注释
关联代码：`tasks: Mutex<HashMap<String, TaskSlot>>,`

> `task_id → 子会话登记`；同时充当续跑索引。

### 原 L48 · 文档注释
关联代码：`handles: Mutex<HashMap<String, tokio::task::JoinHandle<()>>>,`

> `task_id → 后台句柄`；退出时统一 abort。

### 原 L54 · 文档注释
关联代码：`pub fn new() -> Self {`

> 新建一个空的运行表。

### 原 L59 · 文档注释
关联代码：`pub fn attach(&self, state: &Arc<AppState>) {`

> 回填宿主状态；重复调用只保留第一次。

### 原 L64 · 文档注释
关联代码：`pub fn cancel_all(&self) {`

> 取消全部在跑的子任务；用于进程退出与测试收尾。

### 原 L73 · 文档注释
关联代码：`pub fn is_running(&self, session_id: &str) -> bool {`

> 该子会话当前是否有后台任务在跑。

### 原 L97 · 文档注释
关联代码：`pub fn cancel_session(&self, session_id: &str) -> Option<CancelledTask> {`

> 取消某个子会话上仍在跑的任务；没有在跑的任务（或已结束）返回 `None`。
> 会话登记保留：用户之后仍可用同一个 `task_id` 在该子会话里续跑。
> 返回被取消任务的信息，调用方负责向父会话回报。

### 原 L136 · 行注释
关联代码：`let resolved = state`

> 未知 agent 或不允许的 mode 一律失败关闭，不创建子会话。

### 原 L159 · 行注释
关联代码：`let brief_json = request`

> 任务简报落库：新建子会话时随行写入，续跑时用新简报覆盖。

### 原 L167 · 行注释
关联代码：`let existing = request.task_id.as_deref().and_then(|task_id| {`

> 续跑：同一 task_id 复用原子会话，但提示词仍要在该会话里执行。

### 原 L268 · 行注释
关联代码：`if let Ok(mut handles) = state_for_task.background.handles.lock() {`

> 任务已结束：句柄本身没有保留价值，及时回收。

### 原 L282 · 文档注释
关联代码：`fn prune_tasks(tasks: &mut HashMap<String, TaskSlot>) {`

> 会话登记超限时按 task id 字典序丢弃最老的；保留近期任务以支撑续跑。

### 原 L294 · 文档注释
关联代码：`pub async fn cancel_task(state: &AppState, session_id: &str) -> bool {`

> 协议入口：按子会话取消后台任务，并立刻向父会话回报「已取消」。
> 返回 `false` 表示该会话当前没有在跑的任务。

### 原 L302 · 行注释
关联代码：`deliver_now(`

> 取消是用户主动操作：立刻回报，不排队等父回合空闲。

### 原 L313 · 文档注释
关联代码：`async fn deliver_report(`

> 把子代理结果写进父会话并通知前端；父回合进行中时排队等待。

### 原 L333 · 文档注释
关联代码：`async fn deliver_now(`

> 不等待父回合空闲，直接落库并通知。

### 原 L358 · 行注释
关联代码：`let payload = serde_json::json!({`

> 独立 topic：`stream_chunk` 没有会话维度（桌面端转发时会丢掉帧上的 session_id），
> 后台任务如果复用它会串进用户正在看的任意会话。这里把 session_id 放进 payload。

### 原 L385 · 文档注释
关联代码：`async fn git_project_id(state: &AppState, repo_dir: &std::path::Path) -> String {`

> 在 `dir` 下建一个已初始化 Git 的项目，返回其 id（供 create_session 绑定）。

### 原 L454 · 行注释
关联代码：`let error = state`

> 内置 planner 是 primary-only。

### 原 L467 · 行注释
关联代码：`state.background.tasks.lock().unwrap().insert(`

> 直接登记一个已完成的任务，验证续跑不再新建子会话。

### 原 L500 · 行注释
关联代码：`let handle = tokio::spawn(async move {`

> 永不结束的后台任务，模拟正在跑的子代理。

### 原 L529 · 行注释
关联代码：`assert!(state.background.cancel_session("child-live").is_none());`

> 重复取消不应再次成功。

### 原 L644 · 行注释
关联代码：`let mut executed = false;`

> 续跑不能只是返回 id：提示词要在子会话里执行（用户消息立即落库）。

## `crates/api/src/task_protocol.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::prompts::{ids, PromptCatalog};`

> 任务协议提示片段：公共纪律 + 随模式替换的任务表示说明。
> 正文在提示词目录（`task_protocol.*`）里，本模块只负责拼接与工具名单。

### 原 L8 · 文档注释
关联代码：`pub fn task_protocol_text(catalog: &PromptCatalog, mode: TaskMode) -> String {`

> 拼接公共纪律与模式片段；正文来自提示词目录。

### 原 L22 · 文档注释
关联代码：`pub fn allowed_task_tools(mode: TaskMode) -> &'static [&'static str] {`

> 该模式允许暴露的任务工具名单：auto 同时暴露两种，todo / dag 各暴露一种。

## `crates/api/src/task_runtime.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::atomic::AtomicBool;`

> 任务模式的 API 侧实现：任务状态落库。

### 原 L15 · 文档注释
关联代码：`pub struct DbTaskStateStore {`

> 把任务载荷写入 `session_task_state`，并向前端推送状态变更。

### 原 L19 · 文档注释
关联代码：`chosen_emitted: AtomicBool,`

> 本回合是否已推送过 `task_mode_chosen`；模式一经锁定只需通知一次。

### 原 L24 · 文档注释
关联代码：`pub fn new(db: Arc<Mutex<Database>>, events: Arc<dyn agent_core::events::EventSink>) -> Self {`

> 用共享数据库与事件出口构造。

### 原 L59 · 行注释
关联代码：`let task = serde_json::from_str::<serde_json::Value>(payload)`

> 载荷是工具写入的 JSON；解析失败时整串下发，前端按原始文本兜底。

## `crates/api/src/todo_runner.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 线性任务清单执行器：按顺序执行 todo 项，每项一个隔离节点回合。
> 状态变更仅经 [`TaskStateStore::save`] 落库并触发前端刷新；
> 某项失败即停，剩余项保持 `pending`。

### 原 L19 · 文档注释
关联代码：`const ITEM_SUMMARY_MAX_CHARS: usize = 200;`

> 单项输出在摘要里的最大字符数。

### 原 L21 · 文档注释
关联代码：`const HISTORY_MAX_CHARS: usize = 2000;`

> 注入前序结果时单项的最大字符数。

### 原 L24 · 文档注释
关联代码：`pub struct TodoExecutor {`

> 顺序执行清单项的执行器。

### 原 L32 · 文档注释
关联代码：`pub(crate) fn new(`

> 用任务状态存储、回合上下文与节点执行器构造。

### 原 L45 · 文档注释
关联代码：`async fn save(&self, items: &[TodoItem]) -> Result<(), String> {`

> 把当前清单状态落库（完整载荷，与 `todo_write` 同构）。

### 原 L76 · 行注释
关联代码：`let agents = self`

> 清单项没有自己的角色配置：统一用默认编辑器角色与当前会话模型。

### 原 L97 · 行注释
关联代码：`let item_allowed = intersect_tools(&role, self.context.tool_ceiling.as_deref());`

> 清单项统一使用固定的 editor 角色能力。

### 原 L136 · 行注释
关联代码：`outcome.failed += 1;`

> 保持 in_progress 作为失败位置标记，剩余项不动。

### 原 L170 · 文档注释
关联代码：`#[derive(Default)]`

> 记录每次保存的测试存储。

### 原 L201 · 文档注释
关联代码：`struct MockNodeExecutor {`

> 可编程节点执行器：记录调用顺序，可在指定项失败。

## `crates/api/src/tool.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::{AppError, Result};`

> 工具开关的纯 Rust 实现。
> 「已注册」与「已启用」是两件事：注册表里的工具始终存在，是否对模型
> 可见由 `AppConfig::enabled_tools` 决定。

### 原 L12 · 文档注释
关联代码：`pub async fn list_tools(state: &AppState) -> Result<Vec<ToolInfo>> {`

> 列出所有已注册工具。
> `enabled` 直接来自注册表——它在构造时已按配置初始化、在 `toggle_tool`
> 时同步更新，这里再用配置覆盖只会引入两份真相。

### 原 L21 · 文档注释
关联代码：`pub async fn toggle_tool(state: &AppState, name: String, enabled: bool) -> Result<()> {`

> 启用或禁用某个工具，并同步到配置。
> 工具未注册时返回 `NotFound`（禁用不存在的工具没有意义）。

### 原 L28 · 行注释
关联代码：`if !tools.list().iter().any(|t| t.name == name) {`

> 先确认工具存在。

### 原 L46 · 文档注释
关联代码：`pub fn merge_reset_enabled(`

> 合并「恢复默认」后的启用列表：保留 MCP 等非内置条目，内置条目以出厂默认为准。

### 原 L65 · 文档注释
关联代码：`pub async fn reset_tools(state: &AppState) -> Result<Vec<ToolInfo>> {`

> 把内置工具恢复到出厂启用状态；MCP 工具的配置条目原样保留。

### 原 L78 · 文档注释
关联代码：`pub fn list_shell_processes(state: &AppState) -> Result<Vec<ProcessInfo>> {`

> 列出全部后台 shell 进程（按启动时间倒序）。

### 原 L83 · 文档注释
关联代码：`pub async fn kill_shell_process(state: &AppState, id: String) -> Result<bool> {`

> 结束一个后台 shell 进程；未知或已结束的 id 幂等返回 `false`。

### 原 L88 · 文档注释
关联代码：`pub async fn respond_tool_approval(state: &AppState, id: String, approved: bool) -> Result<()> {`

> 回复一次工具审批请求。
> 找不到对应请求（已超时或已回复）时返回 `NotFound`，前端据此收起弹窗。

### 原 L125 · 文档注释
关联代码：`#[tokio::test]`

> 未知的后台进程 id 必须幂等返回 `false`，不能报错。

## `crates/api/src/toolchain.rs`

### 原 L1 · 模块文档
关联代码：`use crate::state::AppState;`

> 工具链（运行时检测、安装、版本切换）的纯 Rust 实现。
> 运行时引擎在 `agent_runtime::toolchain`；这里把命令层需要的入口暴露成
> 与 Tauri 无关的函数，供 `desktop` 的 `#[tauri::command]` 与 `agent-server`
> 的方法分派共用。项目绑定相关实现在 [`crate::project_env`]。
> 所有入口都通过 `runtime_type: String` 接收运行时类型（`node`、`python`
> 等），解析失败返回 `InvalidInput`，不会 panic。

### 原 L20 · 行注释
关联代码：`pub async fn list_runtimes(state: &AppState) -> Result<Vec<RuntimeInfo>> {`

> ── 检测 ──

### 原 L22 · 文档注释
关联代码：`pub async fn list_runtimes(state: &AppState) -> Result<Vec<RuntimeInfo>> {`

> 重新探测全部运行时并刷新缓存，返回探测结果。
> 会真实执行 `node --version` 一类的命令，因此有明显耗时；界面首屏应改用
> [`get_cached_runtimes`]。

### 原 L30 · 文档注释
关联代码：`pub async fn get_cached_runtimes(state: &AppState) -> Result<Vec<RuntimeInfo>> {`

> 读取上次探测写入的缓存，不执行任何外部命令。
> 与 [`list_runtimes`] 的区别：这里只读内存/磁盘缓存，永远不会触发新的
> 探测；缓存为空时返回空列表（或仅有未知项），而不是去现场检测。

### 原 L38 · 文档注释
关联代码：`pub async fn refresh_runtime(state: &AppState, runtime_type: String) -> Result<RuntimeInfo> {`

> 只重新探测**指定**运行时，并更新它的缓存项。
> 与 [`list_runtimes`] 的区别：范围是单个运行时，适合用户手动点「刷新」
> 的场景；不会影响其他运行时的缓存。

### 原 L47 · 行注释
关联代码：`pub async fn install_runtime(`

> ── 安装 / 版本 ──

### 原 L49 · 文档注释
关联代码：`pub async fn install_runtime(`

> 安装指定版本（省略 `version` 时安装最新版）。
> 若该运行时配置了外部版本管理器（如 fnm），安装会委托给它；否则使用
> 内置下载安装。过程中通过 `install_progress` 事件推送进度。

### 原 L72 · 文档注释
关联代码：`pub async fn list_available_versions(`

> 列出可从 registry 下载的版本（动态发现，可能走网络）。

### 原 L81 · 文档注释
关联代码：`pub async fn refresh_version_cache(`

> 强制刷新某运行时的版本缓存，并返回刷新后的列表。
> 与 [`list_available_versions`] 的区别：后者优先读缓存，这里一定重新
> 拉取远端数据。

### 原 L93 · 文档注释
关联代码：`pub async fn list_installed_versions(`

> 列出某运行时在本机已安装的版本（含来源与路径）。

### 原 L102 · 文档注释
关联代码：`pub async fn switch_runtime_version(`

> 切换运行时版本。
> 只在应用内生效（写别名/默认版本），不修改系统 PATH。

### 原 L118 · 文档注释
关联代码：`pub async fn uninstall_runtime_version(`

> 卸载指定的已安装版本，返回卸载后的运行时状态。

### 原 L132 · 文档注释
关联代码：`pub async fn open_version_directory(`

> 在系统文件管理器中打开某个版本的安装目录，返回该目录路径。
> 目录不存在时返回 `NotFound`（而不是静默无操作）。这里只是启动外部
> 进程，不依赖桌面 GUI。

### 原 L156 · 行注释
关联代码：`std::process::Command::new("explorer")`

> explorer /select,<path> 会打开父目录并选中文件；
> 这里传入的是目录，直接打开即可。

### 原 L182 · 文档注释
关联代码：`pub async fn get_runtime_install_dir(state: &AppState) -> Result<String> {`

> 读取当前运行时安装目录（绝对路径字符串）。

### 原 L188 · 文档注释
关联代码：`pub async fn set_runtime_install_dir(state: &AppState, dir: String) -> Result<String> {`

> 修改运行时安装目录并持久化到配置，返回生效后的路径。
> 只改变后续安装的落点；已安装的版本不会被移动。

### 原 L198 · 行注释
关联代码：`{`

> 写入配置，重启后仍然生效。

### 原 L208 · 文档注释
关联代码：`pub async fn validate_runtime(state: &AppState, runtime_type: String) -> Result<String> {`

> 检查运行时是否可用，返回**人类可读的状态文案**而不是错误。
> 成功时是 `✅ <名称> 可用`，失败时是底层给出的原因（例如「未检测到
> node」）。调用方（MCP 模块）依赖「永远 `Ok`」这一约定来展示提示，
> 因此不要把不可用转换成 `Err`。

### 原 L221 · 行注释
关联代码：`pub async fn get_version_managers(runtime_type: String) -> Result<Vec<VersionManager>> {`

> ── 版本管理器 ──

### 原 L223 · 文档注释
关联代码：`pub async fn get_version_managers(runtime_type: String) -> Result<Vec<VersionManager>> {`

> 列出某运行时所有可用的外部版本管理器（如 fnm、pyenv）。

### 原 L229 · 文档注释
关联代码：`pub async fn set_active_manager(`

> 设置某运行时使用的版本管理器并持久化。
> `manager_id` 必须是 [`get_version_managers`] 返回的 id；这里不做存在性
> 校验，写错会在后续安装时才失败。

### 原 L245 · 文档注释
关联代码：`pub async fn get_active_manager(state: &AppState, runtime_type: String) -> Result<Option<String>> {`

> 读取某运行时当前配置的版本管理器 id；未配置时返回 `None`。

### 原 L252 · 文档注释
关联代码：`pub async fn install_manager_tool(manager_id: String, download_url: String) -> Result<String> {`

> 下载并安装一个版本管理器可执行文件，返回安装结果说明。
> 支持 `.tar.gz` / `.tgz` / `.zip` / 单文件 `.gz`；可执行文件会被复制到
> `<config_dir>/agent/bin/`（Windows 下补 `.exe`）。
> 返回值是**面向用户的一句话**（形如 `<id> 已安装到 <路径>`），前端直接
> 展示；失败原因通过 `Err` 返回，而不是混在字符串里。

### 原 L274 · 行注释
关联代码：`let Some(binary) = find_manager_binary(&temp_dir, &manager_id, 1) else {`

> 归档布局因项目而异：有的直接放在根目录，有的多套一层子目录。
> 只向下探测一层，与历史行为保持一致。

### 原 L289 · 行注释
关联代码：`#[allow(clippy::disallowed_methods)]`

> ── 建议 / 别名 / 解析 ──

### 原 L291 · 行注释
关联代码：`#[allow(clippy::disallowed_methods)]`

> `serde_json::json!` 展开出的代码会被 clippy 判为 unwrap。

### 原 L293 · 文档注释
关联代码：`pub async fn suggest_runtime_for_command(`

> 根据命令行内容推断它需要的运行时（供 MCP 对话框提示用）。
> 返回的 JSON 字段：`runtime_type`、`available`、`version`、`source`、
> `display_name`。推断不出来时 `runtime_type` 与 `display_name` 为 `null`，
> 并带上 `error` 说明。

### 原 L321 · 文档注释
关联代码：`pub async fn set_runtime_default(`

> 设置某运行时的默认版本（同时写别名与配置）。

### 原 L339 · 文档注释
关联代码：`pub async fn get_runtime_default(state: &AppState, runtime_type: String) -> Result<Option<String>> {`

> 读取某运行时的默认版本；未设置时返回 `None`。

### 原 L345 · 文档注释
关联代码：`pub async fn resolve_version(`

> 把版本规格（`latest`、`lts`、`20`、`^20.1` 等）解析成精确版本号。

### 原 L355 · 文档注释
关联代码：`pub async fn check_runtime_updates(state: &AppState) -> Result<Vec<VersionUpdate>> {`

> 检查所有运行时是否有可升级版本（可能走网络）。

### 原 L360 · 文档注释
关联代码：`pub async fn detect_path_conflicts(_state: &AppState) -> Result<Vec<PathConflict>> {`

> 检测 PATH 冲突：同一运行时在 PATH 上有多个可执行文件。

### 原 L371 · 行注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> ── 批量安装 ──

### 原 L387 · 文档注释
关联代码：`pub async fn batch_install_runtimes(`

> 批量安装多个运行时，逐项 emit `install_progress`。
> 单项失败不会中断整批：失败信息写进对应的 [`BatchInstallResult`]。
> `runtime_type` 解析失败仍会让整个调用返回 `Err`（属于调用方参数错误）。

### 原 L431 · 行注释
关联代码：`pub async fn get_runtime_disk_usage(state: &AppState) -> Result<Vec<DiskUsageItem>> {`

> ── 磁盘占用 ──

### 原 L433 · 文档注释
关联代码：`pub async fn get_runtime_disk_usage(state: &AppState) -> Result<Vec<DiskUsageItem>> {`

> 统计所有运行时占用的磁盘空间。

### 原 L438 · 行注释
关联代码：`async fn current_active_manager(state: &AppState, rt: &RuntimeType) -> Option<String> {`

> ── 内部辅助 ──

### 原 L440 · 文档注释
关联代码：`async fn current_active_manager(state: &AppState, rt: &RuntimeType) -> Option<String> {`

> 读取某运行时当前配置的版本管理器 id；未配置时返回 `None`。

### 原 L446 · 文档注释
关联代码：`fn invalid_input(error: impl std::fmt::Display) -> AppError {`

> 把 IO/serde 错误统一包装成 `InvalidInput`。

### 原 L451 · 文档注释
关联代码：`fn reset_temp_dir(dir: &std::path::Path) -> Result<()> {`

> 清空并重建临时目录；不存在时直接创建。

### 原 L460 · 文档注释
关联代码：`async fn download_to(url: &str, dest: &std::path::Path) -> Result<()> {`

> 下载 `url` 并写入 `dest`。

### 原 L477 · 文档注释
关联代码：`fn extract_archive(`

> 按扩展名解压归档：`.tar.gz`/`.tgz`、`.zip`、单文件 `.gz`。
> 其他扩展名不做处理——后续「查找可执行文件」会因此失败并返回明确错误。

### 原 L511 · 文档注释
关联代码：`fn find_manager_binary(`

> 在解压目录中查找与管理器同名的可执行文件。
> `depth` 控制额外下探的子目录层数：0 只看当前目录，1 再看一层。

### 原 L536 · 文档注释
关联代码：`fn install_binary(binary: &std::path::Path, manager_id: &str) -> Result<String> {`

> 把可执行文件复制到 `<config_dir>/agent/bin/`，返回面向用户的说明。

## `crates/api/src/turn_harness.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::util::truncate_chars;`

> 统一回合执行器（TurnHarness）的纯决策内核。
> 这里不触碰 IPC、数据库与模型调用：只根据每段的 [`SegmentSummary`] 与预算
> 给出续跑 / 验收 / 收尾 / 中止决策，并提供续跑简报与收尾文本的拼装函数，
> 便于在单测里完整覆盖预算边界。

### 原 L11 · 文档注释
关联代码：`const DEFAULT_CONTINUATION_TEMPLATE: &str = "继续执行目标：{{goal}}`

> 未提供续跑模板时使用的内置简报模板。

### 原 L20 · 文档注释
关联代码：`const DEFAULT_RETRY_TEMPLATE: &str = "重试简报：`

> 未提供重试模板时使用的内置瞬时错误重试简报模板。

### 原 L30 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`

> 回合执行预算（纯值类型，来自 `HarnessAppConfig`）。

### 原 L33 · 文档注释
关联代码：`pub per_segment_turns: usize,`

> 单段工具循环允许的最大回合数。

### 原 L35 · 文档注释
关联代码：`pub max_segments: usize,`

> 单次用户请求最多执行的段数。

### 原 L37 · 文档注释
关联代码：`pub total_turns: usize,`

> 单次用户请求累计的最大回合数。

### 原 L39 · 文档注释
关联代码：`pub wall_time_limit_secs: u64,`

> 墙钟总预算（秒）；0 表示不限制。

### 原 L54 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 一段执行结果的摘要，供 [`HarnessTracker::on_segment`] 决策。

### 原 L57 · 文档注释
关联代码：`pub end: SegmentEnd,`

> 段结束原因。

### 原 L59 · 文档注释
关联代码：`pub turns_used: usize,`

> 本段实际消耗的回合数。

### 原 L61 · 文档注释
关联代码：`pub text: String,`

> 本段产出的文本。

### 原 L63 · 文档注释
关联代码：`pub failed_tools: usize,`

> 本段失败的工具调用次数。

### 原 L65 · 文档注释
关联代码：`pub pending_todos: Vec<String>,`

> 仍处于未完成状态的待办内容。

### 原 L67 · 文档注释
关联代码：`pub last_failure: Option<String>,`

> 最近一次失败摘要（失败工具名与结果，或段失败消息）。

### 原 L84 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 一段结束后的决策。

### 原 L87 · 文档注释
关联代码：`Continue {`

> 达到段上限但预算未耗尽：追加续跑简报继续下一段。

### 原 L89 · 文档注释
关联代码：`briefing: String,`

> 续跑简报文本。

### 原 L92 · 文档注释
关联代码：`Closure {`

> 模型声称完成但仍有待办或失败工具：追加一次核对段。

### 原 L94 · 文档注释
关联代码：`briefing: String,`

> 核对简报文本。

### 原 L97 · 文档注释
关联代码：`Retry {`

> 段因可重试的瞬时错误失败：注入重试简报并重跑本段（每回合至多一次）。

### 原 L99 · 文档注释
关联代码：`briefing: String,`

> 重试简报文本。

### 原 L102 · 文档注释
关联代码：`Finish {`

> 收尾：返回最终文本及是否真正完成。

### 原 L104 · 文档注释
关联代码：`text: String,`

> 最终文本。

### 原 L106 · 文档注释
关联代码：`completed: bool,`

> 是否判定目标已完成。

### 原 L109 · 文档注释
关联代码：`Abort {`

> 硬错误中止。

### 原 L111 · 文档注释
关联代码：`error: String,`

> 错误信息。

### 原 L116 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 跨段累计的预算与进度追踪器。

### 原 L129 · 文档注释
关联代码：`pub fn new(goal: impl Into<String>, budget: HarnessBudget) -> Self {`

> 以目标与预算创建追踪器。

### 原 L142 · 文档注释
关联代码：`pub fn segment_no(&self) -> usize {`

> 已处理（含当前）的段数。

### 原 L147 · 文档注释
关联代码：`pub fn turns_used(&self) -> usize {`

> 累计已消耗的回合数。

### 原 L152 · 文档注释
关联代码：`pub fn next_segment_turns(&self) -> usize {`

> 下一段可用的回合上限：单段预算与剩余总回合预算取较小值。

### 原 L158 · 文档注释
关联代码：`pub fn on_segment(&mut self, summary: &SegmentSummary, elapsed_secs: u64) -> HarnessDecision {`

> 消费一段摘要并给出下一决策。

### 原 L173 · 行注释
关联代码：`if let SegmentEnd::Failed(message) = &summary.end {`

> 硬错误优先于预算判断：仅可识别的瞬时 provider 错误允许一次段级重试，
> 其余（鉴权、参数、取消等）以及重试用尽/预算耗尽都必须失败而非收尾完成。

### 原 L198 · 行注释
关联代码：`let completed_cleanly =`

> 正常完成（无剩余待办与失败工具）优先于预算边界：恰好用尽段数或回合预算
> 的本段若已完成目标，必须按完成收尾，不能被误报为未完成。

### 原 L225 · 行注释
关联代码：`if has_blocking_items(summary) && !self.closure_used {`

> 待办未清或存在失败工具时，最多追加一次核对段。

### 原 L239 · 行注释
关联代码：`if has_blocking_items(summary) {`

> 核对段之后仍有阻塞项：预算未耗尽就自动续跑，直到预算耗尽再诚实收尾。

### 原 L264 · 文档注释
关联代码：`fn remaining_items(summary: &SegmentSummary) -> Vec<String> {`

> 汇总当前段仍待处理的事项：未完成待办 + 失败工具摘要。

### 原 L281 · 文档注释
关联代码：`fn has_blocking_items(summary: &SegmentSummary) -> bool {`

> 是否仍有需要 harness 续跑的阻塞项：只有失败的工具调用会驱动续跑。
> 未完成待办由任务执行器在工具调用内处理，不再作为续跑依据。

### 原 L288 · 文档注释
关联代码：`pub fn is_transient_provider_error(message: &str) -> bool {`

> 判断错误消息是否属于可重试的瞬时 provider 故障。
> 仅识别明确的瞬时信号：408/429/5xx 状态码、限流/过载/服务不可用、
> 超时与连接中断类文本。鉴权失败（401/403）、参数非法与取消一律不重试。

### 原 L336 · 文档注释
关联代码：`fn contains_status_token(lower: &str, token: &str) -> bool {`

> 按非字母数字边界匹配数字状态码，避免 500 命中 5000 之类的普通数字。

### 原 L346 · 文档注释
关联代码：`pub fn build_continuation_briefing(`

> 按模板拼装续跑简报，替换 `{{goal}}` 等占位符。

### 原 L407 · 文档注释
关联代码：`pub fn build_finish_text(remaining: &[String], budget_exhausted: bool) -> String {`

> 拼装未完成收尾的用户提示文本（不回显内部预算字段与诊断格式）。

### 原 L423 · 文档注释
关联代码：`pub fn next_segment_messages(base: &[Message], briefing: &str) -> Vec<Message> {`

> 在基础消息后追加续跑简报（作为最后一条 user 消息），保留原有系统提示。

### 原 L430 · 文档注释
关联代码：`pub fn pending_todo_items(payload: &str) -> Vec<String> {`

> 从 todo 工具 payload 解析待办项内容。
> 格式为 `{"kind":"todo","todos":[{"id","content","status"}]}`，仅返回
> `status` 为 `pending` 或 `in_progress` 的 `content`；解析失败返回空列表。

### 原 L546 · 行注释
关联代码：`match t.on_segment(&summary, 1) {`

> 待办由任务执行器在工具调用内处理，harness 不再因此续跑。

### 原 L779 · 行注释
关联代码：`let budget = HarnessBudget {`

> 剩余总回合不足一个单段预算时按剩余量收紧。

## `crates/api/src/ui.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::PathBuf;`

> 命令层的运行环境视图：事件出口 + 资源目录。
> 命令实现曾经直接持有 `tauri::AppHandle` 来 emit 事件、解析资源目录。
> 用 [`Ui`] 取代它之后，同一份实现既不依赖 Tauri，又能被 `desktop` 的
> `#[tauri::command]` 与 `agent-server` 的方法分派共用。

### 原 L16 · 文档注释
关联代码：`#[derive(Clone)]`

> 事件出口与资源目录的只读视图。

### 原 L19 · 文档注释
关联代码：`pub events: Arc<dyn EventSink>,`

> 业务事件出口。

### 原 L21 · 文档注释
关联代码：`pub resource_dir: PathBuf,`

> 打包资源目录。

### 原 L26 · 文档注释
关联代码：`pub fn from_state(state: &AppState) -> Self {`

> 从应用状态构造。

### 原 L34 · 文档注释
关联代码：`pub fn emit<T: Serialize>(&self, topic: &str, payload: T) {`

> 投递一条事件。
> 保留原来的两参数调用习惯；会话/回合归属在本阶段仍为 `None`，
> 由 Phase B 的服务端事件帧补齐。

## `crates/api/src/workflow.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::{AppError, Result};`

> 工作流的纯 Rust 实现。
> 工作流是 YAML 描述的多步骤管道，可在本机手动触发。变量与密钥存在
> `AppConfig` 里；密钥的读取接口只回传 key，不回传值。

### 原 L12 · 文档注释
关联代码：`pub async fn list_workflows(_state: &AppState) -> Result<Vec<WorkflowInfo>> {`

> 列出可用的工作流定义（扫描工作流目录）。

### 原 L17 · 文档注释
关联代码：`pub async fn run_workflow(state: &AppState, name: String) -> Result<String> {`

> 按名称执行一个工作流，返回文本形式的执行摘要。
> 名称在扫描结果里找不到时返回 `NotFound`。当前进度只写日志，尚未 emit
> 到前端。

### 原 L22 · 行注释
关联代码：`let workflows = agent_features::workflow::scanner::scan_workflow_files()?;`

> 在扫描结果里按名称找到工作流定义。

### 原 L29 · 行注释
关联代码：`let (event_tx, mut event_rx) = tokio::sync::mpsc::channel::<StepProgress>(100);`

> 建立步骤进度事件通道。

### 原 L32 · 行注释
关联代码：`tokio::spawn(async move {`

> 目前只把进度写进日志（后续可改为 emit 给前端）。

### 原 L44 · 行注释
关联代码：`let engine = agent_features::workflow::PipelineEngine::new(`

> 构造带 provider 与事件通道的执行引擎。

### 原 L55 · 行注释
关联代码：`let summary: Vec<String> = results`

> 汇总各步骤结果。

### 原 L70 · 文档注释
关联代码：`pub async fn list_workflow_runs(state: &AppState) -> Result<Vec<WorkflowRunRecord>> {`

> 列出最近的 50 次工作流执行记录。

### 原 L76 · 文档注释
关联代码：`pub async fn pause_workflow_schedule(_state: &AppState, name: String) -> Result<()> {`

> 请求暂停某工作流的调度。
> 调度器尚未实现，当前只记日志并返回 `Ok`（幂等）。

### 原 L87 · 文档注释
关联代码：`pub async fn resume_workflow_schedule(_state: &AppState, name: String) -> Result<()> {`

> 请求恢复某工作流的调度。
> 调度器尚未实现，当前只记日志并返回 `Ok`（幂等）。

### 原 L98 · 文档注释
关联代码：`pub async fn get_workflow_run_detail(state: &AppState, id: String) -> Result<WorkflowRunRecord> {`

> 读取单次执行记录；不存在时返回 `NotFound`。

### 原 L105 · 行注释
关联代码：`pub async fn set_workflow_var(state: &AppState, key: String, value: String) -> Result<()> {`

> ── 工作流变量 ──

### 原 L107 · 文档注释
关联代码：`pub async fn set_workflow_var(state: &AppState, key: String, value: String) -> Result<()> {`

> 设置一个工作流变量（明文，落 `config.json`）。

### 原 L115 · 文档注释
关联代码：`pub async fn delete_workflow_var(state: &AppState, key: String) -> Result<()> {`

> 删除一个工作流变量（不存在时也是成功）。

### 原 L123 · 文档注释
关联代码：`pub async fn list_workflow_vars(`

> 列出全部工作流变量（含值）。

### 原 L131 · 行注释
关联代码：`pub async fn set_workflow_secret(state: &AppState, key: String, value: String) -> Result<()> {`

> ── 工作流密钥 ──

### 原 L133 · 文档注释
关联代码：`pub async fn set_workflow_secret(state: &AppState, key: String, value: String) -> Result<()> {`

> 设置一个工作流密钥。

### 原 L141 · 文档注释
关联代码：`pub async fn delete_workflow_secret(state: &AppState, key: String) -> Result<()> {`

> 删除一个工作流密钥。

### 原 L149 · 文档注释
关联代码：`pub async fn list_workflow_secrets(state: &AppState) -> Result<Vec<String>> {`

> 列出全部工作流密钥的 **key**（出于安全考虑永不回传值）。

### 原 L151 · 行注释
关联代码：`let config = state.config.lock().await;`

> 只返回 key，不返回值（安全考虑）。

### 原 L156 · 行注释
关联代码：`pub async fn generate_workflow(state: &AppState, description: String) -> Result<String> {`

> ── AI 生成工作流 ──

### 原 L158 · 文档注释
关联代码：`pub async fn generate_workflow(state: &AppState, description: String) -> Result<String> {`

> 用默认模型把自然语言描述生成成工作流 YAML，保存到
> `~/.config/agent/workflows/ai-generated-<时间戳>.yaml`。
> 返回「保存路径 + YAML 内容」。没有默认模型时返回 `Provider` 错误；
> 取不到 home 目录时返回 `Io` 错误。

### 原 L164 · 行注释
关联代码：`let yaml = {`

> 取默认 provider 来调用 LLM。

### 原 L180 · 行注释
关联代码：`provider.prompt(&system_prompt, &description, None).await`

> 工作流生成没有会话上下文，不设缓存路由键。

### 原 L184 · 行注释
关联代码：`if let Some(home) = dirs::home_dir() {`

> 写入工作流目录。

## `crates/api/tests/agent_management.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> agent 管理操作：新建、更新、改名、源码保存与删除（含目录重载与来源回退）。

## `crates/api/tests/agents_catalog.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> agent 目录装配：启动时必须载入全局目录里的 Markdown 定义，
> 且项目侧目录固定为 `<workspace>/agents`。

### 原 L36 · 行注释
关联代码：`assert_eq!(`

> 项目侧目录是工作区下的 `agents/`，不能拿工作区根去递归扫全部 Markdown。

### 原 L43 · 文档注释
关联代码：`#[test]`

> `skills` 与 `mcp_servers` 声明必须从 frontmatter 一路透传到 `AgentDef`。

## `crates/api/tests/forced_git_workflow.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> 强制 Git 工作流（任务 3–7）：会话强制绑定项目并建立独立 worktree，
> 归档时合并回基线分支，删除时按风险强制确认。

### 原 L51 · 文档注释
关联代码：`fn git(dir: &Path, args: &[&str]) -> String {`

> 执行 git CLI 命令并返回 stdout（测试夹具，失败直接 panic）。

### 原 L69 · 文档注释
关联代码：`fn init_repo(dir: &Path) {`

> 初始化带首次提交的 main 仓库（配置仓库局部身份）。

### 原 L80 · 文档注释
关联代码：`async fn project_with_repo(env: &TestEnv, name: &str) -> (String, PathBuf) {`

> 建一个带 git 初始化的项目，返回项目 id 与仓库根目录。

### 原 L120 · 行注释
关联代码：`#[tokio::test]`

> ── 任务 4：创建会话强制绑定项目 ────────────────────────────────────────

### 原 L226 · 行注释
关联代码：`#[tokio::test]`

> ── 任务 5：项目 Git 接口与会话 Git 状态 ───────────────────────────────

### 原 L247 · 行注释
关联代码：`git(&plain, &["init", "-b", "main"]);`

> 先 git init + 配置局部身份（未提交），模拟用户已配置 git 的环境。

### 原 L264 · 行注释
关联代码：`let again = init_project_git(&env.state, &project.id)`

> 幂等

### 原 L308 · 行注释
关联代码：`std::fs::write(repo.join("dirty.txt"), "dirty\n").expect("write dirty");`

> 脏工作区禁止切换分支（不自动 stash）。

### 原 L359 · 行注释
关联代码：`#[tokio::test]`

> ── 任务 6：归档并合并 ─────────────────────────────────────────────────

### 原 L399 · 行注释
关联代码：`assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");`

> 主分支前进、文件出现、工作区干净。

### 原 L413 · 行注释
关联代码：`assert!(git(&repo, &["log", "--format=%s"]).contains("feat: add feature"));`

> worktree 提交信息保留在历史中。

### 原 L416 · 行注释
关联代码：`assert!(!worktree.exists(), "worktree 应被移除");`

> worktree 与分支清理干净，会话归档。

### 原 L422 · 行注释
关联代码：`let events = env.sink.events();`

> 发出 branch_merged 事件。

### 原 L517 · 行注释
关联代码：`std::fs::write(repo.join("README.md"), "main change\n").expect("write main");`

> 主分支同文件提交冲突改动。

### 原 L532 · 行注释
关联代码：`assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");`

> 主工作区已回滚且干净、停在原分支。

### 原 L584 · 行注释
关联代码：`#[tokio::test]`

> ── 任务 7：删除 / 放弃强确认守卫 ─────────────────────────────────────

## `crates/api/tests/overview.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::{BTreeMap, VecDeque};`

> `OverviewService` 的集成测试：审批、单飞、后台刷新、失败冷却与合并事件。

### 原 L41 · 文档注释
关联代码：`struct FakeModel {`

> 可配置响应与延迟的假模型。

### 原 L92 · 文档注释
关联代码：`struct FakeGate {`

> 可配置批准与否的假审批通道，并记录被请求次数。

### 原 L145 · 文档注释
关联代码：`fn branch_profile(store: &OverviewStore, root: &Path) -> Option<OverviewProfile> {`

> 取该 root 的唯一分支快照（测试工作区通常落在 `*` 分支）。

### 原 L337 · 行注释
关联代码：`let start_deadline = tokio::time::Instant::now() + Duration::from_secs(2);`

> 等后台任务进入模型调用，此时单飞表已被占用。

### 原 L409 · 行注释
关联代码：`model.push_error("boom");`

> 触发一次失败的后台刷新。

### 原 L466 · 行注释
关联代码：`std::fs::write(root.join("src/extra.rs"), "pub fn e() {}\n").expect("write extra");`

> 指纹再变后立即重试并成功。

### 原 L622 · 行注释
关联代码：`let mut stale_fp = current.clone();`

> 指纹不一致时标 stale 并保留基线 sections。

## `crates/api/tests/prompt_registry.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 提示词注册表的 API 层：列表、保存覆盖、恢复默认。

## `crates/api/tests/session_send.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 同一会话并发发送必须被 busy 守卫挡住。
> 用确定性的方式制造「进行中的回合」，不依赖线程竞态。

### 原 L12 · 文档注释
关联代码：`async fn create_test_session(`

> 建一个带 Git 仓库项目的测试会话。

### 原 L31 · 文档注释
关联代码：`fn test_state(dir: &std::path::Path) -> AppState {`

> 在隔离目录里装配一个真实 [`AppState`]（建库、迁移、写种子）。

### 原 L48 · 行注释
关联代码：`let turn_id = state`

> 直接登记一个进行中的回合，模拟上一轮尚未结束。

### 原 L76 · 文档注释
关联代码：`#[tokio::test]`

> 拆解与随后的普通聊天属于同一逻辑回合：前端会沿用同一个 `turn_id`，
> 后端不能把它误判成并发发送而拒绝。

### 原 L88 · 行注释
关联代码：`let result = agent_api::session::send_message_stream(`

> 未配置 provider，执行本身可能失败（或把失败写进回答后返回 Ok）；
> 这里只关心它没有被 busy 守卫拒绝。

### 原 L109 · 文档注释
关联代码：`#[tokio::test]`

> 两条并发发送在同一会话上只能准入一条，另一条立即得到 busy。

### 原 L116 · 行注释
关联代码：`let db_guard = state.db.lock().await;`

> 持住数据库锁：先让第一条发送完成同步占位并停在首个异步读取上，
> 再发起第二条，保证两路发送真正重叠。

### 原 L156 · 文档注释
关联代码：`#[tokio::test]`

> 活动回合期间归档与删除都必须被拒绝，且不影响回合继续占用。

### 原 L186 · 文档注释
关联代码：`#[tokio::test]`

> 取消运行中的回合：写入 cancelled 终态并释放会话 busy。

## `crates/api/tests/subagent_parallel.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 并行提交子代理任务：两个任务必须落到各自的子会话，并同时挂在父会话下。

### 原 L41 · 行注释
关联代码：`let (first, second) = tokio::join!(`

> 同时提交：两次 `run` 都立刻返回，后台任务各自跑在自己的子会话里。

## `crates/api/tests/subagent_visibility.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 子代理会话可见性：主列表隐藏，父会话内可按父会话查询。

## `crates/api/tests/support/mod.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 集成测试共享夹具：用 git CLI 初始化带首次提交的临时仓库。

### 原 L8 · 文档注释
关联代码：`pub fn init_git_repo(repo_dir: &Path) {`

> 在 `repo_dir` 初始化 main 分支仓库并提交一个文件（配置仓库局部身份）。

### 原 L33 · 文档注释
关联代码：`pub async fn git_project_id(state: &AppState, repo_dir: &Path) -> String {`

> 初始化临时仓库并注册为项目，返回项目 id。
