# 代码说明：features

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/features/src/agents/discovery.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> agent 文件发现、解析与合并。

### 原 L12 · 文档注释
关联代码：`#[derive(Debug, Default, Deserialize)]`

> frontmatter 的字段子集；缺省值由 `AgentDef` 的默认语义补齐。

### 原 L30 · 文档注释
关联代码：`pub fn id_from_path(root: &Path, file: &Path) -> String {`

> 路径相对根目录的 id：去掉 `.md`，分隔符统一为 `/`。

### 原 L37 · 文档注释
关联代码：`pub fn parse_agent(text: &str, id_hint: &str, source: AgentSource) -> Result<AgentDef, String> {`

> 解析单个 agent 文档；frontmatter 缺失或字段非法时返回错误。

### 原 L62 · 文档注释
关联代码：`pub fn discover(project_root: &Path, global_root: &Path) -> Vec<AgentDef> {`

> 项目与全局目录的全部文件定义：全局在前、项目在后。

### 原 L72 · 文档注释
关联代码：`pub fn merge(global: Vec<AgentDef>, project: Vec<AgentDef>) -> Vec<AgentDef> {`

> 合并两组定义；同名 id 由 `AgentCatalog::from_defs` 保证后到覆盖。

### 原 L77 · 文档注释
关联代码：`pub fn load_catalog(project_root: &Path, global_root: &Path) -> AgentCatalog {`

> 种子 + 全局 + 项目，构建完整目录。

### 原 L129 · 文档注释
关联代码：`pub type AgentPath = PathBuf;`

> 让定义路径满足类型引用，避免未使用告警。

## `crates/features/src/agents/document.rs`

### 原 L1 · 模块文档
关联代码：`use agent_engine::agents_catalog::agent_def::{`

> agent 定义的结构化字段模型：校验、Markdown 渲染与解析。
> 供管理页表单与源码双模式共用：表单一侧经 [`validate_fields`] /
> [`render_markdown`] 落成 Markdown，源码一侧经 [`parse_markdown`] /
> [`validate_raw_for_id`] 校验。

### 原 L15 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 管理页表单可编辑的字段集合。

### 原 L42 · 文档注释
关联代码：`pub fn fields_from_def(def: &AgentDef) -> AgentFields {`

> 从已解析的 [`AgentDef`] 提取可编辑字段。

### 原 L60 · 文档注释
关联代码：`pub fn validate_fields(fields: &AgentFields) -> Result<(), String> {`

> 校验表单字段：说明非空、步数至少 1、模型两端非空、权限规则非空。

### 原 L85 · 文档注释
关联代码：`pub fn render_markdown(fields: &AgentFields) -> Result<String, String> {`

> 把字段渲染为 Markdown 文档（YAML frontmatter + 正文）。
> 不写 `name`；默认值（`false` / 空数组 / 无）省略；正文字符串归一化换行并去掉前导空行。

### 原 L154 · 文档注释
关联代码：`pub fn parse_markdown(raw: &str) -> Result<AgentFields, String> {`

> 解析 Markdown 文档为字段并校验。

### 原 L162 · 文档注释
关联代码：`pub fn validate_raw_for_id(raw: &str, id: &str) -> Result<(), String> {`

> 校验源码模式文本：语法合法且 frontmatter 若含 `name` 必须与目标 id 一致。

## `crates/features/src/agents/frontmatter.rs`

### 原 L1 · 模块文档
关联代码：`use serde_yaml::{Mapping, Value};`

> 通用 YAML frontmatter 切分：返回元数据映射与正文。
> 与 `skills::frontmatter` 同源规则，但这里保留完整映射供 agent 定义使用。

### 原 L7 · 文档注释
关联代码：`pub fn split(text: &str) -> Option<(Mapping, String)> {`

> 切出 frontmatter 与正文；缺失或闭合失败时返回 `None`。

### 原 L9 · 行注释
关联代码：`let source = text.strip_prefix('\u{feff}').unwrap_or(text);`

> 去 BOM、归一化换行，使 LF/CRLF 行为一致。

## `crates/features/src/agents/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod discovery;`

> 从 Markdown 文件加载 agent 定义。

## `crates/features/src/agents/store.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> agent 定义文件的 id 校验与落盘辅助。

### 原 L5 · 文档注释
关联代码：`const MAX_ID_CHARS: usize = 200;`

> 单个 id 允许的最大长度（字符数）。

### 原 L7 · 文档注释
关联代码：`const ILLEGAL_CHARS: &[char] = &['\\', ':', '*', '?', '"', '<', '>', '|'];`

> Windows 与通配符语义下不允许出现在路径段里的字符。

### 原 L10 · 文档注释
关联代码：`pub fn validate_id(id: &str) -> Result<(), String> {`

> 校验 id：相对路径、以 `/` 分段、不含越界或非法字符。

### 原 L47 · 文档注释
关联代码：`pub fn agent_file_path(root: &Path, id: &str) -> Result<PathBuf, String> {`

> 计算 id 在根目录下的 Markdown 文件路径，并确认仍在根目录之内。

### 原 L65 · 文档注释
关联代码：`pub fn read_agent_file(root: &Path, id: &str) -> Result<String, String> {`

> 读取 agent 文件原文；不存在或读取失败都返回错误。

### 原 L72 · 文档注释
关联代码：`pub fn write_agent_file(root: &Path, id: &str, raw: &str) -> Result<PathBuf, String> {`

> 原子写入 agent 文件：同目录临时文件 + rename，失败时清理临时文件。

### 原 L99 · 行注释
关联代码：`if path.exists() {`

> Windows 下 rename 不能直接覆盖已存在的目标：先删再试一次。

### 原 L126 · 文档注释
关联代码：`pub fn delete_agent_file(root: &Path, id: &str) -> Result<bool, String> {`

> 删除 agent 文件；文件本来不存在返回 `Ok(false)`。

## `crates/features/src/agents/watch.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::PathBuf;`

> agent 目录热加载：监听全局与项目目录，变化后重解析并回调新目录。

### 原 L11 · 文档注释
关联代码：`pub fn spawn_watcher(`

> 监听两个目录；回调收到原子替换用目录。
> 返回的关闭句柄在 `Drop` 或调用 [`WatcherHandle::stop`] 时通知后台线程退出；
> 事件经防抖后再解析，避免编辑器一次保存触发多次重建。
> 目录可能启动时还不存在，因此先监听最近的已存在祖先（非递归），
> 等目录被创建后再补挂递归监听——否则用户新建 `agents/` 必须重启才生效。

## `crates/features/src/file_watch.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> 可关闭的目录文件监视器，供 agents / prompts 热加载复用。
> 后台线程监听两个根目录；目录不存在时先监听最近的已存在祖先（非递归），
> 等目录创建后再补挂递归监听。事件经防抖后触发回调，关闭信号在轮询切片内
> 生效，保证线程在有限时间内退出。

### 原 L13 · 文档注释
关联代码：`const POLL_SLICE: Duration = Duration::from_millis(50);`

> 等待事件的轮询切片，保证关闭信号能被及时观察到。

### 原 L15 · 文档注释
关联代码：`const DEBOUNCE: Duration = Duration::from_millis(150);`

> 一次保存可能触发多个事件，防抖窗口内静默后再重建。

### 原 L18 · 文档注释
关联代码：`pub struct WatcherHandle {`

> 后台 watcher 的关闭句柄。
> `Drop` 会置停止标志并尽量等待后台线程退出（最长约一个轮询周期加防抖窗口）。

### 原 L34 · 文档注释
关联代码：`pub fn stop(&mut self) {`

> 通知后台线程停止并等待其退出。

### 原 L42 · 文档注释
关联代码：`pub fn is_running(&self) -> bool {`

> 后台线程是否仍在运行（已停止返回 false）。

### 原 L57 · 文档注释
关联代码：`pub fn spawn_roots_watcher<F>(`

> 为两个根目录启动带防抖的文件监视线程。
> `label` 用于日志与错误文案；`on_change` 在每次防抖后的批量变化触发。

### 原 L87 · 行注释
关联代码：`let mut recursive: [bool; 2] = [false, false];`

> 已经递归监听成功的根：后续事件里不再重复挂载。

### 原 L106 · 行注释
关联代码：`let deadline = Instant::now() + DEBOUNCE;`

> 防抖：排空事件并等待静默，期间持续响应关闭信号。

### 原 L121 · 行注释
关联代码：`for (index, root) in roots.iter().enumerate() {`

> 目录可能是刚被创建的，补齐递归监听。

### 原 L135 · 文档注释
关联代码：`fn watch_root(`

> 监听一个根目录；目录不存在时改监听最近的已存在祖先（非递归）。
> 返回该根是否已进入递归监听。

### 原 L156 · 行注释
关联代码：`let Some(ancestor) = root.ancestors().skip(1).find(|path| path.is_dir()) else {`

> 目录还没建：监听最近的已存在祖先的非递归变动，等待创建事件。

### 原 L191 · 行注释
关联代码：`let target = root.join("probe.txt");`

> 通过文件变更触发一次回调，验证监视链路正常。

## `crates/features/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod agents;`

> 业务功能层：MCP 接入、记忆、人格、会话生命周期、技能、
> 工作区与工作流。
> 本层不依赖 `app`，也不直接依赖 Tauri——上层通过 IPC 命令调用它。

## `crates/features/src/mcp/config.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> MCP 服务器配置与状态枚举。
> 配置随 `AppConfig` 一起持久化到 `config.json`；旧版本只有
> `auto_connect` 布尔字段，新版本用 `startup` 策略描述优先级、延迟与重试，
> 反序列化时两者都兼容。

### 原 L13 · 行注释
关联代码：`#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]`

> ── 确认模式 ──

### 原 L15 · 文档注释
关联代码：`#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]`

> 单个 MCP 工具的确认模式。

### 原 L19 · 文档注释
关联代码：`#[default]`

> 直接执行，不询问（安全工具的默认值）

### 原 L22 · 文档注释
关联代码：`ConfirmOnce,`

> 每次调用都询问

### 原 L24 · 文档注释
关联代码：`Deny,`

> 历史配置兼容值；语义与 `ConfirmOnce` 相同，仍走用户确认不直接拒绝

### 原 L29 · 文档注释
关联代码：`pub fn as_str(&self) -> &'static str {`

> 返回供前端使用的字符串表示。

### 原 L38 · 文档注释
关联代码：`pub fn parse(s: &str) -> Self {`

> 从字符串解析；无法识别的值回退到 `AutoAllow`。

### 原 L48 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 单个 MCP 工具的配置。

### 原 L51 · 文档注释
关联代码：`#[serde(default = "default_tool_enabled")]`

> 是否启用（启用才会注册进 `ToolRegistry`）

### 原 L54 · 文档注释
关联代码：`#[serde(default)]`

> 该工具的确认模式

### 原 L63 · 行注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> ── 启动策略 ──

### 原 L65 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> MCP 服务器的启动策略。

### 原 L68 · 文档注释
关联代码：`#[serde(default)]`

> 启动优先级（越小越早）。为 `None` 表示仅手动启动。

### 原 L71 · 文档注释
关联代码：`#[serde(default)]`

> 所属优先级分组开始后再额外等待的毫秒数

### 原 L74 · 文档注释
关联代码：`#[serde(default = "default_launch_on_startup")]`

> 应用启动时自动连接

### 原 L77 · 文档注释
关联代码：`#[serde(default)]`

> 按需启动（首次工具调用时再连接）

### 原 L80 · 文档注释
关联代码：`#[serde(default = "default_max_retries")]`

> 连接失败时的最大重试次数

### 原 L83 · 文档注释
关联代码：`#[serde(default = "default_retry_delay_ms")]`

> 两次重试之间的等待毫秒数

### 原 L86 · 文档注释
关联代码：`#[serde(default = "default_health_check_interval_ms")]`

> 健康检查间隔毫秒数（0 表示关闭）

### 原 L119 · 文档注释
关联代码：`pub fn should_launch_on_startup(&self) -> bool {`

> 是否应在启动时自动连接：要求 `launch_on_startup` 且配置了优先级。

### 原 L125 · 行注释
关联代码：`#[derive(Debug, Clone, PartialEq)]`

> ── 连接状态 ──

### 原 L127 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq)]`

> MCP 服务器连接的运行时状态。

### 原 L130 · 文档注释
关联代码：`Disabled,`

> 用户禁用了该服务器

### 原 L132 · 文档注释
关联代码：`Waiting,`

> 在启动队列中等待（延迟计时）

### 原 L134 · 文档注释
关联代码：`Starting,`

> 正在启动子进程并完成 MCP 握手

### 原 L136 · 文档注释
关联代码：`Ready,`

> 已连接且工具已注册

### 原 L138 · 文档注释
关联代码：`Degraded,`

> 连接降级（健康检查失败但仍存活）

### 原 L140 · 文档注释
关联代码：`Stopping,`

> 正在优雅停止

### 原 L142 · 文档注释
关联代码：`Stopped,`

> 已完全停止 / 断开

### 原 L144 · 文档注释
关联代码：`Error(String),`

> 错误状态，附带信息

### 原 L149 · 文档注释
关联代码：`pub fn as_str(&self) -> &'static str {`

> 返回供前端使用的状态字符串。

### 原 L163 · 文档注释
关联代码：`pub fn is_active(&self) -> bool {`

> 是否处于可用状态（`Ready` 或 `Degraded`）。

### 原 L168 · 文档注释
关联代码：`pub fn error_message(&self) -> Option<&str> {`

> 错误状态时返回错误信息。

### 原 L177 · 行注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> ── MCP 服务器配置（保留 auto_connect 的向后兼容） ──

### 原 L179 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> MCP 服务器配置，作为 `AppConfig` 的一部分存入 `config.json`。

### 原 L182 · 文档注释
关联代码：`pub id: String,`

> 该服务器连接的唯一标识

### 原 L184 · 文档注释
关联代码：`pub name: String,`

> 用户可见的名称

### 原 L186 · 文档注释
关联代码：`pub command: String,`

> 启动命令（如 `npx`、`python`、`node`）

### 原 L188 · 文档注释
关联代码：`pub args: Vec<String>,`

> 传给命令的参数

### 原 L190 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 环境变量（可选）

### 原 L193 · 文档注释
关联代码：`#[serde(default)]`

> 启动策略（取代 auto_connect）

### 原 L196 · 文档注释
关联代码：`#[serde(`

> 旧字段：启动时自动连接（保留兼容，优先使用 `startup`）

### 原 L203 · 文档注释
关联代码：`#[serde(default)]`

> 单工具配置（工具名 → 配置）

### 原 L206 · 文档注释
关联代码：`#[serde(default)]`

> 运行时类型提示（如 `node`、`python`、`docker`、`uvx`、`go`）。
> 为空或 `auto` 时由命令推断。

### 原 L216 · 文档注释
关联代码：`fn deserialize_auto_connect<'de, D>(deserializer: D) -> Result<bool, D::Error>`

> 反序列化 `auto_connect`，使没有 `startup` 的旧配置仍可用。
> 存在 `startup` 时忽略该字段。

### 原 L227 · 文档注释
关联代码：`pub fn effective_runtime(&self) -> Option<RuntimeType> {`

> 取得该服务器实际生效的运行时类型。
> 显式配置时用配置值，否则从命令推断。

### 原 L238 · 文档注释
关联代码：`pub fn should_auto_connect(&self) -> bool {`

> 是否应自动连接（新启动策略优先，回退到旧 `auto_connect`）。

### 原 L247 · 文档注释
关联代码：`pub fn on_demand_config<'a>(`

> 找出可以按需启动来满足 `tool_name` 的服务器配置。
> 注册名格式为 `<server>__<tool>`；只考虑声明了 `launch_on_demand` 的服务器。
> 多个名称前缀同时命中时取最长前缀，保证结果与配置顺序无关。

## `crates/features/src/mcp/manager.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::{HashMap, VecDeque};`

> MCP 服务器连接管理器。
> 每个服务器是一个子进程：管理器负责启动、MCP 握手、工具注册、健康检查
> 与统计。工具以 [`McpToolWrapper`] 的形式注册进 `ToolRegistry`，实际调用
> 通过克隆的 `Peer<RoleClient>` 发回子进程。

### 原 L32 · 文档注释
关联代码：`const STDERR_BUFFER_LINES: usize = 1000;`

> stderr 环形缓冲区的最大行数。

### 原 L34 · 文档注释
关联代码：`const MIN_HEALTH_INTERVAL_MS: u64 = 5_000;`

> 健康检查的最小间隔，避免配置过小导致频繁加锁。

### 原 L36 · 文档注释
关联代码：`const GROUP_DELAY_MS: u64 = 500;`

> 优先级分组之间的等待时间。

### 原 L39 · 行注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> ── 对外类型 ──

### 原 L41 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> MCP 服务器暴露的某个工具的运行时信息。

### 原 L44 · 文档注释
关联代码：`pub name: String,`

> 工具名

### 原 L46 · 文档注释
关联代码：`pub description: String,`

> 来自 MCP 服务器的工具描述

### 原 L48 · 文档注释
关联代码：`pub enabled: bool,`

> 当前是否启用

### 原 L50 · 文档注释
关联代码：`pub confirmation: String,`

> 确认模式字符串：`auto_allow` | `confirm_once` | `deny`

### 原 L54 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一条连接的健康与使用统计。

### 原 L57 · 文档注释
关联代码：`pub uptime_seconds: u64,`

> 连接建立至今的秒数

### 原 L59 · 文档注释
关联代码：`pub total_calls: u64,`

> 通过该连接执行的工具调用总数

### 原 L61 · 文档注释
关联代码：`pub error_count: u64,`

> 失败的工具调用数

### 原 L63 · 文档注释
关联代码：`pub avg_latency_ms: f64,`

> 工具调用的平均延迟（毫秒）

### 原 L65 · 文档注释
关联代码：`pub last_error: Option<String>,`

> 最近一次错误信息

### 原 L69 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> MCP 服务器 stderr 的一行日志。

### 原 L77 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 通过 IPC 返回给前端的连接运行时信息。

### 原 L82 · 文档注释
关联代码：`pub status: String,`

> 状态字符串（`ready`、`starting`、`error`、`stopped` 等）

### 原 L84 · 文档注释
关联代码：`pub status_detail: Option<String>,`

> 人类可读的状态细节（例如错误信息）

### 原 L87 · 文档注释
关联代码：`pub tools: Vec<McpToolInfo>,`

> 带配置状态的详细工具列表

### 原 L89 · 文档注释
关联代码：`pub stats: ConnectionStats,`

> 健康与使用统计

### 原 L94 · 文档注释
关联代码：`struct ActiveConnection {`

> 一条活跃 MCP 连接的内部句柄。

### 原 L104 · 文档注释
关联代码：`shutdown: watch::Sender<bool>,`

> 断开或管理器释放时通知该连接的后台任务退出。

### 原 L108 · 文档注释
关联代码：`#[derive(Clone)]`

> MCP 工具调用的共享统计句柄。
> 这四项总是成组创建、成组传递，因此打包成一个结构体，
> 避免在函数签名里散落四个参数。

### 原 L114 · 文档注释
关联代码：`total_calls: Arc<AtomicU64>,`

> 累计调用次数。

### 原 L116 · 文档注释
关联代码：`error_count: Arc<AtomicU64>,`

> 累计失败次数。

### 原 L118 · 文档注释
关联代码：`latency_samples: Arc<StdMutex<Vec<u64>>>,`

> 每次调用的耗时样本（毫秒）。

### 原 L120 · 文档注释
关联代码：`last_error: Arc<StdMutex<Option<String>>>,`

> 最近一次失败的原因。

### 原 L125 · 文档注释
关联代码：`fn new() -> Self {`

> 创建一组全新的统计句柄。

### 原 L136 · 行注释
关联代码：`pub struct McpServerManager {`

> ── 管理器 ──

### 原 L138 · 文档注释
关联代码：`pub struct McpServerManager {`

> 管理 MCP 服务器连接的生命周期。
> 每个服务器以子进程运行，其工具注册到 `ToolRegistry`；断开连接时会把
> 这些工具一并注销。

### 原 L146 · 文档注释
关联代码：`connect_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,`

> 按服务器 id 串行化按需连接，避免并发重复拉起子进程。

### 原 L151 · 文档注释
关联代码：`pub fn new(tools: Arc<Mutex<ToolRegistry>>) -> Self {`

> 用共享的工具注册表构造管理器。

### 原 L161 · 文档注释
关联代码：`pub fn with_runtime_manager(mut self, rm: Arc<RuntimeManager>) -> Self {`

> 注入运行时管理器，用于连接前的依赖校验。

### 原 L167 · 行注释
关联代码：`pub async fn connect(&self, config: &McpServerConfig) -> Result<()> {`

> ── 对外 API ──

### 原 L169 · 文档注释
关联代码：`pub async fn connect(&self, config: &McpServerConfig) -> Result<()> {`

> 以子进程方式连接一个 MCP 服务器。

### 原 L175 · 文档注释
关联代码：`pub async fn connect_if_absent(&self, config: &McpServerConfig) -> Result<()> {`

> 按需连接：已就绪时直接返回，否则按服务器串行化后连接。
> 与 [`Self::connect`] 的区别是不做「先断开再重连」。并发调用同一服务器
> 时只有第一个真正拉起子进程，其余拿到锁后直接返回。

### 原 L183 · 行注释
关联代码：`if self.is_connected(&config.id).await {`

> 拿到串行锁后重新判定：可能已被前一个调用连接好。

### 原 L191 · 文档注释
关联代码：`async fn connect_lock(&self, id: &str) -> Arc<Mutex<()>> {`

> 取得某个服务器的串行锁；同一 id 共享同一把锁。

### 原 L200 · 文档注释
关联代码：`async fn connect_with_guard(`

> 内部连接流程，调用方已持有 `connections` 锁。
> 阶段依次为：清理同 id 旧连接 → 校验运行时 → 构造命令 → 启动子进程
> 并接管 stderr → MCP 握手 → 列出工具 → 注册工具包装器 → 置为
> `Ready` → 启动健康检查。任一步失败都会把状态置为 `Error` 并返回。

### 原 L216 · 行注释
关联代码：`let (shutdown_tx, shutdown_rx) = watch::channel(false);`

> 连接级关闭通道：stderr 采集与健康检查任务各持一个接收端。

### 原 L248 · 行注释
关联代码：`let cmd_display = format!("{} {:?}", config.command, config.args);`

> MCP 握手（initialize + initialized）。

### 原 L261 · 行注释
关联代码：`let mcp_tools: Vec<McpTool> = running.list_all_tools().await.map_err(|e| {`

> 列出服务器暴露的工具。

### 原 L273 · 行注释
关联代码：`let peer = running.peer().clone();`

> 共享统计句柄。

### 原 L318 · 文档注释
关联代码：`async fn validate_runtime(`

> 启动前校验命令所需的运行时（如 node、python）。
> 推断不出运行时则跳过校验；校验失败会把状态置为 `Error`。

### 原 L346 · 文档注释
关联代码：`fn build_command(config: &McpServerConfig) -> Command {`

> 构造子进程命令。
> Windows 下 `.cmd` / `.bat` 不能直接 spawn，需要 `cmd /c` 包装。

### 原 L382 · 文档注释
关联代码：`fn capture_stderr(`

> 把子进程 stderr 收进环形缓冲区并转发到日志。
> 后台任务随 stderr 关闭而结束；缓冲区只保留最近
> [`STDERR_BUFFER_LINES`] 行，供前端诊断使用。

### 原 L406 · 行注释
关联代码：`if changed.is_err() || *shutdown.borrow() {`

> 收到关闭信号或发送端随连接释放而丢弃：直接退出。

### 原 L432 · 文档注释
关联代码：`async fn register_tools(`

> 为服务器列出的每个工具创建包装器并注册到 `ToolRegistry`。
> 被禁用的工具仍会出现在返回的详情里供前端展示，但不会注册成可调用工具。
> `deny` / `confirm_once` 一律注册并由审批闸门向用户确认。同名旧工具会先注销再注册。

### 原 L488 · 行注释
关联代码：`let registered_name = wrapper.registered_name.clone();`

> MCP 工具名带服务器前缀，避免不同服务器的同名工具互相覆盖。

### 原 L513 · 文档注释
关联代码：`fn spawn_health_worker(`

> 启动健康检查协程：连接意外关闭时标记为 `Error`，从 `Degraded`
> 恢复时标记回 `Ready`；连接被移除后协程自行退出。

### 原 L524 · 行注释
关联代码：`tokio::select! {`

> 等待下一个 tick，期间响应关闭信号。

### 原 L535 · 行注释
关联代码：`let snapshot = {`

> 锁内只取连接快照，探测/IO 在释放全局锁后执行。

### 原 L547 · 行注释
关联代码：`break;`

> 连接已被移除（主动断开）。

### 原 L565 · 行注释
关联代码：`break;`

> 已经是 error/stopped 则无需重复更新。

### 原 L574 · 行注释
关联代码：`if matches!(`

> 二次确认仍为 Degraded，避免覆盖并发写入的状态。

### 原 L587 · 文档注释
关联代码：`fn set_status(status: &Arc<StdMutex<ConnectionStatus>>, next: ConnectionStatus) {`

> 覆盖连接状态；互斥锁中毒时取回内部值继续使用。

### 原 L593 · 文档注释
关联代码：`fn status_snapshot(status: &Arc<StdMutex<ConnectionStatus>>) -> ConnectionStatus {`

> 读取当前连接状态的快照。

### 原 L599 · 文档注释
关联代码：`pub async fn disconnect(&self, id: &str) -> Result<()> {`

> 断开一个 MCP 服务器连接。

### 原 L606 · 文档注释
关联代码：`async fn disconnect_inner(&self, id: &str, guard: &mut HashMap<String, ActiveConnection>) {`

> 内部断开流程：置为 `Stopping`、注销工具、关闭 MCP 连接。

### 原 L609 · 行注释
关联代码：`let _ = conn.shutdown.send(true);`

> 先通知后台健康检查/stderr 任务退出，再关闭连接。

### 原 L630 · 文档注释
关联代码：`pub async fn restart(&self, id: &str) -> Result<()> {`

> 重启一个 MCP 服务器（仅执行断开）。
> 完整重启由调用方按「断开 + 连接」两步完成。

### 原 L637 · 文档注释
关联代码：`pub async fn list_connections(&self) -> Vec<ConnectionInfo> {`

> 列出所有连接及其状态。

### 原 L660 · 文档注释
关联代码：`pub async fn get_connection_tools(&self, id: &str) -> Vec<McpToolInfo> {`

> 获取指定连接的详细工具信息。

### 原 L669 · 文档注释
关联代码：`pub async fn get_connection_stats(&self, id: &str) -> Option<ConnectionStats> {`

> 获取指定连接的健康与使用统计。

### 原 L675 · 文档注释
关联代码：`pub async fn get_connection_logs(&self, id: &str) -> Vec<String> {`

> 获取指定连接的 stderr 日志。

### 原 L687 · 文档注释
关联代码：`pub async fn is_connected(&self, id: &str) -> bool {`

> 指定连接是否处于可用状态（`Ready` 或 `Degraded`）。
> 供按需连接使用：已连接的服务器不应重复 `connect`（那会先断开再重连）。

### 原 L697 · 文档注释
关联代码：`pub async fn get_connection_status(&self, id: &str) -> Option<(String, Option<String>)> {`

> 获取指定连接的当前状态字符串与错误细节。

### 原 L709 · 文档注释
关联代码：`fn compute_stats(conn: &ActiveConnection) -> ConnectionStats {`

> 根据共享计数器计算统计信息。

### 原 L743 · 文档注释
关联代码：`pub async fn shutdown_all(&self) {`

> 关闭所有连接。

### 原 L756 · 文档注释
关联代码：`pub async fn connect_all(&self, configs: &[McpServerConfig]) {`

> 按启动策略连接所有配置的服务器。
> 按 `startup.priority` 升序分组（缺省 99），组内按配置的
> `delay_ms` 依次等待后连接，组间等待 [`GROUP_DELAY_MS`]。

### 原 L770 · 行注释
关联代码：`for cfg in cfgs {`

> 先等完组内所有延迟，再依次连接。

### 原 L788 · 文档注释
关联代码：`fn priority_groups(configs: &[McpServerConfig]) -> Vec<(u32, Vec<McpServerConfig>)> {`

> 把需要自动连接的配置按优先级分组，返回按优先级升序的
> `(priority, configs)` 列表。

### 原 L812 · 文档注释
关联代码：`async fn connect_with_retry(&self, cfg: &McpServerConfig) {`

> 连接单个服务器，按启动策略重试；最终失败只记录日志。

### 原 L848 · 文档注释
关联代码：`pub struct McpToolWrapper {`

> 以 MCP peer 为后端的工具包装器。
> 调用通过克隆的 `Peer<RoleClient>` 发回子进程，并顺带累计调用次数、
> 失败次数与延迟样本。

### 原 L853 · 文档注释
关联代码：`registered_name: String,`

> 注册进 `ToolRegistry` 的名字（带服务器前缀，避免覆盖内置工具）。

### 原 L855 · 文档注释
关联代码：`inner_name: String,`

> MCP 服务器上的原始工具名（调用时用它）。

### 原 L892 · 文档注释
关联代码：`fn into_entry(self: &Arc<Self>) -> std::result::Result<ToolEntry, String> {`

> 转成注册表条目：运行时形态是 `DynamicTool`，没有可推导的 footprint。

### 原 L907 · 行注释
关联代码：`let annotations = match self.confirmation {`

> MCP 服务器不提供本项目的风险注解，只能按用户配置映射：
> AutoAllow 视为只读放行；其余模式（含历史 `deny`）一律视为可写、
> 走统一审批闸门向用户确认，不再直接拒绝。

### 原 L926 · 文档注释
关联代码：`async fn call_json(`

> 真正发起 MCP 调用，并保留 `is_error` 语义。

### 原 L935 · 行注释
关联代码：`let arguments = match input {`

> CallToolRequestParams 要求参数是 JSON 对象。

### 原 L956 · 行注释
关联代码：`self.total_calls.fetch_add(1, Ordering::Relaxed);`

> 成功后才计入调用次数与延迟样本。

### 原 L966 · 行注释
关联代码：`let outcome = Self::render_result(&result);`

> MCP content 数组转成 JSON 值，再序列化成文本；`is_error` 落成工具错误。

### 原 L977 · 文档注释
关联代码：`fn render_result(`

> 把 MCP 的调用结果转成工具输出。
> 纯函数，便于在没有真实 MCP 连接的情况下验证 `structured_content` 与
> `is_error` 的语义。

### 原 L1012 · 行注释
关联代码：`if result.is_error.unwrap_or(false) {`

> 服务器声明失败时按工具错误返回，不能把错误文本当成功结果。

### 原 L1068 · 行注释
关联代码：`assert_eq!(value.render(), "\"hello\"");`

> 单个文本结果会先序列化成 JSON 字符串，因此渲染带引号。

## `crates/features/src/mcp/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod config;`

> MCP 服务器接入层。
> `config` 定义持久化到 `config.json` 的服务器配置与运行时状态枚举；
> `manager` 负责子进程生命周期、MCP 握手、工具注册与健康检查。

## `crates/features/src/memory/config.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 记忆配置类型与校验（文件 / 通用 MCP 桥）。

### 原 L9 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]`

> 记忆 provider 类型。

### 原 L13 · 文档注释
关联代码：`#[default]`

> 内置薄文件记忆（默认）。

### 原 L16 · 文档注释
关联代码：`Mcp,`

> 通用 MCP 桥。

### 原 L20 · 文档注释
关联代码：`#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]`

> 顶层记忆配置，持久化在 `AppConfig.memory`。

### 原 L24 · 文档注释
关联代码：`pub provider: MemoryProviderKind,`

> 使用的 provider。

### 原 L26 · 文档注释
关联代码：`pub mcp: Option<McpMemoryConfig>,`

> MCP provider 的映射配置。

### 原 L30 · 文档注释
关联代码：`#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]`

> MCP 桥配置：指向某个已连接 MCP 服务器上的召回 / 写入工具。

### 原 L34 · 文档注释
关联代码：`pub server: String,`

> MCP 服务器名（等于 `McpServerConfig.name`）。

### 原 L36 · 文档注释
关联代码：`pub recall: McpRecallConfig,`

> 召回工具映射。

### 原 L38 · 文档注释
关联代码：`pub remember: McpRememberConfig,`

> 写入工具映射。

### 原 L42 · 文档注释
关联代码：`#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]`

> 召回工具参数映射。

### 原 L46 · 文档注释
关联代码：`pub tool: String,`

> 服务器内工具名（不含服务器前缀）。

### 原 L48 · 文档注释
关联代码：`pub query_arg: String,`

> 查询文本参数名。

### 原 L50 · 文档注释
关联代码：`pub limit_arg: Option<String>,`

> 结果条数参数名；`None` 表示不传。

### 原 L52 · 文档注释
关联代码：`pub extra_args: BTreeMap<String, serde_json::Value>,`

> 额外透传参数。

### 原 L67 · 文档注释
关联代码：`#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]`

> 写入工具参数映射。

### 原 L71 · 文档注释
关联代码：`pub tool: String,`

> 服务器内工具名（不含服务器前缀）。

### 原 L73 · 文档注释
关联代码：`pub content_arg: String,`

> 记忆内容参数名。

### 原 L75 · 文档注释
关联代码：`pub content_shape: ContentShape,`

> 内容参数形状。

### 原 L77 · 文档注释
关联代码：`pub extra_args: BTreeMap<String, serde_json::Value>,`

> 额外透传参数。

### 原 L92 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]`

> 写入内容参数形状。

### 原 L96 · 文档注释
关联代码：`#[default]`

> 纯文本字符串（默认）。

### 原 L99 · 文档注释
关联代码：`Messages,`

> OpenAI 风格消息数组：`[{ role: "user", content }]`。

### 原 L104 · 文档注释
关联代码：`pub fn recall_tool_name(&self) -> String {`

> 召回工具的完整注册名：`{server}__{tool}`。

### 原 L109 · 文档注释
关联代码：`pub fn remember_tool_name(&self) -> String {`

> 写入工具的完整注册名：`{server}__{tool}`。

### 原 L116 · 文档注释
关联代码：`pub fn validate(&self) -> Result<()> {`

> 校验配置；`File` 恒通过，`Mcp` 要求关键字段非空。

## `crates/features/src/memory/file.rs`

### 原 L1 · 模块文档
关联代码：`use std::fs;`

> 内置薄文件记忆 provider：工作区/全局 Markdown 文件。

### 原 L12 · 文档注释
关联代码：`pub const FILE_MEMORY_MAX_CHARS: usize = 4000;`

> 召回注入的最大字符数（保留尾部最新内容）。

### 原 L14 · 文档注释
关联代码：`pub const MEMORY_DIR: &str = "memory";`

> 记忆文件所在子目录名。

### 原 L16 · 文档注释
关联代码：`pub const MEMORY_FILE_NAME: &str = "MEMORY.md";`

> 记忆文件名。

### 原 L19 · 文档注释
关联代码：`pub fn memory_file_path(base: &Path) -> PathBuf {`

> 拼出 `<base>/memory/MEMORY.md`。

### 原 L24 · 文档注释
关联代码：`pub fn read_memory_file(path: &Path) -> Result<String> {`

> 读记忆文件；文件不存在视为空串。

### 原 L33 · 文档注释
关联代码：`pub fn write_memory_file(path: &Path, content: &str) -> Result<()> {`

> 覆盖写记忆文件，自动创建父目录。

### 原 L42 · 文档注释
关联代码：`pub fn append_memory_entry(path: &Path, content: &str) -> Result<()> {`

> 追加一条 Markdown 列表项记忆；多行内容续行缩进两个空格。

### 原 L65 · 文档注释
关联代码：`fn tail_chars(s: &str, max_chars: usize) -> &str {`

> 取字符串末尾至多 `max_chars` 个字符（按字符边界切片，避免中文 panic）。

### 原 L83 · 文档注释
关联代码：`#[derive(Clone, Debug)]`

> 薄文件记忆 provider：全局配置目录 + 可选工作区两个 Markdown 文件。

### 原 L90 · 文档注释
关联代码：`pub fn new(global_config_dir: PathBuf) -> Self {`

> 用全局配置目录构造。

### 原 L95 · 文档注释
关联代码：`pub fn global_path(&self) -> PathBuf {`

> 全局记忆文件路径。

### 原 L100 · 文档注释
关联代码：`pub fn project_path(&self, workspace: &Path) -> PathBuf {`

> 项目级记忆文件路径。

## `crates/features/src/memory/mcp.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 通用 MCP 桥记忆 provider：把已连接 MCP 服务器的工具包装成记忆源。

### 原 L18 · 文档注释
关联代码：`pub fn build_recall_args(cfg: &McpRecallConfig, query: &str, limit: usize) -> Value {`

> 构造召回工具的参数对象：先放 `extra_args`，后写查询与上限（后者覆盖前者）。

### 原 L31 · 文档注释
关联代码：`pub fn build_remember_args(cfg: &McpRememberConfig, content: &str) -> Value {`

> 构造写入工具的参数对象：先放 `extra_args`，再按内容形状写内容参数。

### 原 L47 · 文档注释
关联代码：`pub struct McpMemoryProvider {`

> MCP 桥记忆 provider。

### 原 L55 · 文档注释
关联代码：`pub fn new(`

> 用共享工具注册表、可选按需解析钩子与 MCP 配置构造。

### 原 L68 · 文档注释
关联代码：`async fn resolve_entry(&self, full_name: &str) -> Result<ToolEntry> {`

> 查找工具；查不到时先释放注册表锁再经 `resolver` 按需解析，再查一次。

## `crates/features/src/memory/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod config;`

> 记忆与 MCP 桥。
> 内置 provider 是工作区/全局目录下的薄 Markdown 文件（`memory/MEMORY.md`），
> 也可按配置桥接到某个 MCP 服务器上的召回/写入工具。

### 原 L21 · 文档注释
关联代码：`pub fn wrap_context_prompt(text: &str) -> String {`

> 把召回文本包进 `<remembered_context>` 标签。

## `crates/features/src/memory/provider.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 记忆 provider 统一接口：召回与写入。

### 原 L9 · 文档注释
关联代码：`#[async_trait]`

> 记忆 provider：极薄的两方法接口。

### 原 L12 · 文档注释
关联代码：`async fn recall(`

> 召回与 `query` 相关的记忆文本；无内容时返回 `None`。

### 原 L20 · 文档注释
关联代码：`async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;`

> 写入一条持久记忆。

## `crates/features/src/memory/service.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> 记忆服务：按配置选择 provider 并委托召回与写入。

### 原 L16 · 文档注释
关联代码：`#[derive(Clone)]`

> 记忆服务：持有共享工具注册表与全局配置目录，按每次传入的配置构造 provider。

### 原 L25 · 文档注释
关联代码：`pub fn new(`

> 用共享工具注册表、全局配置目录与可选按需解析钩子构造。

### 原 L38 · 文档注释
关联代码：`pub fn global_config_dir(&self) -> &Path {`

> 全局配置目录（全局记忆文件位于其下 `memory/MEMORY.md`）。

### 原 L43 · 文档注释
关联代码：`pub fn provider(&self, cfg: &MemoryConfig) -> Result<Box<dyn MemoryProvider>> {`

> 按配置构造对应 provider。

### 原 L63 · 文档注释
关联代码：`pub async fn recall(`

> 委托 provider 召回记忆文本（原始文本，不包标签）。

### 原 L75 · 文档注释
关联代码：`pub async fn remember(`

> 委托 provider 写入一条记忆。

## `crates/features/src/overview/facts.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> L1 事实扫描：代码库索引、目录树与关键文档清单。

### 原 L14 · 文档注释
关联代码：`const MAX_DOCS: usize = 100;`

> 关键文档清单上限。

### 原 L16 · 文档注释
关联代码：`const MAX_DOC_EXCERPT_CHARS: usize = 4000;`

> 单篇文档摘录字符上限。

### 原 L18 · 文档注释
关联代码：`const MAX_TOTAL_EXCERPT_CHARS: usize = 24000;`

> 全部文档摘录总字符上限。

### 原 L21 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 项目 L1 事实。

### 原 L26 · 文档注释
关联代码：`pub docs: Vec<String>,`

> 关键文档相对路径，最多 100 条，排序。

### 原 L30 · 文档注释
关联代码：`pub fn collect(root: &Path, max_depth: usize) -> Result<Facts, AppError> {`

> 实时扫描 root：代码库索引 + 目录树 + 关键文档清单。

### 原 L94 · 文档注释
关联代码：`pub fn read_docs_excerpt(root: &Path, docs: &[String]) -> String {`

> 读取关键文档开头（每个最多 4000 字符，总上限 24000 字符），供 L2 生成。

## `crates/features/src/overview/fingerprint.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 项目概况指纹：路径清单、清单/锁文件、关键文档三类内容的稳定摘要。

### 原 L12 · 文档注释
关联代码：`pub const MANIFEST_NAMES: &[&str] = &[`

> 需要记录内容摘要的清单 / 锁文件名。

### 原 L30 · 文档注释
关联代码：`const MAX_DOC_HASH_BYTES: u64 = 512 * 1024;`

> 超过该大小的 docs 文件退化为 `size:mtime` 摘要，避免整文件读取。

### 原 L33 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]`

> 单个文件的内容摘要。

### 原 L36 · 文档注释
关联代码：`pub path: String,`

> 相对 root 的正斜杠路径。

### 原 L38 · 文档注释
关联代码：`pub sha256: String,`

> 小写 hex；超大文件为 `size:<n>:mtime:<secs>`。

### 原 L42 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]`

> 一份完整指纹。

### 原 L45 · 文档注释
关联代码：`pub paths: String,`

> 排序后全部相对路径（不含忽略目录）拼接的 sha256。

### 原 L47 · 文档注释
关联代码：`pub manifests: Vec<FileDigest>,`

> 递归匹配到的清单 / 锁文件。

### 原 L49 · 文档注释
关联代码：`pub docs: Vec<FileDigest>,`

> 根 AGENTS.md / README* / docs/** 下的文本文件。

### 原 L54 · 文档注释
关联代码：`pub fn overall(&self) -> String {`

> 整份指纹的稳定摘要，用于 `last_failed_fingerprint` 与变更比较。

### 原 L77 · 文档注释
关联代码：`pub fn diff_summary(&self, previous: &Self) -> Vec<String> {`

> 与旧指纹相比的人类可读变化信号。

### 原 L113 · 文档注释
关联代码：`pub(crate) fn sha256_hex(bytes: &[u8]) -> String {`

> 计算 sha256 的小写 hex 摘要。

### 原 L137 · 文档注释
关联代码：`fn walk_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), AppError> {`

> 递归收集 `(相对路径, 绝对路径)`，跳过忽略目录与符号链接。

### 原 L160 · 文档注释
关联代码：`pub(crate) fn is_key_doc(rel: &str) -> bool {`

> 是否属于关键文档：根 AGENTS.md / README*，或 `docs/**`。

### 原 L184 · 文档注释
关联代码：`pub fn compute(root: &Path) -> Result<Fingerprints, AppError> {`

> 递归扫描 root 计算指纹；不依赖 mtime（仅超大 docs 文件退化使用）。

## `crates/features/src/overview/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod facts;`

> 项目概况：分层事实（L1）、指纹判脏、快照存储与提示词组装。
> 纯逻辑全部放在本模块，由上层 `api` 服务组合审批与模型调用。

## `crates/features/src/overview/prompt.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 项目概况提示词组装与分节解析。

### 原 L9 · 文档注释
关联代码：`pub fn parse_sections(markdown: &str) -> BTreeMap<String, String> {`

> 按固定 `## <section>` 标题切分；未知标题忽略，缺失节补空串。

### 原 L48 · 文档注释
关联代码：`pub fn build_initial_user_prompt(facts: &Facts, docs_excerpt: &str) -> String {`

> 首次生成 user prompt：L1 事实 JSON + 关键文档摘录。

### 原 L57 · 文档注释
关联代码：`pub fn build_update_user_prompt(`

> 增量修订 user prompt：新 L1 事实 + 旧 L2 分节 + 变更信号 + 文档摘录。

### 原 L76 · 文档注释
关联代码：`pub fn inputs_digest(facts: &Facts, docs_excerpt: &str) -> String {`

> 输入摘要：facts JSON + docs_excerpt 的 sha256（写 inputs_digest）。

## `crates/features/src/overview/store.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 项目概况快照存储：按 `<data_dir>/project-overviews/<root hash>.json`
> 分文件，内部再按分支分区，写入采用临时文件 + rename 原子替换。

### 原 L12 · 文档注释
关联代码：`pub const SECTION_NAMES: [&str; 5] = [`

> 固定的 5 个语义分节名。

### 原 L21 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, Default)]`

> 单个分支的概况快照。

### 原 L24 · 文档注释
关联代码：`pub schema_version: u32,`

> 快照结构版本，固定 1。

### 原 L26 · 文档注释
关联代码：`pub generated_at: String,`

> 生成时间（RFC3339）。

### 原 L28 · 文档注释
关联代码：`pub trigger: String,`

> `initial` | `refresh` | `promoted`。

### 原 L33 · 文档注释
关联代码：`pub inputs_digest: String,`

> L1 事实与文档摘录的输入摘要。

### 原 L35 · 文档注释
关联代码：`pub sections: BTreeMap<String, String>,`

> 5 个固定节。

### 原 L49 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, Default)]`

> 一个工作区根的按分支快照集合。

### 原 L54 · 文档注释
关联代码：`pub branches: BTreeMap<String, OverviewProfile>,`

> key 为分支名或 `"*"`。

### 原 L58 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 项目概况快照存储。

### 原 L65 · 文档注释
关联代码：`pub fn new(data_dir: &Path) -> Self {`

> 根目录为 `<data_dir>/project-overviews`；按需创建。

### 原 L78 · 文档注释
关联代码：`pub fn load(&self, root: &Path) -> Result<BranchProfiles, AppError> {`

> 读取某个工作区根的全部分支快照；文件不存在返回空集合。

### 原 L89 · 文档注释
关联代码：`pub fn save(&self, root: &Path, profiles: &BranchProfiles) -> Result<(), AppError> {`

> 原子写入整份分支快照集合。

### 原 L106 · 文档注释
关联代码：`pub fn get(&self, root: &Path, branch: &str) -> Result<Option<OverviewProfile>, AppError> {`

> 读取某个分支的快照。

### 原 L112 · 文档注释
关联代码：`pub fn put(`

> 读-改-写整份文件（由调用方串行化）。

### 原 L128 · 文档注释
关联代码：`pub fn on_merge(`

> 合并成功后调用：会话快照指纹与当前树一致时把 `from_branch` 提升为
> `to_branch` 并删除源条目；不一致或不存在时把目标标 stale 并写入变更信号。

### 原 L165 · 文档注释
关联代码：`fn normalize_root(root: &Path) -> String {`

> 规范化 root 为绝对、正斜杠、无尾部斜杠的路径字符串。

## `crates/features/src/persona/mod.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> Persona（人格）管理。
> Persona 是一组可复用的角色设定：系统提示词、温度、回复风格与偏好模型。
> 本模块只负责数据库 CRUD 与「为某条消息挑选 persona」的解析逻辑，不直接
> 调用 LLM；向量检索与记忆注入由调用方组装。

### 原 L19 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 返回给前端的轻量 persona 信息。

### 原 L57 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 创建 persona 的入参；除 `name` 与 `system_prompt` 外都可缺省。

### 原 L72 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 更新 persona 的入参；`None` 表示该字段保持不变。

### 原 L87 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> persona 解析结果，说明本次会话的 persona 是如何选出来的。

### 原 L90 · 文档注释
关联代码：`Manual(PersonaInfo),`

> 用户显式指定

### 原 L92 · 文档注释
关联代码：`Auto(PersonaInfo),`

> 系统自动识别（或沿用当前活跃 persona）

### 原 L94 · 文档注释
关联代码：`Default(PersonaInfo),`

> 使用默认 persona

### 原 L96 · 文档注释
关联代码：`None,`

> 没有匹配到任何 persona

### 原 L100 · 文档注释
关联代码：`pub struct PersonaManager {`

> Persona 的数据库访问层。
> 所有方法都会短暂持有数据库互斥锁；解析流程（[`PersonaManager::resolve`]）
> 内部会多次加锁，因此不要在调用方已持有锁时再调用。

### 原 L109 · 文档注释
关联代码：`pub fn new(db: Arc<Mutex<Database>>) -> Self {`

> 用共享数据库句柄构造管理器。

### 原 L114 · 文档注释
关联代码：`pub async fn seed_defaults(&self) -> Result<usize> {`

> 首次启动时写入内置 persona；已有任何 persona 时直接返回 0。

### 原 L135 · 行注释
关联代码：`pub async fn create(&self, params: CreatePersonaParams) -> Result<PersonaInfo> {`

> ── 增删改查 ──

### 原 L137 · 文档注释
关联代码：`pub async fn create(&self, params: CreatePersonaParams) -> Result<PersonaInfo> {`

> 创建 persona。
> 校验名称与系统提示词非空、`response_style` 属于
> `{concise, verbose, academic}`；温度会被夹到 `[0.0, 2.0]`。
> 指定 `is_default` 时会先清除其他默认标记。

### 原 L194 · 文档注释
关联代码：`pub async fn list(&self) -> Result<Vec<PersonaInfo>> {`

> 列出全部 persona。

### 原 L201 · 文档注释
关联代码：`pub async fn get(&self, id: &str) -> Result<PersonaInfo> {`

> 按 id 获取 persona，不存在时返回 `NotFound`。

### 原 L210 · 文档注释
关联代码：`pub async fn get_by_name(&self, name: &str) -> Result<Option<PersonaInfo>> {`

> 按名称获取 persona；重名时返回数据库找到的第一个。

### 原 L217 · 文档注释
关联代码：`pub async fn get_default(&self) -> Result<Option<PersonaInfo>> {`

> 获取当前默认 persona。

### 原 L224 · 文档注释
关联代码：`pub async fn update(&self, id: &str, params: UpdatePersonaParams) -> Result<PersonaInfo> {`

> 更新 persona，只覆盖入参中给出值的字段。
> 与 [`PersonaManager::create`] 相同的校验规则；设置 `is_default`
> 为 true 时会先清除其他默认标记。

### 原 L290 · 文档注释
关联代码：`pub async fn delete(&self, id: &str) -> Result<()> {`

> 删除 persona；不存在时返回 `NotFound`。

### 原 L300 · 行注释
关联代码：`pub async fn bind_project(`

> ── 项目绑定 ──

### 原 L302 · 文档注释
关联代码：`pub async fn bind_project(`

> 把 persona 绑定到项目路径；`auto_select` 表示进入该项目时自动选用。

### 原 L314 · 文档注释
关联代码：`pub async fn unbind_project(&self, persona_id: &str, project_path: &str) -> Result<()> {`

> 解除 persona 与项目的绑定。

### 原 L321 · 行注释
关联代码：`pub fn extract_persona_from_message(msg: &str) -> Option<String> {`

> ── 解析（persona 选择） ──

### 原 L323 · 文档注释
关联代码：`pub fn extract_persona_from_message(msg: &str) -> Option<String> {`

> 尝试从用户消息开头提取 persona 名称。
> 支持：`Alex, xxx`、`Alex: xxx`、`/persona Alex`、`Alex：xxx`。

### 原 L327 · 行注释
关联代码：`if let Some(rest) = msg.strip_prefix("/persona ") {`

> 显式指令：/persona <name>

### 原 L334 · 行注释
关联代码：`for sep in [", ", ": ", "\u{ff0c}", "\u{ff1a}"] {`

> 形式："Name, ..." / "Name: ..." / "Name，..."

### 原 L352 · 文档注释
关联代码：`pub async fn detect_for_project(&self, project_path: &str) -> Result<Option<PersonaInfo>> {`

> 根据项目路径与文件/语言特征尝试自动识别最合适的 persona。
> 先看显式项目绑定，再按名称/标题里的关键词打分；只有唯一最高分或
> 领先第二名至少 3 分时才返回结果，避免模棱两可的选择。

### 原 L359 · 行注释
关联代码：`let bound = db.get_personas_for_project(project_path)?;`

> 1. 显式项目绑定

### 原 L365 · 行注释
关联代码：`let all = db.list_personas()?;`

> 2. 按名称/标题与项目上下文关键词打分

### 原 L414 · 文档注释
关联代码：`pub async fn resolve(`

> 解析本次应使用的 persona。
> 优先级：消息里的手动指定 → 消息前缀匹配 → 当前活跃 persona →
> 项目识别 → 默认 persona → 无。

### 原 L424 · 行注释
关联代码：`if let Some(name) = Self::extract_persona_from_message(message) {`

> 1. 消息前缀里的显式名称

### 原 L431 · 行注释
关联代码：`let trimmed = message.trim();`

> 1b. 无分隔符的前缀匹配（例如中文「张三介绍一下...」），
>     取消息开头能匹配到的最长 persona 名称。

### 原 L451 · 行注释
关联代码：`if let Some(active_id) = active_persona_id {`

> 2. 沿用会话当前的 persona

### 原 L458 · 行注释
关联代码：`if let Some(path) = project_path {`

> 3. 按项目识别

### 原 L465 · 行注释
关联代码：`if let Ok(Some(p)) = self.get_default().await {`

> 4. 回退到默认 persona

## `crates/features/src/persona/seeds.rs`

### 原 L5 · 文档注释
关联代码：`pub fn default_personas() -> Vec<PersonaRecord> {`

> 首次启动时写入的内置默认 persona。
> 系统提示词属于用户可见数据，统一使用简体中文。

### 原 L16 · 行注释
关联代码：`emoji: "\u{1f9d1}\u{200d}\u{1f4bb}".to_string(),`

> 表情符号：🧑‍💻

### 原 L39 · 行注释
关联代码：`emoji: "\u{1f3db}".to_string(),`

> 表情符号：🏛

### 原 L62 · 行注释
关联代码：`emoji: "\u{1f50d}".to_string(),`

> 表情符号：🔍

## `crates/features/src/prompts/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod watch;`

> 提示词覆盖目录（全局 / 项目）的发现与热加载。

## `crates/features/src/prompts/watch.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::PathBuf;`

> 提示词目录热加载：监听全局与项目的 `prompts/`，变化后重载并回调新快照。

### 原 L10 · 文档注释
关联代码：`pub fn spawn_prompts_watcher(`

> 监听 `<global_root>/prompts` 与 `<project_root>/prompts`；回调收到新快照。
> 返回的关闭句柄在 `Drop` 或调用 [`WatcherHandle::stop`] 时通知后台线程退出；
> 事件先防抖再重载，避免编辑器一次保存触发多次重建；目录尚不存在时先监听
> 最近的已存在祖先，等目录创建后再补挂递归监听。

## `crates/features/src/session/lifecycle/archiver.rs`

### 原 L4 · 文档注释
关联代码：`pub async fn run_archive_check(lifecycle: &LifecycleManager) -> Result<()> {`

> 启动时执行归档检查：把超过配置不活跃天数的会话标记为已归档。

## `crates/features/src/session/lifecycle/compactor.rs`

### 原 L6 · 文档注释
关联代码：`fn message_text(msg: &ApiMessage) -> String {`

> 从消息中提取纯文本，用于估算 token。

### 原 L30 · 文档注释
关联代码：`pub fn compress_context(`

> 在 token 预算内压缩上下文：系统消息始终保留，会话消息从最新往旧收集，
> 超限后丢弃更早的部分。
> 返回的消息保持原有顺序。当前实现不读取已有摘要，`_db` / `_session_id`
> 预留给后续「用摘要替换旧消息」的版本。

### 原 L45 · 行注释
关联代码：`let system_msgs: Vec<ApiMessage> = messages`

> 把系统消息和会话消息分开

### 原 L62 · 行注释
关联代码：`if total_tokens > max_tokens {`

> 仅系统消息就超限时直接截断（理论上少见，但保证不越界）

### 原 L69 · 行注释
关联代码：`for msg in conv_msgs.into_iter().rev() {`

> 从最新到最旧遍历，累积到 token 上限为止

### 原 L73 · 行注释
关联代码：`break;`

> 超限：丢弃剩余更早的消息

## `crates/features/src/session/lifecycle/config.rs`

### 原 L3 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 会话生命周期相关配置，整体以 JSON 存进 `settings` 表。

### 原 L6 · 文档注释
关联代码：`pub auto_title_enabled: bool,`

> 是否在首轮对话后自动生成标题

### 原 L8 · 文档注释
关联代码：`pub title_model: Option<String>,`

> 生成标题使用的模型；`None` 表示沿用会话模型

### 原 L10 · 文档注释
关联代码：`pub auto_summarize_enabled: bool,`

> 是否自动生成对话摘要

### 原 L12 · 文档注释
关联代码：`pub summarize_chunk_size: usize,`

> 每次摘要覆盖的消息条数

### 原 L14 · 文档注释
关联代码：`pub summarize_model: Option<String>,`

> 生成摘要使用的模型；`None` 表示沿用会话模型

### 原 L16 · 文档注释
关联代码：`pub auto_archive_enabled: bool,`

> 是否自动归档长期不活跃的会话

### 原 L18 · 文档注释
关联代码：`pub archive_after_days: u32,`

> 超过多少天未活动后归档

## `crates/features/src/session/lifecycle/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod archiver;`

> 会话生命周期管理。
> 汇总自动命名、自动摘要、上下文压缩与归档四项后台能力，共享同一份
> [`LifecycleConfig`]（持久化在 `settings` 表）与数据库/Provider 句柄。

### 原 L18 · 文档注释
关联代码：`#[derive(Clone)]`

> 会话生命周期管理器，向各子模块提供共享依赖。

### 原 L27 · 文档注释
关联代码：`pub fn new(db: Arc<Mutex<Database>>, providers: Arc<Mutex<ProviderRegistry>>) -> Self {`

> 用共享句柄构造管理器，配置先取默认值，启动后调用
> [`LifecycleManager::load_config`] 覆盖。

### 原 L37 · 文档注释
关联代码：`pub async fn load_config(&self) {`

> 从 `settings` 表加载配置；缺失或解析失败时保留默认值。

### 原 L47 · 文档注释
关联代码：`pub async fn save_config(&self) -> agent_core::error::Result<()> {`

> 把当前配置序列化写入 `settings` 表。

## `crates/features/src/session/lifecycle/summarizer.rs`

### 原 L8 · 文档注释
关联代码：`pub async fn maybe_generate_summary(`

> 为上次摘要之后的新消息生成一段摘要。
> 在 `send_message_stream` 结束后异步调用；消息不足一个 chunk 且会话
> 尚未变长时直接跳过。

### 原 L30 · 行注释
关联代码：`let last_summarized = db.get_latest_summary_end_id(session_id)?;`

> 找到上一次摘要结束的位置

### 原 L34 · 行注释
关联代码：`let start_idx = last_summarized`

> 统计尚未摘要的 user + assistant 消息

### 原 L46 · 行注释
关联代码：`return Ok(());`

> 新消息不够一个 chunk，且会话本身还不长

### 原 L50 · 行注释
关联代码：`let to_summarize = if unsummarized.len() <= chunk_size {`

> 最多取 chunk_size 条未摘要消息

### 原 L52 · 行注释
关联代码：`if messages.len() >= 50 {`

> 会话足够长时总是生成摘要

### 原 L69 · 行注释
关联代码：`let conversation_text: String = to_summarize`

> 拼接待摘要的对话文本

## `crates/features/src/session/lifecycle/titler.rs`

### 原 L4 · 文档注释
关联代码：`pub async fn maybe_generate_title(`

> 满足以下条件时为会话生成标题：
> 1. `title_source != 'manual'`
> 2. 会话至少 2 条消息
> 3. 尚未生成过自动标题

### 原 L17 · 行注释
关联代码：`let actual_model = cfg`

> 使用配置的标题模型，否则沿用会话模型

### 原 L26 · 行注释
关联代码：`let sess = db`

> 仅当 title_source == 'manual'（默认值）时才生成

### 原 L31 · 行注释
关联代码：`if sess.title_source != "manual" {`

> 已自动生成或手动设置过则跳过

### 原 L38 · 行注释
关联代码：`return Ok(());`

> 至少需要一轮 user + assistant

### 原 L41 · 行注释
关联代码：`let title_is_default = sess.title == "新对话" || sess.title.is_empty();`

> 只在标题仍是默认占位时生成

### 原 L47 · 行注释
关联代码：`let first_user = messages.iter().find(|m| m.role == "user");`

> 取第一条用户消息与第一条助手回复作为上下文

## `crates/features/src/skills/agents.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::OnceLock;`

> `skills` CLI 支持的 agent 静态注册表。
> 表格与 CLI 的 supported-agents 文档保持一致
> （<https://github.com/vercel-labs/skills/blob/main/docs/agents.md>），
> 使安装对话框与 `--agent` 参数对 id、显示名和安装路径的认知一致。静态
> 表意味着运行时不需要网络；长尾 agent 由调用方以自由文本 id 补充。

### 原 L12 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> `skills` CLI 可以安装到的 agent。

### 原 L15 · 文档注释
关联代码：`pub id: String,`

> CLI `--agent` 参数接受的值。

### 原 L17 · 文档注释
关联代码：`pub name: String,`

> 界面显示名称。

### 原 L19 · 文档注释
关联代码：`pub project_path: String,`

> 项目级安装路径，相对工作区根目录。

### 原 L21 · 文档注释
关联代码：`pub global_path: Option<String>,`

> 用户级安装路径，相对用户主目录。

### 原 L25 · 文档注释
关联代码：`pub fn all() -> &'static [AgentOption] {`

> 全部支持的 agent，顺序与 CLI 文档一致。

### 原 L32 · 文档注释
关联代码：`fn build_table() -> Vec<AgentOption> {`

> 构建注册表。每行是 `(id, 显示名, 项目路径, 全局路径)`。

## `crates/features/src/skills/args.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::PathBuf;`

> CLI 参数拼装与作用域/路径校验。

### 原 L10 · 文档注释
关联代码：`pub fn build_list_args(scope: &str) -> Vec<String> {`

> 列表调用使用的 `--json` 参数。未知作用域回退为项目形式；调用方应先执行
> [`normalize_scope`]。

### 原 L19 · 文档注释
关联代码：`pub fn build_add_args(req: &InstallRequest) -> Result<Vec<String>> {`

> 按 CLI 要求的顺序构造 `add` 参数。

### 原 L33 · 行注释
关联代码：`for skill in &req.skills {`

> 技能名与 agent 名会成为 argv 项，因此 `-g` 这类类参数值或空字符串
> 绝不能传到 CLI。

### 原 L61 · 行注释
关联代码：`args.push("*".to_string());`

> CLI 会把 `*` 展开为来源里的全部技能。

### 原 L79 · 文档注释
关联代码：`pub fn build_remove_args(name: &str, scope: &str) -> Result<Vec<String>> {`

> 构造 `remove` 参数。不带 `-a`：删除会解除技能与所有 agent 的关联。

### 原 L100 · 文档注释
关联代码：`pub fn build_check_args(scope: &str) -> Result<Vec<String>> {`

> 构造 `check` 参数。
> 项目作用域显式传 `-p`：不传时 CLI 会自动探测作用域，并在项目没有技能
> 时静默回退到全局技能。

### 原 L114 · 文档注释
关联代码：`pub fn build_update_args(scope: &str) -> Result<Vec<String>> {`

> 构造 `update` 参数。项目作用域传 `-p`，原因同 [`build_check_args`]。

### 原 L125 · 文档注释
关联代码：`pub fn normalize_scope(scope: &str) -> Result<&str> {`

> 只接受界面暴露的两个作用域。

### 原 L136 · 文档注释
关联代码：`pub(super) fn project_workdir(scope: &str, project_path: Option<&str>) -> Result<Option<PathBuf>> {`

> 列表调用的工作目录；项目作用域必须是真实目录。

### 原 L155 · 文档注释
关联代码：`pub(super) fn is_valid_name(name: &str) -> bool {`

> 拒绝空、类参数、含引号与控制字符的技能/agent 名称。
> 拒绝引号的原因与 [`cli::is_valid_source`] 相同：`\"` 不是 cmd.exe 的
> 转义，因此含 `"` 且带 `&`/`|` 的名称可能在 Windows `cmd.exe /c` 路径上
> 突破引号。

## `crates/features/src/skills/cli.rs`

### 原 L1 · 模块文档
关联代码：`use std::ffi::OsString;`

> 官方 `skills` CLI（skills.sh）的薄封装。
> 所有调用都由参数数组构造——CLI 从不通过 shell 字符串执行。子进程会关闭
> 颜色与遥测，Windows 下不弹出控制台窗口。

### 原 L16 · 文档注释
关联代码：`pub const SKILLS_CLI_VERSION: &str = "1.7.6";`

> 固定的 CLI 版本——本模块针对该版本构建。

### 原 L18 · 文档注释
关联代码：`pub const MIN_NODE_VERSION: (u64, u64, u64) = (22, 20, 0);`

> CLI 要求的最低 Node.js 版本。

### 原 L20 · 文档注释
关联代码：`const PROBE_TIMEOUT: Duration = Duration::from_secs(8);`

> 探测超时：只做本地检查，绝不下载。

### 原 L22 · 文档注释
关联代码：`#[cfg(windows)]`

> `CREATE_NO_WINDOW` —— 避免 CLI shim 闪出控制台窗口。

### 原 L26 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 本地环境探测结果（显示在技能页面）。

### 原 L36 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 解析出的 CLI 调用方式：直接 `skills` 或 `npx skills@x`。

### 原 L44 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一次 CLI 调用的捕获结果。

### 原 L73 · 文档注释
关联代码：`pub fn resolve_command() -> CliCommand {`

> 解析 CLI 命令，首个命中者胜出：
> 1. PATH 上的 `skills`；2. PATH 上的 `npx`；3. fnm 默认别名目录；
> 4. 裸 `npx`（后续 spawn 失败时由 `probe` 报告）。

### 原 L98 · 行注释
关联代码：`npx_command(PathBuf::from(if cfg!(windows) { "npx.cmd" } else { "npx" }))`

> 最后手段：交给进程启动器通过 PATH 解析 `npx`。

### 原 L102 · 文档注释
关联代码：`pub fn spawn_parts(command: &CliCommand) -> (String, Vec<String>) {`

> 把解析出的命令翻译成具体的 `(program, argv)` 对。
> Windows 的 `.cmd` / `.bat` shim 不能直接 spawn，因此包一层
> `cmd.exe /c`。shim 路径会加引号，使 `cmd.exe` 即使遇到含空格的路径
> （`C:\Program Files\nodejs\npx.cmd`）也只看到一个 token。

### 原 L127 · 文档注释
关联代码：`pub async fn run(`

> 以给定参数运行 CLI。
> `cwd` 用于项目级操作；全局操作传 `None`。子进程的 PATH 会前置 Node
> 安装目录，使 `.cmd` shim 在 GUI 进程 PATH 里没有 Node 时也能找到
> `node`。

### 原 L153 · 文档注释
关联代码：`pub async fn probe(command: &CliCommand) -> CliStatus {`

> 探测本地环境，不下载任何内容。
> 检查 `node --version` 与 `<cli> --version`；失败不会返回错误，而是把可
> 操作的提示写进 [`CliStatus::error`]。

### 原 L167 · 行注释
关联代码：`let node_program = node_program(node_dir.as_deref());`

> ── Node.js 环境 ──

### 原 L195 · 行注释
关联代码：`if !is_direct_skills(command) {`

> npx 形式固定使用 `skills@1.7.6`，在这里运行会在冷缓存时访问网络。
> 只要 Node 可用即可判定为可用；版本由固定版本的调用本身验证。

### 原 L202 · 行注释
关联代码：`let (program, mut cli_args) = spawn_parts(command);`

> ── skills CLI（仅直接二进制） ──

### 原 L257 · 文档注释
关联代码：`pub fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {`

> 把 `1.7.6`、`v1.7.6` 或 `v22.20.0` 解析成可比较的元组。

### 原 L276 · 文档注释
关联代码：`pub fn is_valid_source(source: &str) -> bool {`

> 在来源进入 CLI 前拒绝空、类参数、含引号与控制字符的值。
> 字面量 `"` 被拒绝，因为 `\"` 不是 cmd.exe 的转义：在 Windows 的
> `cmd.exe /c` 路径上，引号后跟 `&`/`|` 可能突破参数引号。`&`、`?`、`=`
> 对 URL 仍保持有效。

### 原 L289 · 行注释
关联代码：`!trimmed.starts_with('-')`

> 开头的 `-` 会被 CLI 当作参数。

### 原 L293 · 行注释
关联代码：`async fn execute(`

> ── 内部实现 ──

### 原 L327 · 行注释
关联代码：`cmd.creation_flags(CREATE_NO_WINDOW);`

> Windows 上由 `tokio::process::Command` 自身提供。

### 原 L350 · 文档注释
关联代码：`fn append_args(cmd: &mut Command, program: &str, args: &[String]) {`

> 把 `args` 传给子进程，并对 `cmd.exe /c` 包装做特殊处理。
> `spawn_parts` 已给 shim 路径加引号；[`build_cmd_line`] 会给其余每个 token
> 加引号并用 `raw_arg` 追加，使 `cmd.exe` 永远看不到来自用户来源或技能名的
> 未加引号 `&`、`|`、`^`、`<`、`>`。用 raw 追加还能让引号保持字面量，而
> 不会被 Windows argv 构造器转义成 `\"`（cmd.exe 无法理解）。

### 原 L372 · 文档注释
关联代码：`#[cfg(windows)]`

> 组装 `cmd.exe` 命令行，每个 token 都加双引号。
> `tokens[0]` 是 [`spawn_parts`] 已加过引号的 shim 路径；先去掉这层引号，
> 避免结果出现双重引号。内嵌引号按 cmd 风格转义为 `\"`。整行再包一层
> 引号：`cmd /c` 解析前会剥掉最外层，剩下的带引号 token 因而保持完整。

### 原 L398 · 文档注释
关联代码：`fn is_direct_skills(command: &CliCommand) -> bool {`

> 解析出的程序是 `skills` 二进制而非 npx shim 时返回 true。

### 原 L429 · 文档注释
关联代码：`fn fnm_default_dir() -> Option<PathBuf> {`

> fnm 稳定的 "default" 别名目录，存放 Node shim。

### 原 L459 · 文档注释
关联代码：`fn node_dir_for(command: &CliCommand) -> Option<PathBuf> {`

> 必须出现在子进程 PATH 上的目录（也用于定位 `node`）。

### 原 L588 · 行注释
关联代码：`assert!(line.starts_with("\"\""), "line: {line}");`

> cmd /c 会剥掉最外层引号，使完整带引号的命令行保持原样。

## `crates/features/src/skills/files.rs`

### 原 L1 · 模块文档
关联代码：`use std::io::Read;`

> 技能文件读取：定位目标技能并受限读取 `SKILL.md`。

### 原 L10 · 文档注释
关联代码：`pub(super) const MAX_CONTENT_BYTES: u64 = 256 * 1024;`

> 单次 `SKILL.md` 读取上限：256 KiB。

### 原 L13 · 文档注释
关联代码：`pub(super) fn find_target<'a>(`

> 同时按名称与作用域查找已安装技能。
> CLI 可能在两个作用域里报告同名技能，只按名称匹配会返回先出现的那一行。
> 请求的作用域才是权威。

### 原 L27 · 文档注释
关联代码：`pub(super) fn read_content_file(path: &Path) -> Result<String> {`

> 读取技能的 `SKILL.md`，超过 256 KiB 时截断。
> `path` 可以是技能目录或文件本身。文件缺失或不可读时返回
> [`AppError::NotFound`]。

## `crates/features/src/skills/frontmatter.rs`

### 原 L1 · 模块文档
关联代码：`use serde_yaml::Value;`

> 带 YAML frontmatter 的 `SKILL.md` 解析器。
> 技能 markdown 文件可以以 `---` 围起来的 YAML 块开头，携带 name、
> description、version、author、tags 等元数据；闭合围栏之后的内容是
> markdown 正文。

### 原 L9 · 文档注释
关联代码：`#[derive(Debug, Clone, Default)]`

> `SKILL.md` 文件的解析结果。

### 原 L17 · 文档注释
关联代码：`pub body: String,`

> markdown 正文，已去掉开头的空行。

### 原 L21 · 文档注释
关联代码：`pub fn parse(content: &str) -> SkillMd {`

> 解析一个 `SKILL.md` 文档。
> 永不 panic：frontmatter 缺失或格式错误时所有元数据为 `None`，
> `body` 回退为原始内容。

### 原 L26 · 行注释
关联代码：`let source = content.strip_prefix('\u{feff}').unwrap_or(content);`

> 去掉一个开头的 UTF-8 BOM，部分编辑器会写入它并遮住起始围栏。
> 各回退分支仍返回未经修改的原始内容。

### 原 L30 · 行注释
关联代码：`let normalized = source.replace("\r\n", "\n").replace('\r', "\n");`

> 归一化换行符，使 LF 与 CRLF 文档的围栏识别行为一致。

### 原 L34 · 行注释
关联代码：`Some("") => return fallback(content),`

> 只有围栏字符、没有正文的文档。

### 原 L36 · 行注释
关联代码：`Some(rest) if rest.starts_with('\n') => &rest[1..],`

> 起始围栏必须是独立一行，例如不能是 `----`。

### 原 L41 · 行注释
关联代码：`let mut offset = 0usize;`

> 定位闭合的 `---` 行。

### 原 L56 · 行注释
关联代码：`_ => return fallback(content),`

> frontmatter 未闭合：把整篇文档当作正文。

### 原 L70 · 行注释
关联代码：`Err(_) => return fallback(content),`

> YAML 格式错误：无元数据，保留原始文档作为正文。

### 原 L83 · 行注释
关联代码：`md.version = lookup(map, "version").and_then(string_only);`

> version 必须保持文本形式：经过数字往返时 YAML 会把 `1.10`
> 重写成 `1.1`。

### 原 L104 · 文档注释
关联代码：`fn scalar_to_string(value: &Value) -> Option<String> {`

> 把 YAML 标量转成字符串；结构化值忽略。

### 原 L114 · 文档注释
关联代码：`fn string_only(value: &Value) -> Option<String> {`

> 只接受文本标量。用于数字强制转换会丢失信息的位置。

### 原 L131 · 文档注释
关联代码：`fn tags_to_vec(value: &Value) -> Option<Vec<String>> {`

> 同时接受 YAML 序列与逗号分隔字符串两种 tags 写法。

## `crates/features/src/skills/legacy.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> 旧版内置管理器遗留技能的检测与导入。
> 旧管理器把技能存成 `<data_dir>/agent/skills` 与 `~/.agent/skills` 下的
> 一级目录，格式是 `skill.yaml`（旧格式）或 `SKILL.md`（CLI 期望的 Agent
> Skills 格式）。只有含 `SKILL.md` 的目录能交给 `skills add`；其余会被
> 报告出来，让界面解释跳过原因。
> 导入不会删除源目录：CLI 会链接技能（或配合 `--copy` 复制），旧目录保持
> 原样。

### 原 L18 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 在旧根目录下发现的一个技能目录。

### 原 L21 · 文档注释
关联代码：`pub name: String,`

> 目录名，CLI 会把它当作技能名。

### 原 L24 · 文档注释
关联代码：`pub importable: bool,`

> 目录含 `SKILL.md`、可导入时为 true。

### 原 L26 · 文档注释
关联代码：`pub reason: Option<String>,`

> `importable` 为 false 时说明不可导入的原因。

### 原 L30 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 一次批量导入的结果。

### 原 L37 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 一个导入失败的路径及其原因。

### 原 L44 · 文档注释
关联代码：`const YAML_REASON: &str = "旧格式（skill.yaml），不符合 Agent Skills 规范";`

> 仍在使用旧 `skill.yaml` 格式的目录所显示的原因。

### 原 L47 · 文档注释
关联代码：`pub fn roots() -> Vec<PathBuf> {`

> 旧技能根目录，已去重。路径不要求存在；[`scan_root`] 对不存在的目录
> 返回空列表。

### 原 L64 · 文档注释
关联代码：`pub fn scan_root(root: &Path) -> Vec<LegacySkill> {`

> 扫描 `root` 的一级子目录。
> 含 `SKILL.md` 的目录可导入；只有 `skill.yaml` 的目录报告为不兼容；
> 两者都没有的目录、普通文件与不可读条目全部跳过。

### 原 L107 · 文档注释
关联代码：`pub fn build_import_args(path: &str, agents: &[String], copy: bool) -> Result<Vec<String>> {`

> 构造把单个旧目录导入到全局的 `add` 参数。
> 导入始终是全局的（旧根目录属于用户级），因此 `-g` 是固定参数而不是
> 入参。

### 原 L143 · 文档注释
关联代码：`fn is_importable_path(path: &str) -> bool {`

> 接受旧版扫描可能产生的路径。
> 在 Windows 上 `Path::is_absolute` 对 `/tmp/good` 这类 POSIX 风格路径
> 返回 false，但测试和用户粘贴路径时仍需接受。以分隔符或盘符开头即视为
> 类绝对路径；以 `-` 开头或含控制字符的值会被拒绝。

### 原 L163 · 文档注释
关联代码：`pub async fn detect_legacy(&self) -> Result<Vec<LegacySkill>> {`

> 检测所有 [`roots`] 下的旧版技能目录。
> 合并各根目录的结果并按路径去重。

### 原 L181 · 文档注释
关联代码：`pub async fn import_legacy(`

> 通过 CLI 导入旧版技能目录。
> 每个路径独立处理：目录不存在、缺少 `SKILL.md` 或 CLI 运行失败都会
> 记入 [`LegacyImportResult::failed`]，其余路径继续执行。源目录永不
> 删除。

## `crates/features/src/skills/list.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 解析 `skills list --json` 输出，并从 `SKILL.md` 补充元数据。
> CLI 会在 JSON 之前打印人类可读的横幅，因此先截取第一个 `[` 到最后一个
> `]` 之间的内容再反序列化。CLI 条目只包含它已知的字段；description、
> version、author、tags 由各技能目录下的 `SKILL.md` frontmatter 补齐。

### 原 L15 · 文档注释
关联代码：`const MAX_SKILL_MD_BYTES: u64 = 256 * 1024;`

> `SKILL.md` 读取上限：256 KiB。更大的文件直接跳过，不读进内存。

### 原 L22 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> `skills list --json` 返回的一条技能记录。

### 原 L39 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 合并了 `SKILL.md` 元数据的技能记录。

### 原 L61 · 文档注释
关联代码：`pub fn parse_entries(stdout: &str) -> Result<Vec<RawListEntry>> {`

> 从 CLI 原始 stdout 中提取 JSON 数组并解析。
> 忽略载荷前后的横幅行。状态值未知的条目按 `untracked` 处理，使上游新增
> 状态不会导致技能被隐藏。

### 原 L88 · 文档注释
关联代码：`pub fn enrich(entry: RawListEntry) -> InstalledSkill {`

> 把 `SKILL.md` frontmatter 合并进 CLI 条目。
> 缺失的技能（status 为 `missing`、`path: null`）保持空描述并返回
> `has_skill_md = false`。`name` 始终以 CLI 为准。

### 原 L137 · 文档注释
关联代码：`pub fn read_skill_md(path: &Path) -> Option<SkillMd> {`

> 读取并解析单个技能的 `SKILL.md`。
> `path` 可以是技能目录，也可以是 `SKILL.md` 文件本身。文件不存在、超过
> 256 KiB、非 UTF-8 或不可读时返回 `None`。

### 原 L157 · 文档注释
关联代码：`fn normalize_status(raw: &str) -> String {`

> 把 CLI 状态映射到三个已知值；其他值一律按 `untracked`。

## `crates/features/src/skills/market.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> skills.sh 市场检索。
> 直接调用 skills.sh 的公开搜索接口，把结果整理成前端展示用的
> [`MarketSkill`]。接口不可用或返回非 2xx 时返回空列表，不影响本地技能
> 管理。

### 原 L11 · 文档注释
关联代码：`const SKILLS_API_BASE: &str = "https://skills.sh";`

> skills.sh 搜索 API 的基础地址

### 原 L14 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> skills.sh `/api/search` 的响应体

### 原 L25 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 搜索结果中的单条技能

### 原 L36 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 前端展示用的市场技能

### 原 L43 · 文档注释
关联代码：`pub description: String,`

> 人类可读的安装量展示（如 `1.6M installs`）

### 原 L47 · 文档注释
关联代码：`pub async fn search_skills(query: &str, limit: Option<i64>) -> Result<Vec<MarketSkill>> {`

> 在 skills.sh 市场搜索技能。
> 接口：`GET /api/search?q=<query>&limit=<count>`。
> 查询至少 3 个字符；不足时用 `skill` 兜底以获得较宽的结果。

### 原 L57 · 行注释
关联代码：`let q = if query.trim().len() < 3 {`

> 接口要求查询至少 3 个字符

### 原 L93 · 文档注释
关联代码：`pub async fn fetch_popular_skills(limit: Option<i64>) -> Result<Vec<MarketSkill>> {`

> 用宽泛关键词拉取热门技能。

### 原 L98 · 文档注释
关联代码：`fn format_installs(n: i64) -> String {`

> 把安装量格式化成 `1.2M` / `3.4K` 形式。

## `crates/features/src/skills/mod.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 技能管理服务。
> 读写两侧都委托给官方 `skills` CLI：读取侧解析 `list --json` 输出并合并
> `SKILL.md` frontmatter，写入侧负责安装、删除、检查更新与旧版技能导入。
> 磁盘状态由 CLI 拥有，本模块不做本地状态缓存（环境探测除外）。

### 原 L44 · 文档注释
关联代码：`const ENV_CACHE_TTL: Duration = Duration::from_secs(300);`

> 一次成功环境探测的缓存时长。

### 原 L46 · 文档注释
关联代码：`const CLI_LIST_TIMEOUT: Duration = Duration::from_secs(60);`

> 只读 CLI 调用的超时。给得较宽，因为首次 `npx` 可能需要填充冷缓存。

### 原 L48 · 文档注释
关联代码：`const CLI_PREVIEW_TIMEOUT: Duration = Duration::from_secs(60);`

> `add --list` 预览的超时（可能预热冷 npx 缓存）。

### 原 L50 · 文档注释
关联代码：`const CLI_MUTATION_TIMEOUT: Duration = Duration::from_secs(180);`

> 安装与更新操作的超时。

### 原 L52 · 文档注释
关联代码：`const CLI_REMOVE_TIMEOUT: Duration = Duration::from_secs(60);`

> 删除操作的超时。

### 原 L55 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一次 `skills add` 调用的入参。

### 原 L66 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 仓库来源提供的一个技能。

### 原 L73 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 安装前预览仓库来源的结果。

### 原 L77 · 文档注释
关联代码：`pub raw: String,`

> 已去除 ANSI 转义的 CLI 输出；作为手动录入的回退数据。

### 原 L81 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一次 `skills check` 的结果。

### 原 L89 · 文档注释
关联代码：`pub struct SkillsService {`

> 已安装技能的只读视图，后端是官方 `skills` CLI。
> CLI 拥有磁盘状态；本服务只解析其 JSON 输出并合并 `SKILL.md`
> frontmatter 元数据。

### 原 L99 · 文档注释
关联代码：`pub fn new() -> Self {`

> 解析 CLI 命令并创建空的环境缓存。

### 原 L107 · 文档注释
关联代码：`pub async fn env_status(&self) -> cli::CliStatus {`

> 报告 CLI / Node 可用性。
> 成功探测结果缓存五分钟；失败结果不缓存，使环境修复后能立刻被发现。

### 原 L114 · 文档注释
关联代码：`async fn env_status_with<F, Fut>(&self, probe: F) -> cli::CliStatus`

> 带可注入探测函数的环境检查：锁内只读/写缓存，探测在锁外进行。

### 原 L139 · 文档注释
关联代码：`pub async fn list_installed(`

> 列出某个作用域下已安装的技能。
> 项目作用域会校验 `project_path` 并把它作为 CLI 工作目录；全局作用域
> 忽略该参数。

### 原 L182 · 行注释
关联代码：`tokio::task::spawn_blocking(move || {`

> 补充元数据会为每个条目访问文件系统，因此即使 CLI 调用是 await 的，
> 也要放到阻塞线程池，避免占用异步运行时。

### 原 L191 · 文档注释
关联代码：`pub async fn content(`

> 读取一个已安装技能的 `SKILL.md` 正文。

### 原 L224 · 行注释
关联代码：`impl SkillsService {`

> ── 写入侧：通过 CLI 安装、删除、检查与更新 ──

### 原 L227 · 文档注释
关联代码：`pub async fn preview_source(&self, source: &str) -> Result<RepoSkillPreview> {`

> 询问 CLI 某个仓库来源提供哪些技能。
> 列表格式面向人类、不是稳定接口：无法解析或运行失败时返回空
> `skills` 加原始输出，界面回退为「安装整个仓库」。

### 原 L265 · 文档注释
关联代码：`pub async fn install(&self, req: InstallRequest) -> Result<String> {`

> 从某个来源安装一个或多个技能。

### 原 L275 · 文档注释
关联代码：`pub async fn remove(`

> 从指定作用域删除一个技能。

### 原 L290 · 文档注释
关联代码：`pub async fn check_updates(`

> 检查技能更新。
> 退出码 1 是 CLI 契约的一部分（有更新或检查失败），因此不当作错误；
> 两个标志由 [`interpret_check`] 从合并输出中推导。

### 原 L315 · 文档注释
关联代码：`pub async fn update(&self, scope: &str, project_path: Option<&str>) -> Result<String> {`

> 更新指定作用域下所有已安装技能。

### 原 L419 · 行注释
关联代码：`assert!(accept_listing(true, vec![], "ignored".into())`

> 成功运行可能合法地报告没有技能。

### 原 L424 · 行注释
关联代码：`let entries = vec![raw_entry("one", "global", Some("p".into()))];`

> 失败但仍有输出的运行保持可用。

### 原 L433 · 行注释
关联代码：`let err = accept_listing(false, vec![], "boom".into()).unwrap_err();`

> 失败且输出为空的运行必须暴露错误。

### 原 L441 · 行注释
关联代码：`assert!(project_workdir("global", None).unwrap().is_none());`

> 全局作用域从不传工作目录。

### 原 L884 · 行注释
关联代码：`let cached = service`

> 成功结果缓存命中，不再触发探测。

## `crates/features/src/skills/mutation.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::{AppError, Result};`

> 变异操作（安装/删除/更新/检查）结果判定与错误细节。

### 原 L7 · 文档注释
关联代码：`pub fn interpret_check(code: Option<i32>, output: &str) -> (bool, bool) {`

> 把 `skills check` 的结果归类为 `(has_updates, has_failures)`。
> CLI 用退出码 1 同时表示「有更新」与「检查失败」。失败关键词
> （`failed`、`error`、`denied`、`cannot`）优先于 `update` 一词，因此
> "failed to check for updates" 判为失败；否则非零退出且输出提到 `update`
> 判为有更新，其余非零退出判为失败。退出码缺失（进程被杀）始终判为失败。

### 原 L32 · 文档注释
关联代码：`pub(super) fn accept_mutation(output: cli::CliOutput) -> Result<String> {`

> 接受一次写调用：成功返回 stdout，否则返回带 CLI 诊断的错误。
> 写操作没有值得保留的「部分成功」语义；调用方事后会重新列出以显示真实
> 状态。

### 原 L43 · 文档注释
关联代码：`pub(super) fn mutation_failure_detail(output: &cli::CliOutput) -> String {`

> 优先用 stderr，其次 stdout，最后退出码。

## `crates/features/src/skills/parse.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::{AppError, Result};`

> CLI 输出解析：ANSI 清洗、表格/框架符号解析与列表接受判定。

### 原 L9 · 文档注释
关联代码：`pub fn parse_available_skills(stdout: &str) -> Vec<RepoSkill> {`

> 解析 `skills add <source> --list` 打印的技能列表。
> 应用内以管道方式调用 CLI，因此会观察到两种渲染：
> * 带边框的多行行：名称一行，随后是缩进更深的描述行；
> * 单行行：`name   description` 在同一行。
> 两者前面都可能有标题（`Available Skills`）与噪声（`Source:`、
> `Fetching`、`Found N skills` 等）。存在 `Available Skills` 标题时从标题
> 之后开始解析，否则考虑所有非噪声行。标题与噪声行永远不会被当作技能返回。

### 原 L59 · 行注释
关联代码：`if let Some((name, description)) = split_inline_row(text) {`

> 单行形式：第一段连续 2 个以上空格分隔名称与描述。

### 原 L69 · 行注释
关联代码：`if rows.get(i + 1).is_some_and(|(next, _)| next > depth) {`

> 多行形式：下一行缩进更深，说明本行是名称，后续更深的行是它的
> （可能换行的）描述。

### 原 L86 · 行注释
关联代码：`if header_depth.is_some_and(|header| *depth <= header) {`

> 与标题同深度的裸行是残留装饰，不是技能。

### 原 L92 · 行注释
关联代码：`skills.push(RepoSkill {`

> 技能深度上的其他行按「只有名称、没有描述」处理。

### 原 L103 · 文档注释
关联代码：`fn split_inline_row(text: &str) -> Option<(&str, &str)> {`

> 在第一段连续两个以上空格处切分单行列表行。

### 原 L118 · 文档注释
关联代码：`fn is_available_skills_header(text: &str) -> bool {`

> 列表起始标题，包括 `Available Skills:`、`Available Skills (5)` 等变体。

### 原 L123 · 文档注释
关联代码：`fn is_noise_line(text: &str) -> bool {`

> 绝不能被误认为技能的标题/进度行。

### 原 L143 · 文档注释
关联代码：`fn is_rule_line(text: &str) -> bool {`

> 纯边框/分隔线：只含制表符、破折号或空格。

### 原 L149 · 文档注释
关联代码：`fn is_frame_glyph(c: char) -> bool {`

> CLI 在每行内容前加的边框符号。单行渲染以 `ℹ` 开头。

### 原 L154 · 文档注释
关联代码：`fn strip_frame_glyphs(line: &str) -> &str {`

> 去掉行首的边框符号，同时保留符号之后的正文缩进。
> 符号前的空格会随符号一起消耗；若后面没有符号，则保留原始前导空格，
> 使纯缩进的测试样例仍具有可度量的深度。

### 原 L171 · 文档注释
关联代码：`pub(super) fn accept_listing(`

> 判断一次 `skills list` 调用是否可用。
> 退出码 0 始终接受。非零退出只有在仍产出至少一个条目时才接受；失败运行
> 返回空列表在界面上与「没有安装技能」无法区分，因此作为错误返回并附带
> CLI 失败细节。

### 原 L191 · 文档注释
关联代码：`pub(super) fn dedupe_entries(entries: Vec<list::RawListEntry>) -> Vec<list::RawListEntry> {`

> 每个 `(scope, name)` 组合只保留第一行。

### 原 L200 · 文档注释
关联代码：`pub(super) fn combine_output(output: &cli::CliOutput) -> String {`

> 用换行连接 stdout 与 stderr（两者都有时）。

### 原 L213 · 文档注释
关联代码：`pub(super) fn strip_ansi(input: &str) -> String {`

> 去除 CLI 输出中的 ANSI 转义序列（CSI 与 OSC）。
> 每次调用都设置了 `NO_COLOR=1`，但 npx 与部分 shim 在 stdout 是管道时
> 仍会输出颜色，因此解析前先清洗。

### 原 L228 · 行注释
关联代码：`Some('[') => {`

> CSI：ESC [ ... 结束字节在 0x40..=0x7e

### 原 L237 · 行注释
关联代码：`Some(']') => {`

> OSC：ESC ] ... BEL 或 ESC \

### 原 L252 · 行注释
关联代码：`Some(_) => {`

> 其他转义序列：丢弃 ESC 及其后一个字符。

### 原 L263 · 文档注释
关联代码：`pub(super) fn cli_failure_detail(output: &cli::CliOutput) -> String {`

> 描述一次失败 CLI 调用的单行可操作信息。

## `crates/features/src/workflow/engine.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 工作流执行引擎。
> 按顺序执行 YAML 定义的步骤，把每步状态通过 `event_tx` 推给前端，并把
> 运行记录写进数据库。步骤失败会立即终止整次运行；`on_error: skip` 的
> 步骤在重试耗尽后返回 `Null` 而不是中断。

### 原 L20 · 文档注释
关联代码：`const MAX_STEPS: usize = 50;`

> 单个工作流允许的最大步骤数，防止配置错误导致无限执行。

### 原 L22 · 文档注释
关联代码：`const SUMMARY_CHARS: usize = 100;`

> 步骤结果摘要写入事件时保留的字符数（按字符而非字节，避免切断中文）。

### 原 L25 · 文档注释
关联代码：`pub struct PipelineEngine {`

> 执行工作流定义，只依赖注入的 [`StepRunner`] 与数据库句柄。

### 原 L30 · 文档注释
关联代码：`allowed_tools: Option<Vec<String>>,`

> 本次运行的免确认工具勾选列表；`None` 表示不限制（仍按运行时策略确认）。

### 原 L35 · 文档注释
关联代码：`pub fn new(`

> 用共享注册表句柄构造引擎（内部包装为 [`RegistryStepRunner`]）；
> `event_tx` 用于向调用方推送步骤进度。

### 原 L47 · 文档注释
关联代码：`pub fn with_runner(`

> 注入自定义步骤执行器（测试或上层会话装配使用）。

### 原 L61 · 文档注释
关联代码：`pub fn with_scope(mut self, allowed_tools: Option<Vec<String>>) -> Self {`

> 收窄本次运行的可用工具；`None` 表示不限制。

### 原 L67 · 文档注释
关联代码：`pub fn with_resolver(self, resolver: Arc<dyn ToolResolver>) -> Self {`

> 注入按需解析钩子；解析在获取注册表锁之前调用，避免互锁。

### 原 L73 · 文档注释
关联代码：`pub async fn run(&self, workflow: &WorkflowDef) -> Result<HashMap<String, Value>> {`

> 执行整条工作流，返回按步骤 id 索引的结果。
> 开始时会插入一条 `running` 运行记录；成功结束后改写为 `completed`，
> 任一步失败则改写为 `failed` 并返回该错误。

### 原 L91 · 行注释
关联代码：`let workflow_vars: HashMap<String, String> = HashMap::new();`

> 工作流变量与密钥用于模板渲染，当前由调用方在外部注入。

### 原 L240 · 行注释
关联代码：`let step_progress_json = serde_json::to_string(&step_progress_list).ok();`

> 成功结束：写入完整步骤进度。

### 原 L254 · 文档注释
关联代码：`async fn insert_run_record(`

> 插入一条 `running` 状态的运行记录；持久化失败只记日志，不阻断执行。

### 原 L279 · 文档注释
关联代码：`async fn emit_progress(`

> 推送一次步骤状态；接收端已关闭时静默忽略。

### 原 L300 · 文档注释
关联代码：`async fn emit_step_completed(&self, step_id: &str, start: Instant, value: &Value) {`

> 推送步骤成功事件，并把结果值截断成摘要。

### 原 L315 · 文档注释
关联代码：`async fn record_step_failure(`

> 记录失败步骤：推入本地进度列表并把运行记录改写为 `failed`。

### 原 L342 · 文档注释
关联代码：`async fn execute_with_retry<F, Fut>(`

> 按重试配置执行单个步骤，支持超时。
> 重试耗尽后，`on_error: skip` 返回 `Null`，其他值返回最后一次错误。

### 原 L394 · 文档注释
关联代码：`fn render_params(`

> 对工具参数里的字符串值做模板渲染，非字符串值原样透传。

### 原 L416 · 文档注释
关联代码：`fn step_id_of(step: &StepDef) -> String {`

> 取出步骤的 id；三种步骤定义都要求 `id`。

### 原 L444 · 文档注释
关联代码：`struct SlowProvider {`

> 可控的慢 provider：prompt 发出 started 后等待 release 才返回。

### 原 L534 · 文档注释
关联代码：`fn slow_tool_entry(started: Arc<Notify>, release: Arc<Notify>) -> ToolEntry {`

> 可控的慢工具：执行时发出 started 后等待 release 才返回。

### 原 L672 · 文档注释
关联代码：`struct MockRunner;`

> 注入执行器：引擎不接触任何注册表，步骤结果完全由 runner 决定。

## `crates/features/src/workflow/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod engine;`

> 工作流：YAML 定义的步骤编排。
> `models` 是序列化结构，`scanner` 从用户目录发现定义文件，`engine` 负责
> 顺序执行、重试与进度上报。

## `crates/features/src/workflow/models.rs`

### 原 L1 · 模块文档
关联代码：`pub use agent_core::workflow_models::*;`

> 工作流定义的序列化模型（定义位于共享底层 `agent_core::workflow_models`）。

## `crates/features/src/workflow/runner.rs`

### 原 L1 · 模块文档
关联代码：`use std::future::Future;`

> 工作流步骤执行接口与默认注册表实现。
> [`PipelineEngine`](super::PipelineEngine) 只依赖 [`StepRunner`]，不再直接持有或
> 锁定工具/Provider 注册表；注册表归装配层（desktop/api）所有，默认实现
> [`RegistryStepRunner`] 在锁内只取句柄、放锁后 await，避免慢调用阻塞注册表。

### 原 L18 · 文档注释
关联代码：`pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;`

> 一次步骤执行的结果类型别名（适配 boxed future）。

### 原 L21 · 文档注释
关联代码：`pub trait StepRunner: Send + Sync {`

> 工作流步骤执行器：由装配层注入，封装 LLM 调用与工具调用。

### 原 L23 · 文档注释
关联代码：`fn run_llm<'a>(`

> 执行一次纯 LLM prompt 步骤。

### 原 L31 · 文档注释
关联代码：`fn run_tool<'a>(`

> 执行一次工具调用步骤；`allowed` 为本次运行的免确认勾选列表。

### 原 L39 · 文档注释
关联代码：`fn set_resolver(&self, _resolver: Arc<dyn ToolResolver>) {}`

> 注入按需解析钩子（MCP 按需连接）；默认实现忽略。

### 原 L43 · 文档注释
关联代码：`pub struct RegistryStepRunner {`

> 默认执行器：持共享注册表句柄，锁外执行实际调用。

### 原 L51 · 文档注释
关联代码：`pub fn new(tools: Arc<Mutex<ToolRegistry>>, providers: Arc<Mutex<ProviderRegistry>>) -> Self {`

> 用共享注册表句柄构造执行器。

### 原 L69 · 行注释
关联代码：`let (provider, system) = {`

> 锁内只解析 provider 句柄，放锁后再 await 网络调用。

### 原 L81 · 行注释
关联代码：`provider.prompt(&system, prompt, None).await`

> 工作流引擎没有会话上下文，不设缓存路由键。

### 原 L94 · 行注释
关联代码：`if let Some(resolver) = resolver {`

> 按需连接：未注册时先解析；解析内部会锁注册表，必须先放锁再调用。

### 原 L104 · 行注释
关联代码：`let snapshot = { self.tools.lock().await.clone() };`

> 锁内只取注册表快照，放锁后再 await 执行，避免慢工具期间阻塞其他访问。

## `crates/features/src/workflow/scanner.rs`

### 原 L1 · 模块文档
关联代码：`pub use agent_core::workflow_scanner::*;`

> 工作流扫描（转发到共享底层 `agent_core::workflow_scanner`）。

## `crates/features/src/workspace/git/cli.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 系统 `git` CLI 的统一执行入口。

### 原 L8 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> `git` 命令行调用的输出。

### 原 L16 · 文档注释
关联代码：`pub(crate) fn run_git(root: Option<&Path>, args: &[&str]) -> Result<GitCommandOutput> {`

> 在指定仓库根目录运行系统 `git`；参数始终以数组传入，不拼接 shell 字符串。
> 所有命令行走 `git` 的调用都收敛到此函数，便于后续统一改为异步/阻塞池执行。

## `crates/features/src/workspace/git/identity.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::{AppError, Result};`

> 仓库提交身份兜底配置。

### 原 L5 · 文档注释
关联代码：`pub(crate) fn ensure_identity(repo: &git2::Repository) -> Result<()> {`

> 仓库未配置 `user.name`/`user.email` 时仅在仓库本地配置写入兜底身份。
> 已有身份时直接返回，不写任何配置；只在仓库本地层级写入，
> 不会修改用户的全局 git 配置。

### 原 L13 · 行注释
关联代码：`let base = repo`

> 从仓库配置快照中取本地层级，只在仓库本地 `.git/config` 写入兜底身份。

## `crates/features/src/workspace/git/mod.rs`

### 原 L1 · 模块文档
关联代码：`mod cli;`

> 工作区 git 集成：按 libgit2 查询、CLI 变更、身份配置拆分为子模块。

### 原 L13 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 工作区中单个文件的 git 状态。

### 原 L17 · 文档注释
关联代码：`pub status: String,`

> 取值："modified"、"added"、"deleted"、"renamed"、"untracked"、"typechange"

### 原 L19 · 文档注释
关联代码：`pub staged: bool,`

> 是否存在已暂存的改动

### 原 L23 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 相对 HEAD 的一个改动文件。

### 原 L27 · 文档注释
关联代码：`pub status: String,`

> 取值："added"、"modified"、"deleted"、"renamed"、"untracked"、"typechange"

### 原 L29 · 文档注释
关联代码：`pub staged: bool,`

> 是否存在已暂存的改动

### 原 L35 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一条提交记录。

### 原 L44 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> blame 结果中的一行。

### 原 L54 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, Default)]`

> 工作区 Git 概览状态。

### 原 L66 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 分支列表中的一项。

### 原 L74 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 合并操作的结果。

### 原 L83 · 文档注释
关联代码：`pub struct GitIntegration {`

> 基于 git2 与系统 `git` CLI 的工作区 git 集成。
> 打开路径不在仓库内时不报错，而是退化为「非仓库」状态，所有查询返回空
> 结果，使调用方无需区分两种情况。

### 原 L89 · 文档注释
关联代码：`root: Option<PathBuf>,`

> 命令行 git 的工作目录（仓库根）；非仓库为 `None`。

### 原 L94 · 文档注释
关联代码：`pub fn open(path: &Path) -> Result<Self> {`

> 打开路径所属的仓库；找不到仓库时返回一个空的集成实例。

### 原 L114 · 文档注释
关联代码：`pub fn current_branch(&self) -> Result<Option<String>> {`

> 当前分支名；非仓库或游离 HEAD 返回 `None`。

### 原 L127 · 行注释
关联代码：`let head_ref = repo`

> 尚无提交（unborn）：从头引用的符号目标解析分支名。

### 原 L139 · 文档注释
关联代码：`pub fn head(&self) -> Result<Option<String>> {`

> 当前 HEAD 提交 sha；无提交或非仓库返回 `None`。

### 原 L151 · 文档注释
关联代码：`pub fn status_summary(&self) -> Result<GitStatusInfo> {`

> 汇总工作区状态：分支、HEAD、脏文件数、远端与 ahead/behind。

### 原 L200 · 文档注释
关联代码：`pub fn list_branches(&self) -> Result<Vec<BranchInfo>> {`

> 列出全部本地与远端分支，并标记当前分支。

### 原 L228 · 文档注释
关联代码：`pub fn is_dirty(&self) -> Result<bool> {`

> 工作区是否存在未提交改动（含未跟踪文件）。

### 原 L233 · 文档注释
关联代码：`pub fn dirty_files(&self) -> Result<Vec<String>> {`

> 返回有改动的文件路径列表。

### 原 L238 · 文档注释
关联代码：`pub fn commit_all(&self, message: &str) -> Result<Option<String>> {`

> 暂存并提交工作区全部改动；与 HEAD 无变化时返回 `Ok(None)`。

### 原 L247 · 文档注释
关联代码：`fn commit_all_in_repo(repo: &git2::Repository, message: &str) -> Result<Option<String>> {`

> 在指定仓库上执行 `commit_all` 的逻辑。

### 原 L265 · 行注释
关联代码：`if parent.tree_id() == tree_id {`

> 与 HEAD 树一致时不做空提交。

### 原 L292 · 文档注释
关联代码：`pub fn init_repo(root: &Path, initial_message: &str) -> Result<String> {`

> 调用系统 `git` CLI；统一委托到 [`cli::run_git`]。
> 已初始化的仓库幂等返回当前 HEAD 提交；空目录会创建空树初始提交。

### 原 L321 · 文档注释
关联代码：`fn run_git(&self, args: &[&str]) -> Result<GitCommandOutput> {`

> 调用系统 `git` CLI；统一委托到 [`cli::run_git`]。

### 原 L326 · 文档注释
关联代码：`pub fn create_worktree(&self, path: &Path, branch: &str, base_commit: &str) -> Result<()> {`

> 从 `base_commit` 创建新分支并检出到独立 worktree。

### 原 L340 · 文档注释
关联代码：`pub fn remove_worktree(&self, path: &Path) -> Result<()> {`

> 移除 worktree 并清理残留元数据；目录不存在视为成功。

### 原 L353 · 文档注释
关联代码：`pub fn delete_branch(&self, branch: &str) -> Result<()> {`

> 强制删除分支；分支不存在视为成功。

### 原 L366 · 文档注释
关联代码：`pub fn merge_branch(&self, branch: &str) -> Result<MergeOutcome> {`

> 把 `branch` 合并进当前分支；冲突时回滚并返回冲突路径。

### 原 L399 · 文档注释
关联代码：`pub fn create_branch(&self, name: &str) -> Result<()> {`

> 创建分支。

### 原 L408 · 文档注释
关联代码：`pub fn switch_branch(&self, name: &str) -> Result<()> {`

> 切换到指定分支。

### 原 L417 · 文档注释
关联代码：`pub fn pull(&self) -> Result<String> {`

> 仅快进拉取远端更新。

### 原 L426 · 文档注释
关联代码：`pub fn push(&self) -> Result<String> {`

> 推送当前分支到远端；只应由用户显式点击触发。

### 原 L435 · 文档注释
关联代码：`pub fn changed_paths_between(&self, from: &str, to: &str) -> Result<Vec<String>> {`

> 返回 `from` 到 `to` 之间改动过的路径（去重排序）。

### 原 L465 · 文档注释
关联代码：`pub fn is_repo(&self) -> bool {`

> 打开的路径是否位于 git 仓库内。

### 原 L470 · 文档注释
关联代码：`pub fn status(&self) -> Result<Vec<GitFileStatus>> {`

> 列出工作区中所有有状态变化的文件。
> 同时包含暂存区与工作区改动；状态优先级为新增、修改、删除、重命名、
> 类型变化，其他状态（如忽略）跳过。

### 原 L531 · 文档注释
关联代码：`pub fn diff(&self, path: Option<&str>) -> Result<String> {`

> 输出工作区相对暂存区的 diff，可按路径过滤。
> 返回带 `+` / `-` / 空格前缀的补丁文本；非仓库返回占位字符串。

### 原 L560 · 行注释
关联代码：`let content = content.trim_end_matches('\n');`

> 丢弃原有的 +/-/空格 前缀，改用我们自己加的前缀

### 原 L573 · 文档注释
关联代码：`pub fn changes(&self) -> Result<Vec<GitFileChange>> {`

> 列出相对 HEAD（无 HEAD 时相对索引）有改动的文件及增删行数。
> 状态和暂存标记沿用 `status()` 的结果；仅 `WT_NEW` 的未跟踪文件
> 记为 `untracked`。

### 原 L586 · 行注释
关联代码：`let untracked = repo`

> 未跟踪判断需要原始状态位，`status()` 已把 WT_NEW 归入 added

### 原 L613 · 文档注释
关联代码：`pub fn diff_vs_head(&self, path: Option<&str>) -> Result<String> {`

> 以 HEAD tree 为基准输出工作区 diff，可按路径过滤。
> 覆盖已暂存与未暂存改动，未跟踪文件按整文件新增输出；空仓库退化为
> 「索引 vs 工作区」。前缀约定与 `diff()` 一致。

### 原 L632 · 行注释
关联代码：`if let Some(tree) = &head_tree {`

> HEAD → 索引：已暂存改动

### 原 L641 · 行注释
关联代码：`let diff = repo`

> 索引 → 工作区：未暂存改动与未跟踪文件

### 原 L652 · 文档注释
关联代码：`fn append_patch(diff: &git2::Diff, result: &mut String) -> Result<()> {`

> 按既有前缀约定把补丁追加到输出。

### 原 L672 · 文档注释
关联代码：`fn head_stats(&self) -> Result<Vec<(String, u32, u32)>> {`

> 统计每个路径相对 HEAD 的增删行数；返回 (路径, 新增, 删除)。

### 原 L704 · 文档注释
关联代码：`fn accumulate_stats(diff: &git2::Diff, stats: &mut Vec<(String, u32, u32)>) -> Result<()> {`

> 逐行累计 +/- 行数。

### 原 L713 · 行注释
关联代码：`if !stats.iter().any(|(p, _, _)| *p == path) {`

> 行回调中按需创建条目，避免多处借用

### 原 L718 · 行注释
关联代码：`let is_header = content.starts_with("+++ ") || content.starts_with("--- ");`

> 跳过 "+++ b/x" / "--- a/x" 文件头

### 原 L737 · 文档注释
关联代码：`pub fn log(&self, n: usize) -> Result<Vec<CommitInfo>> {`

> 按时间倒序返回最近 `n` 条提交。

### 原 L784 · 文档注释
关联代码：`pub fn blame(&self, path: &str) -> Result<Vec<BlameLine>> {`

> 对指定文件做逐行 blame。
> 未被任何提交覆盖的行（例如未跟踪内容）以全零 hash 与 `unknown`
> 作者占位。

### 原 L811 · 行注释
关联代码：`for hunk_idx in 0..hunk_count {`

> 找到该行所属的 hunk

### 原 L868 · 行注释
关联代码：`let mut config = repo.config().unwrap();`

> 配置测试用户

### 原 L873 · 行注释
关联代码：`fs::write(dir.path().join("README.md"), "# Test\n").unwrap();`

> 创建初始提交

### 原 L877 · 行注释
关联代码：`index.write().unwrap();`

> 把索引写回 .git/index

### 原 L891 · 行注释
关联代码：`fs::write(dir.path().join("README.md"), "# Test\nModified content\n").unwrap();`

> 修改一个文件

### 原 L894 · 行注释
关联代码：`fs::write(dir.path().join("new.rs"), "fn main() {}\n").unwrap();`

> 新增一个未跟踪文件

### 原 L919 · 行注释
关联代码：`let readme = statuses.iter().find(|s| s.path == "README.md");`

> README.md 应为 modified

### 原 L924 · 行注释
关联代码：`let new_file = statuses.iter().find(|s| s.path == "new.rs");`

> new.rs 应为未跟踪

### 原 L967 · 行注释
关联代码：`let repo = git2::Repository::open(dir.path()).unwrap();`

> 追加一个已暂存的新文件

### 原 L977 · 行注释
关联代码：`let readme = changes.iter().find(|c| c.path == "README.md").unwrap();`

> 已修改：README.md 新增 1 行

### 原 L982 · 行注释
关联代码：`let new_file = changes.iter().find(|c| c.path == "new.rs").unwrap();`

> 未跟踪：new.rs 整文件计为新增

### 原 L987 · 行注释
关联代码：`let staged = changes.iter().find(|c| c.path == "staged.rs").unwrap();`

> 已暂存：staged.rs 两行

### 原 L1004 · 行注释
关联代码：`assert!(`

> 未跟踪文件按整文件新增输出

### 原 L1027 · 行注释
关联代码：`let output = git.diff_vs_head(None).unwrap();`

> 无 HEAD 不应报错，未跟踪文件仍可见

### 原 L1033 · 文档注释
关联代码：`fn seed_git_config(dir: &TempDir) {`

> 预写入 .git/config 提供测试身份，让 init_repo 的自建仓库可直接提交。

### 原 L1044 · 文档注释
关联代码：`fn init_clean_repo() -> TempDir {`

> 创建带一次干净初始提交的仓库夹具。

### 原 L1099 · 行注释
关联代码：`let sha = git.commit_all("init without identity").unwrap();`

> 本地未配置 user.name/user.email 时也应能提交（使用仓库本地兜底身份）。

### 原 L1182 · 行注释
关联代码：`let wt_git = GitIntegration::open(&wt_path).unwrap();`

> 分支侧修改并提交

### 原 L1187 · 行注释
关联代码：`fs::write(main_dir.path().join("base.txt"), "main side\n").unwrap();`

> 主工作区修改同一文件并提交

## `crates/features/src/workspace/indexer.rs`

### 原 L8 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]`

> 项目语言枚举

### 原 L21 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 单个依赖及其可选版本号

### 原 L28 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> [`CodebaseIndexer`] 产出的完整代码库索引结果。

### 原 L41 · 文档注释
关联代码：`pub struct CodebaseIndexer;`

> 扫描项目目录，识别语言、框架、依赖并统计文件类型。

### 原 L47 · 文档注释
关联代码：`pub fn index(root: &Path) -> Result<CodebaseIndex> {`

> 为给定根路径建立代码库索引。
> 返回包含语言、框架、依赖与文件统计的 [`CodebaseIndex`]。

### 原 L75 · 行注释
关联代码：`fn detect_project(root: &Path) -> (Option<ProjectLanguage>, Option<String>) {`

> ── 项目识别 ──────────────────────────────────────────────────────────

### 原 L77 · 文档注释
关联代码：`fn detect_project(root: &Path) -> (Option<ProjectLanguage>, Option<String>) {`

> 通过已知的清单文件识别项目语言与可选框架。

### 原 L95 · 文档注释
关联代码：`fn detect_rust_framework(root: &Path) -> Option<String> {`

> 扫描 Rust 的 `Cargo.toml`，查找已知的 Web/桌面框架关键字。

### 原 L110 · 文档注释
关联代码：`fn detect_node_framework(root: &Path) -> (Option<ProjectLanguage>, Option<String>) {`

> 扫描 Node.js 的 `package.json`，识别框架关键字并区分 TypeScript
> 与纯 JavaScript。

### 原 L158 · 行注释
关联代码：`fn detect_dependencies(root: &Path, language: &Option<ProjectLanguage>) -> Vec<Dependency> {`

> ── 依赖解析 ──────────────────────────────────────────────────────────

### 原 L160 · 文档注释
关联代码：`fn detect_dependencies(root: &Path, language: &Option<ProjectLanguage>) -> Vec<Dependency> {`

> 按语言路由到对应的依赖解析器。

### 原 L173 · 文档注释
关联代码：`fn parse_cargo_deps(root: &Path) -> Vec<Dependency> {`

> 解析 Cargo.toml 的 `[dependencies]`。
> 同时支持简单形式（`name = "version"`）与内联表形式
> （`name = { version = "...", … }`）。

### 原 L196 · 行注释
关联代码：`if let Some(eq_pos) = trimmed.find('=') {`

> 尝试在第一个 `=` 处切分

### 原 L202 · 行注释
关联代码：`Some(value.trim_matches('"').to_string())`

> 简单形式：name = "version"

### 原 L205 · 行注释
关联代码：`let marker = "version = \"";`

> 内联表：name = { version = "...", … }

### 原 L224 · 文档注释
关联代码：`fn parse_npm_deps(root: &Path) -> Vec<Dependency> {`

> 解析 package.json 中的 `dependencies` 与 `devDependencies`。

### 原 L249 · 文档注释
关联代码：`fn parse_python_deps(root: &Path) -> Vec<Dependency> {`

> 从 `pyproject.toml`（PEP 621）或 `requirements.txt` 解析依赖。

### 原 L253 · 行注释
关联代码：`let pyproject_path = root.join("pyproject.toml");`

> ── pyproject.toml 依赖 ──────────────────────────────────────────

### 原 L257 · 行注释
关联代码：`let mut in_array = false;`

> PEP 621 在 `[project]` 下用 `dependencies = ["pkg>=1", ...]`。
> 这里只找依赖数组内被引号包裹的包声明行。

### 原 L269 · 行注释
关联代码：`let before_bracket = trimmed.split(']').next().unwrap_or("");`

> `]` 位于某项末尾时，把该项也解析掉

### 原 L295 · 行注释
关联代码：`let req_path = root.join("requirements.txt");`

> ── requirements.txt 依赖 ────────────────────────────────────────

### 原 L304 · 行注释
关联代码：`let op_pos = trimmed.find(|c: char| "=><~!".contains(c));`

> 去掉可选的版本限定符

### 原 L330 · 文档注释
关联代码：`fn parse_python_dep_item(item: &str, deps: &mut Vec<Dependency>) {`

> 解析单条 Python 依赖声明；不存在同名项时才加入 `deps`。

### 原 L350 · 文档注释
关联代码：`fn parse_go_deps(root: &Path) -> Vec<Dependency> {`

> `go.mod` 的简化解析器 —— 只收集 `require` 指令。

### 原 L377 · 行注释
关联代码：`if parts.len() >= 2 {`

> 块形式："github.com/foo/bar v1.0.0"

### 原 L384 · 行注释
关联代码：`(parts[1].to_string(), Some(parts[2].to_string()))`

> 单行形式："require github.com/foo/bar v1.0.0"

### 原 L398 · 行注释
关联代码：`fn count_files(root: &Path) -> (usize, usize, HashMap<String, usize>) {`

> ── 文件统计 ──────────────────────────────────────────────────────────

### 原 L400 · 文档注释
关联代码：`fn count_files(root: &Path) -> (usize, usize, HashMap<String, usize>) {`

> 递归遍历 `root` 统计文件与目录数量，跳过标准可忽略目录。

### 原 L470 · 行注释
关联代码：`fn create_rust_project() -> TempDir {`

> ── 辅助函数 ────────────────────────────────────────────────────────────

### 原 L552 · 行注释
关联代码：`#[test]`

> ── Rust 用例 ─────────────────────────────────────────────────────────

### 原 L595 · 行注释
关联代码：`#[test]`

> ── Node / TypeScript 用例 ────────────────────────────────────────────

### 原 L620 · 行注释
关联代码：`#[test]`

> ── Python 用例 ───────────────────────────────────────────────────────

### 原 L637 · 行注释
关联代码：`#[test]`

> ── Go 用例 ───────────────────────────────────────────────────────────

### 原 L656 · 行注释
关联代码：`#[test]`

> ── 边界情况 ─────────────────────────────────────────────────────────

### 原 L676 · 行注释
关联代码：`fs::write(dir.path().join("main.rs"), "fn main() {}").unwrap();`

> 有效文件

### 原 L678 · 行注释
关联代码：`fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();`

> 应被跳过的目录

### 原 L686 · 行注释
关联代码：`assert_eq!(index.dir_count, 0);`

> 只存在被跳过的目录

## `crates/features/src/workspace/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod git;`

> 工作区能力：git 状态、代码库索引、文件搜索与文件监听。
> 这些模块只读取磁盘与 git 元数据，不修改用户文件。

## `crates/features/src/workspace/search.rs`

### 原 L1 · 模块文档
关联代码：`pub use agent_engine::search::*;`

> 工作区检索（ripgrep 包装）。
> 实现已下沉到 `agent_engine::search`（引擎的 code_explorer worker 直接使用），
> 此处保留同名转出。

### 原 L8 · 文档注释
关联代码：`pub fn is_excluded_dir(name: &str) -> bool {`

> 判断目录名是否应被遍历 / 监听跳过。
> 统一沿用引擎的 `EXCLUDED_DIRS`，另补上监听侧历史沿用的虚拟环境与
> 构建产物目录，并显式过滤 `.git`。

## `crates/features/src/workspace/tree.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> 项目文件树的只读能力：目录树、路径搜索、单文件预览。
> 所有函数都以「项目根」为边界：路径参数一律为相对路径，
> 解析后必须仍位于项目根之下，防止越界读取。

### 原 L10 · 文档注释
关联代码：`pub const DEFAULT_MAX_DEPTH: u32 = 4;`

> 默认目录树深度。

### 原 L12 · 文档注释
关联代码：`pub const MAX_TREE_NODES: usize = 2000;`

> 目录树节点上限。

### 原 L14 · 文档注释
关联代码：`pub const DEFAULT_SEARCH_LIMIT: usize = 50;`

> 搜索结果的默认条数上限。

### 原 L16 · 文档注释
关联代码：`pub const MAX_READ_BYTES: usize = 256 * 1024;`

> 单文件预览的读取上限（256KB）。

### 原 L19 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 目录树节点。

### 原 L23 · 文档注释
关联代码：`pub path: String,`

> 相对项目根的路径，使用 `/` 分隔。

### 原 L30 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 文件搜索命中。

### 原 L38 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 单文件预览内容。

### 原 L48 · 文档注释
关联代码：`fn is_excluded_dir(name: &str) -> bool {`

> 判断是否为需要跳过的产物目录（沿用 `search` 模块的忽略规则）。

### 原 L53 · 文档注释
关联代码：`fn relative_path(root: &Path, path: &Path) -> String {`

> 把 `path` 转成相对 `root` 的 `/` 分隔路径。

### 原 L62 · 文档注释
关联代码：`pub fn build_tree(root: &Path, max_depth: Option<u32>) -> Result<Vec<ProjectTreeNode>> {`

> 构建项目目录树；`max_depth` 为 None 时使用默认深度 4。

### 原 L75 · 文档注释
关联代码：`fn walk_dir(`

> 递归遍历一个目录，`depth` 为当前目录深度（根为 0）。

### 原 L87 · 行注释
关联代码：`let mut entries: Vec<(PathBuf, bool, u64)> = Vec::new();`

> 先收集当前目录条目，过滤忽略目录后统一排序。

### 原 L101 · 行注释
关联代码：`entries.sort_by(|(pa, da, _), (pb, db, _)| {`

> 目录在前，同类型按名称（大小写不敏感）排序。

### 原 L144 · 文档注释
关联代码：`pub fn search_files(`

> 按相对路径 / 文件名的子串搜索（大小写不敏感）。

### 原 L172 · 文档注释
关联代码：`fn collect_matches(root: &Path, dir: &Path, needle: &str, hits: &mut Vec<ProjectFileMatch>) {`

> 递归收集匹配项（跳过忽略目录）。

### 原 L201 · 文档注释
关联代码：`pub fn read_file(root: &Path, path: &str) -> Result<ProjectFileContent> {`

> 读取项目内单个文件，超过 256KB 截断，含 NUL 视为二进制。

### 原 L235 · 文档注释
关联代码：`pub fn resolve_in_root(root: &Path, rel: &str) -> Result<PathBuf> {`

> 把相对路径解析到项目根内；拒绝绝对路径、`..` 段与 canonialize 后的越界。

### 原 L271 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 单文件「旧/新」全文对，供前端 diff 组件使用。

### 原 L275 · 文档注释
关联代码：`pub old_content: String,`

> HEAD 中的文本内容，缺失时为空串。

### 原 L277 · 文档注释
关联代码：`pub new_content: String,`

> 工作区中的文本内容，文件缺失时为空串。

### 原 L279 · 文档注释
关联代码：`pub binary: bool,`

> 任一侧含 NUL 字节（此时两侧内容均为空串）。

### 原 L281 · 文档注释
关联代码：`pub truncated: bool,`

> 任一侧超过读取上限。

### 原 L283 · 文档注释
关联代码：`pub old_missing: bool,`

> HEAD 中不存在该路径（或无 git 仓库 / 无 HEAD）。

### 原 L285 · 文档注释
关联代码：`pub new_missing: bool,`

> 工作区中不存在该文件（已删除）。

### 原 L289 · 文档注释
关联代码：`struct FileSide {`

> 单侧读取结果，供两侧合并时统一判定。

### 原 L308 · 文档注释
关联代码：`fn checked_rel_path(root: &Path, rel: &str) -> Result<PathBuf> {`

> 校验并返回项目内的相对路径；不要求目标存在（允许已删除文件）。

### 原 L333 · 行注释
关联代码：`let resolved = target.canonicalize().unwrap_or_else(|_| target.clone());`

> 存在时用 canonicalize 兜底符号链接越界；不存在（已删除）时保留词法路径。

### 原 L343 · 文档注释
关联代码：`fn read_head_side(root: &Path, rel: &Path) -> FileSide {`

> 从 HEAD 读取指定路径的 blob 文本。

### 原 L351 · 行注释
关联代码：`let git_path = rel.to_string_lossy().replace('\\', "/");`

> git 内部路径统一用 `/` 分隔。

### 原 L372 · 文档注释
关联代码：`fn read_workdir_side(target: &Path) -> Result<FileSide> {`

> 从工作区读取指定文件的文本；不存在时标记 missing。

### 原 L397 · 文档注释
关联代码：`pub fn read_file_pair(root: &Path, path: &str) -> Result<ProjectFilePair> {`

> 读取单个文件的 HEAD 版本与工作区版本全文（只读）。

### 原 L400 · 行注释
关联代码：`let rel_in_root = rel.strip_prefix(root.canonicalize().unwrap_or_else(|_| root.to_path_buf()));`

> git tree 查找需要相对项目根的路径，而 checked_rel_path 返回的是绝对路径。

### 原 L472 · 行注释
关联代码：`let deep = src.children.iter().find(|n| n.name == "deep").unwrap();`

> 深度 2 时不再展开 deep 的子项。

### 原 L502 · 行注释
关联代码：`let hits = search_files(root, "src", Some(1)).unwrap();`

> 路径子串匹配 + limit。

### 原 L551 · 文档注释
关联代码：`fn init_pair_repo() -> tempfile::TempDir {`

> 初始化用于 pair 测试的仓库：一个已提交文件 `tracked.txt`。

## `crates/features/src/workspace/watcher.rs`

### 原 L6 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> `FileWatcher` 发出的事件。

### 原 L14 · 文档注释
关联代码：`pub struct FileWatcher {`

> 监视目录的文件系统变化。
> 使用 `notify` crate，并把阻塞线程桥接到 tokio 的异步事件通道。被排除的
> 目录（`.git`、`node_modules` 等）在转发事件前过滤掉。

### 原 L24 · 文档注释
关联代码：`pub fn spawn(root: &Path) -> Result<(Self, mpsc::Receiver<FileChangeEvent>)> {`

> 为给定根路径创建 `FileWatcher`。
> 启动一个后台阻塞线程监听文件系统，并把 [`FileChangeEvent`] 转发到
> 返回的接收端。

### 原 L37 · 行注释
关联代码：`let handle = tokio::spawn(async move {`

> 包一层，使外层 JoinHandle 在 drop 时可以 abort

### 原 L51 · 文档注释
关联代码：`fn run_blocking(root: &Path, tx: mpsc::Sender<FileChangeEvent>) {`

> 持有 `notify` watcher 并转发事件的阻塞循环。

### 原 L113 · 文档注释
关联代码：`fn is_excluded(event: &FileChangeEvent) -> bool {`

> 事件路径位于被排除目录内时返回 `true`。

### 原 L131 · 文档注释
关联代码：`pub fn subscribe(&self) -> mpsc::Sender<FileChangeEvent> {`

> 获取事件订阅端（内部通道的克隆）。

### 原 L202 · 行注释
关联代码：`assert!(tx2.try_send(event).is_ok());`

> 原始 tx 与订阅 tx 都应可用

## `crates/features/tests/agents_watch.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 热加载必须覆盖「目录后创建」：启动时 `agents/` 还不存在，用户新建后也要生效。

### 原 L27 · 行注释
关联代码：`std::thread::sleep(Duration::from_millis(400));`

> 等监听线程挂上祖先目录，再创建 agent 目录并写入定义。

## `crates/features/tests/prompts_watch.rs`

### 原 L1 · 模块文档
关联代码：`use std::fs;`

> 提示词覆盖目录热加载：写入覆盖文件后应回调新快照。

### 原 L25 · 行注释
关联代码：`fs::create_dir_all(global.join("prompts").join("task_protocol")).expect("create prompts dir");`

> 覆盖目录需在监听启动前存在，否则首次事件只能先补挂监听。

### 原 L38 · 行注释
关联代码：`std::thread::sleep(Duration::from_millis(400));`

> 等监听线程挂上目录，再写入覆盖文件。
