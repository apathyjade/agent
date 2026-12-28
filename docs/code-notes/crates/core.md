# 代码说明：core

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/core/Cargo.toml`

### 原 L21 · 配置注释
关联代码：`reqwest = { version = "0.12", features = ["json", "stream", "blocking"] }`

> `error::AppError` 直接内嵌这两个 crate 的错误类型，故 core 必须显式依赖。

### 原 L26 · 配置注释
关联代码：`test-util = []`

> 让下游 crate 的测试能使用 `Database::new_test()`。

## `crates/core/src/clarify.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 澄清请求与回答的共享数据契约。

### 原 L5 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 单个澄清选项。

### 原 L8 · 文档注释
关联代码：`pub label: String,`

> 选项标签，展示给用户并可被选择。

### 原 L10 · 文档注释
关联代码：`pub description: Option<String>,`

> 选项的补充说明。

### 原 L14 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 一条澄清问题。

### 原 L17 · 文档注释
关联代码：`pub id: String,`

> 问题标识，回答通过该 id 关联。

### 原 L19 · 文档注释
关联代码：`pub header: Option<String>,`

> 问题的短标题。

### 原 L21 · 文档注释
关联代码：`pub prompt: String,`

> 问题的完整提问文本。

### 原 L23 · 文档注释
关联代码：`pub options: Vec<ClarificationOption>,`

> 预设选项列表。

### 原 L25 · 文档注释
关联代码：`pub multi: bool,`

> 是否允许多选。

### 原 L27 · 文档注释
关联代码：`pub allow_freeform: bool,`

> 是否允许自由文本补充。

### 原 L31 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 针对单个问题的回答。

### 原 L34 · 文档注释
关联代码：`pub question_id: String,`

> 被回答的问题 id。

### 原 L36 · 文档注释
关联代码：`pub selected: Vec<String>,`

> 选中的选项标签列表。

### 原 L38 · 文档注释
关联代码：`pub freeform: Option<String>,`

> 自由文本补充内容。

### 原 L42 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 一次澄清请求的最终结果。

### 原 L46 · 文档注释
关联代码：`Answered {`

> 用户已提交回答。

### 原 L48 · 文档注释
关联代码：`answers: Vec<ClarificationAnswer>,`

> 每个问题的回答。

### 原 L51 · 文档注释
关联代码：`Skipped,`

> 用户跳过了本次澄清。

### 原 L53 · 文档注释
关联代码：`Cancelled,`

> 本次澄清被取消。

### 原 L57 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize)]`

> 向前端/上层发出的澄清请求事件。

### 原 L60 · 文档注释
关联代码：`pub id: String,`

> 请求标识。

### 原 L62 · 文档注释
关联代码：`pub session_id: Option<String>,`

> 关联的会话 id。

### 原 L64 · 文档注释
关联代码：`pub title: Option<String>,`

> 请求标题。

### 原 L66 · 文档注释
关联代码：`pub questions: Vec<ClarificationQuestion>,`

> 待回答的问题列表。

## `crates/core/src/db/clarification_repo.rs`

### 原 L1 · 模块文档
关联代码：`use chrono::Utc;`

> 跨消息澄清会话的持久化。
> 一次澄清会话对应「一条待补齐的用户消息 + 最多 N 轮问答」。回合层只负责
> 判定该问还是该停，这里只做存取：追加问答、记录轮次、结束会话。

### 原 L13 · 文档注释
关联代码：`pub const PHASE_CLARIFYING: &str = "clarifying";`

> 澄清会话当前所处的阶段。

### 原 L15 · 文档注释
关联代码：`pub const PHASE_RESOLVED: &str = "resolved";`

> 用户补齐了信息，已产出执行计划。

### 原 L17 · 文档注释
关联代码：`pub const PHASE_CANCELLED: &str = "cancelled";`

> 用户切换话题或放弃，旧会话作废。

### 原 L20 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq)]`

> 一条跨消息澄清会话。

### 原 L37 · 文档注释
关联代码：`pub struct NewClarification<'a> {`

> 新建澄清会话的入参。

### 原 L47 · 文档注释
关联代码：`pub fn create_clarification(&self, new: NewClarification<'_>) -> Result<ClarificationSession> {`

> 开启一条澄清会话，轮次从 0 开始。

### 原 L87 · 文档注释
关联代码：`pub fn get_clarification(&self, id: &str) -> Result<Option<ClarificationSession>> {`

> 按 id 读取澄清会话。

### 原 L102 · 文档注释
关联代码：`pub fn latest_pending_clarification(`

> 取会话最近一条仍在澄清中的记录。

### 原 L122 · 文档注释
关联代码：`pub fn push_clarification_round(`

> 追加一轮问答：`round` 加一，`answers_json` 末尾补一条。
> `answer` 为 `None` 表示问题刚发出、用户还没回答（例如失败重试）。

### 原 L161 · 文档注释
关联代码：`pub fn record_clarification_answer(&self, id: &str, answer: &str) -> Result<()> {`

> 把用户对最后一个问题的回答补进 `answers_json`。
> 最后一个问题由 [`Self::push_clarification_round`] 以空回答写入，这里只填
> 答，不新增轮次。

### 原 L190 · 文档注释
关联代码：`pub fn finish_clarification(`

> 结束澄清会话：写入最终阶段，必要时附带解析结果 JSON。

### 原 L206 · 文档注释
关联代码：`pub fn cancel_stale_clarifications(&self, older_than_hours: u32) -> Result<usize> {`

> 把超过 `older_than_hours` 仍未完成的澄清会话标记为过期，返回条数。

### 原 L311 · 行注释
关联代码：`db.conn`

> 手工把一条改成 48 小时前，另一条保持当前时间。

## `crates/core/src/db/llm_trace_repo.rs`

### 原 L1 · 模块文档
关联代码：`use rusqlite::{params, OptionalExtension};`

> LLM 原文留痕（`session_llm_traces`）的读写。
> 与 `session_turn_logs` 的时间线解耦：一次 LLM 子调用一行，原始请求/响应
> 全文保存。仅对单字段施加 5MB 安全上限（防极端膨胀），不是常规截断。

### 原 L12 · 文档注释
关联代码：`const LLM_TRACE_MAX_FIELD_BYTES: usize = 5 * 1024 * 1024;`

> 单个 `request_json` / `response_json` 字段的字节安全上限。

### 原 L15 · 文档注释
关联代码：`fn sanitize_field(text: &str) -> (String, bool) {`

> 超过上限时按字符边界截断并打标；返回（截断后的文本，是否截断）。

### 原 L20 · 行注释
关联代码：`let mut end = LLM_TRACE_MAX_FIELD_BYTES;`

> 不能直接按字节切片：中文会落在多字节字符中间导致 panic。

### 原 L32 · 文档注释
关联代码：`pub fn insert_llm_trace(&self, rec: &LlmTraceRecord) -> Result<()> {`

> 写入（或覆盖）一条 LLM 调用留痕。

### 原 L66 · 文档注释
关联代码：`pub fn list_llm_traces(&self, turn_id: &str) -> Result<Vec<LlmTraceSummary>> {`

> 列出某回合的全部调用摘要，按调用序号升序。

### 原 L100 · 文档注释
关联代码：`pub fn get_llm_trace(&self, id: &str) -> Result<Option<LlmTraceRecord>> {`

> 读取单条调用的完整原文；不存在时返回 `None`。

### 原 L185 · 行注释
关联代码：`rec.request_json = "a".repeat(LLM_TRACE_MAX_FIELD_BYTES + 1024);`

> 略大于 5MB 的 ASCII，触发安全上限。

## `crates/core/src/db/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod clarification_repo;`

> 数据库层：连接与表结构（`repository`）、领域模型（`models`），
> 以及按聚合拆分的各仓储实现（`session_repo`、`persona_repo`等）。
> 拆分只影响文件组织：所有方法都是 `impl Database` 的固有方法，
> 外部调用路径保持不变。

## `crates/core/src/db/models.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 数据库层的领域模型。
> 这些结构体同时用于数据库读写与 IPC 序列化，因此字段名即对外契约：
> 重命名会破坏前端与已持久化的数据，只能新增或弃用。

### 原 L8 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 虚拟人格：一个有名字、独立系统提示词、记忆与工具配置的身份。

### 原 L12 · 文档注释
关联代码：`pub name: String,`

> 唯一名称，供按名查找使用。

### 原 L14 · 文档注释
关联代码：`pub title: String,`

> 展示用副标题（如职位），可为空。

### 原 L16 · 文档注释
关联代码：`pub emoji: String,`

> 头像 emoji。

### 原 L18 · 文档注释
关联代码：`pub description: String,`

> 简介。

### 原 L20 · 文档注释
关联代码：`pub system_prompt: String,`

> 该人格的系统提示词正文。

### 原 L22 · 文档注释
关联代码：`pub temperature: f64,`

> 采样温度，默认 0.3。

### 原 L24 · 文档注释
关联代码：`pub response_style: String,`

> 回复风格标记（如 "concise"）；语义由上层定义。

### 原 L26 · 文档注释
关联代码：`pub model_provider: String,`

> 绑定的模型提供方；空串表示沿用会话或全局设置。

### 原 L28 · 文档注释
关联代码：`pub model_name: String,`

> 绑定的模型名；空串表示沿用会话或全局设置。

### 原 L30 · 文档注释
关联代码：`pub is_default: bool,`

> 是否为全局默认人格；同一时刻至多一个为真（由写入方维护）。

### 原 L36 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 项目：磁盘上一个有名字的目录。

### 原 L41 · 文档注释
关联代码：`pub path: String,`

> 目录路径；不保证在磁盘上仍然存在。

### 原 L47 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 会话：一串消息及其标题、模型与可选系统提示词。

### 原 L53 · 文档注释
关联代码：`#[serde(default)]`

> 会话使用的 provider id；空串表示未知（运行时按缓存推断）。

### 原 L57 · 文档注释
关联代码：`pub persona_id: Option<String>,`

> 绑定到本会话的人格；`None` 表示不绑定。

### 原 L59 · 文档注释
关联代码：`pub config: Option<String>,`

> 会话级配置的 JSON 字符串（如 enabled_tools）；`None` 表示使用默认配置。

### 原 L61 · 文档注释
关联代码：`pub title_source: String,`

> 标题来源，合法值为 "manual"（用户手改）与 "auto_generated"（模型生成）。
> 仅用于展示与统计，不影响标题本身。

### 原 L64 · 文档注释
关联代码：`pub archived: bool,`

> 是否已归档；归档会话仍可被列表接口读到。

### 原 L68 · 文档注释
关联代码：`#[serde(default)]`

> 会话模式，合法值："chat"（普通对话）与 "autonomous"（自主执行）。

### 原 L71 · 文档注释
关联代码：`#[serde(default)]`

> 会话归属的项目；`None` 表示未归属任何项目。

### 原 L74 · 文档注释
关联代码：`#[serde(default)]`

> 父会话 id；`None` 表示主会话（不是子代理会话）。

### 原 L77 · 文档注释
关联代码：`#[serde(default)]`

> 运行该会话的 agent id；`None` 表示未记录（历史会话或普通聊天）。

### 原 L80 · 文档注释
关联代码：`#[serde(default = "default_session_kind")]`

> 会话类型：`primary`（用户主会话）或 `subagent`（子代理会话）。

### 原 L83 · 文档注释
关联代码：`#[serde(default = "default_task_mode")]`

> 任务模式：`auto`（LLM 决定）、`todo`（线性清单）或 `dag`（图调度）。

### 原 L86 · 文档注释
关联代码：`#[serde(default)]`

> 子代理会话保存的任务简报 JSON；`None` 表示未提供或非子代理会话。

### 原 L89 · 文档注释
关联代码：`#[serde(default)]`

> 会话分支的基线分支名（创建会话时项目当前分支）；旧会话为 `None`。

### 原 L92 · 文档注释
关联代码：`#[serde(default)]`

> 会话分支的基线提交 sha；旧会话为 `None`。

### 原 L95 · 文档注释
关联代码：`#[serde(default)]`

> 会话独占的分支名（如 `ai/<session_id>`）；旧会话为 `None`。

### 原 L98 · 文档注释
关联代码：`#[serde(default)]`

> 会话 worktree 目录路径；旧会话为 `None`。

### 原 L103 · 文档注释
关联代码：`fn default_session_kind() -> String {`

> [`Session::kind`] 的默认值；旧数据与未显式设置时都是主会话。

### 原 L108 · 文档注释
关联代码：`pub fn default_task_mode() -> String {`

> [`Session::task_mode`] 的默认值；旧会话一律按 `auto` 处理。

### 原 L113 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 会话当前的任务表示与载荷；`payload` 是 `todo` 或 `dag` 的 JSON。

### 原 L117 · 文档注释
关联代码：`pub mode: String,`

> 生效模式：`todo` 或 `dag`。

### 原 L123 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 会话内一段消息区间的摘要。

### 原 L131 · 文档注释
关联代码：`pub key_points: Option<String>,`

> 要点列表的 JSON 数组字符串；`None` 表示未提取要点。

### 原 L135 · 文档注释
关联代码：`pub model_used: Option<String>,`

> 生成摘要时使用的模型；`None` 表示未记录。

### 原 L140 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一条会话消息。

### 原 L145 · 文档注释
关联代码：`pub role: String,`

> 角色，如 "user" / "assistant" / "tool"。

### 原 L147 · 文档注释
关联代码：`pub content: String,`

> 消息正文。

### 原 L149 · 文档注释
关联代码：`pub tool_calls: Option<String>,`

> 工具调用的 JSON 字符串；`None` 表示本条没有工具调用。

### 原 L151 · 文档注释
关联代码：`pub tool_call_id: Option<String>,`

> 本消息对应的工具调用 id（`role = "tool"` 时使用）。

### 原 L153 · 文档注释
关联代码：`#[serde(default)]`

> 工具消息对应的真实工具名；旧数据为 `None`，读取时回退到占位名。

### 原 L156 · 文档注释
关联代码：`pub tokens: Option<i32>,`

> 该消息的 token 数；`None` 表示未统计。

### 原 L161 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 键值设置项。

### 原 L165 · 文档注释
关联代码：`pub value: String,`

> 字符串值；需要结构化数据时由调用方自行解析（如 JSON）。

### 原 L169 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 可复用的系统提示词模板。

### 原 L175 · 文档注释
关联代码：`pub is_default: bool,`

> 是否为全局默认提示词；同一时刻至多一个为真。

### 原 L180 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 已绑定到应用的本地项目目录（用于项目环境扫描）。

### 原 L184 · 文档注释
关联代码：`pub path: String,`

> 目录路径；在库中唯一。

### 原 L187 · 文档注释
关联代码：`pub auto_sync: bool,`

> 是否在启动或切换项目时自动扫描。

### 原 L189 · 文档注释
关联代码：`pub last_scan: Option<String>,`

> 最近一次扫描时间（RFC 3339）；`None` 表示从未扫描。

### 原 L191 · 文档注释
关联代码：`pub requirements: Option<String>,`

> 项目依赖需求的 JSON 字符串；`None` 表示尚未解析。

### 原 L197 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 某运行时（如 node、python）的可用版本缓存条目。

### 原 L200 · 文档注释
关联代码：`pub runtime_type: String,`

> 运行时类型标识。

### 原 L202 · 文档注释
关联代码：`pub version: String,`

> 版本号字符串；与 `runtime_type` 组合唯一。

### 原 L205 · 文档注释
关联代码：`pub url: String,`

> 安装包下载地址。

### 原 L207 · 文档注释
关联代码：`pub lts: Option<String>,`

> LTS 代号（如 "iron"）；`None` 表示非 LTS。

### 原 L209 · 文档注释
关联代码：`pub is_stable: bool,`

> 是否为稳定版。

### 原 L211 · 文档注释
关联代码：`pub release_date: Option<String>,`

> 官方发布日期字符串；格式随数据源而定。

### 原 L213 · 文档注释
关联代码：`pub file_size: Option<i64>,`

> 安装包大小（字节）；`None` 表示未知。

### 原 L215 · 文档注释
关联代码：`pub fetched_at: String,`

> 本条缓存最后一次从远端刷新的时间。

### 原 L219 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> `workflow_runs` 表的记录：一次工作流执行的快照。

### 原 L224 · 文档注释
关联代码：`pub status: String,`

> 运行状态，合法值："running" / "completed" / "failed" / "cancelled"。

### 原 L226 · 文档注释
关联代码：`pub step_results: Option<String>,`

> 各步骤结果的 JSON 对象（HashMap<String, Value>）。

### 原 L228 · 文档注释
关联代码：`pub step_progress: Option<String>,`

> 步骤进度的 JSON 字符串；`None` 表示未上报。

### 原 L230 · 文档注释
关联代码：`pub error: Option<String>,`

> 失败原因；`None` 表示没有错误。

### 原 L232 · 文档注释
关联代码：`pub trigger_type: String,`

> 触发方式，合法值："manual"（手动）与 "scheduled"（定时）。

### 原 L235 · 文档注释
关联代码：`pub finished_at: Option<String>,`

> 结束时间；`None` 表示仍在运行。

### 原 L239 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 会话回合日志中的单条记录。
> `detail` 只落库、不进实时事件，前端按需展开；`at` 为 RFC3339 时间。

### 原 L244 · 文档注释
关联代码：`pub seq: u32,`

> 回合内自增序号，从 1 开始。

### 原 L246 · 文档注释
关联代码：`pub at: String,`

> 条目产生时间（RFC3339）。

### 原 L248 · 文档注释
关联代码：`pub stage: String,`

> 阶段：question/understand/plan/confirm/route/prepare/execute/review/answer/notice。

### 原 L250 · 文档注释
关联代码：`pub level: String,`

> 级别：info/warn/error。

### 原 L252 · 文档注释
关联代码：`pub title: String,`

> 人话标题。

### 原 L254 · 文档注释
关联代码：`pub summary: String,`

> 一行摘要。

### 原 L256 · 文档注释
关联代码：`#[serde(skip_serializing_if = "Option::is_none")]`

> 相对于回合开始的耗时（毫秒）。

### 原 L259 · 文档注释
关联代码：`#[serde(skip_serializing_if = "Option::is_none")]`

> 原始明细，仅落库。

### 原 L264 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 历史回合列表用的摘要（不含条目）。

### 原 L278 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一个完整回合的日志记录（条目从 `entries_json` 反序列化）。

### 原 L295 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一次 LLM 子调用的完整留痕（原始请求 + 原始响应）。
> 与回合时间线的 `TurnLogEntry` 解耦：这里不做 8KB 截断，只受 5MB 安全上限约束。

### 原 L300 · 文档注释
关联代码：`pub id: String,`

> 记录主键（uuid）。

### 原 L302 · 文档注释
关联代码：`pub turn_id: String,`

> 所属回合。

### 原 L304 · 文档注释
关联代码：`pub session_id: String,`

> 所属会话。

### 原 L306 · 文档注释
关联代码：`pub seq: i64,`

> 回合内调用序号，从 1 开始。

### 原 L308 · 文档注释
关联代码：`pub stage: String,`

> 阶段：route/plan/execute/review/worker:<name>/tool_round。

### 原 L310 · 文档注释
关联代码：`pub round: Option<i64>,`

> 工具循环轮次（0 基）；非循环调用为 `None`。

### 原 L312 · 文档注释
关联代码：`pub model_id: Option<String>,`

> 模型标识。

### 原 L314 · 文档注释
关联代码：`pub started_at: String,`

> 调用开始时间（RFC3339）。

### 原 L316 · 文档注释
关联代码：`pub elapsed_ms: Option<i64>,`

> 调用耗时（毫秒）。

### 原 L318 · 文档注释
关联代码：`pub request_tokens: Option<i64>,`

> 输入 token 数（provider 用量优先，否则估算）。

### 原 L320 · 文档注释
关联代码：`pub response_tokens: Option<i64>,`

> 输出 token 数。

### 原 L322 · 文档注释
关联代码：`pub request_json: String,`

> 完整请求原文（JSON 字符串）。

### 原 L324 · 文档注释
关联代码：`pub response_json: String,`

> 完整响应原文（JSON 字符串）。

### 原 L326 · 文档注释
关联代码：`pub is_truncated: bool,`

> 是否因超过 5MB 安全上限被截断。

### 原 L328 · 文档注释
关联代码：`pub is_error: bool,`

> 该次调用是否以错误结束。

### 原 L330 · 文档注释
关联代码：`pub error: Option<String>,`

> 错误信息（`is_error` 时）。

### 原 L335 · 文档注释
关联代码：`pub fn to_summary(&self) -> LlmTraceSummary {`

> 转成列表/实时事件用的摘要（不含原文）。

### 原 L356 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> LLM 调用摘要（列表与实时事件用，不含原始请求/响应）。

### 原 L421 · 行注释
关联代码：`object.insert(`

> 旧 JSON 可能携带已删除的意图领域字段，必须被忽略而不是报错。

## `crates/core/src/db/persona_repo.rs`

### 原 L1 · 模块文档
关联代码：`use rusqlite::{params, OptionalExtension};`

> 人格（personas）及其与记忆、项目绑定关系的读写。

### 原 L10 · 文档注释
关联代码：`fn map_persona_row(row: &rusqlite::Row) -> rusqlite::Result<PersonaRecord> {`

> 把 SQL 行映射为 [`PersonaRecord`]；所有查询必须使用同一列顺序。

### 原 L29 · 行注释
关联代码：`pub fn insert_persona(&self, p: &PersonaRecord) -> Result<()> {`

> ── 人格 CRUD ──

### 原 L31 · 文档注释
关联代码：`pub fn insert_persona(&self, p: &PersonaRecord) -> Result<()> {`

> 插入人格记录。`name` 唯一，重复会返回数据库错误；不会清理其他默认标记。

### 原 L41 · 文档注释
关联代码：`pub fn list_personas(&self) -> Result<Vec<PersonaRecord>> {`

> 列出全部人格，按 `name` 升序。

### 原 L53 · 文档注释
关联代码：`pub fn get_persona(&self, id: &str) -> Result<Option<PersonaRecord>> {`

> 按 id 取人格；不存在返回 `None`。

### 原 L65 · 文档注释
关联代码：`pub fn get_persona_by_name(&self, name: &str) -> Result<Option<PersonaRecord>> {`

> 按唯一名称取人格；不存在返回 `None`。

### 原 L77 · 文档注释
关联代码：`pub fn get_default_persona(&self) -> Result<Option<PersonaRecord>> {`

> 取默认人格；没有默认项时返回 `None`。

### 原 L87 · 文档注释
关联代码：`pub fn update_persona(&self, p: &PersonaRecord) -> Result<()> {`

> 覆盖人格的可编辑字段（含 `is_default`），不修改 `created_at`。

### 原 L97 · 文档注释
关联代码：`pub fn delete_persona(&self, id: &str) -> Result<()> {`

> 删除人格。
> `persona_projects` 依赖外键级联，但本项目默认关闭外键，
> 因此关联行需要调用方自行清理。

### 原 L107 · 文档注释
关联代码：`pub fn clear_persona_default(&self) -> Result<()> {`

> 清空所有默认标记，使系统回到“没有默认人格”的状态。

### 原 L116 · 行注释
关联代码：`pub fn bind_persona_to_project(`

> ── 人格与项目的绑定 ──

### 原 L118 · 文档注释
关联代码：`pub fn bind_persona_to_project(`

> 建立人格与项目路径的绑定；同一 (`persona_id`, `project_path`) 会被覆盖（含 `auto_select`）。

### 原 L132 · 文档注释
关联代码：`pub fn unbind_persona_from_project(&self, persona_id: &str, project_path: &str) -> Result<()> {`

> 解除人格与项目路径的绑定；不存在时静默成功。

### 原 L141 · 文档注释
关联代码：`pub fn get_personas_for_project(&self, project_path: &str) -> Result<Vec<PersonaRecord>> {`

> 取绑定到某项目路径的人格：`auto_select` 为真者优先，其余按 `name` 升序。

## `crates/core/src/db/repository.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 数据库连接、表结构与迁移，以及项目、绑定项目、运行时版本缓存和工作流运行记录的读写。
> 会话、人格相关的 `impl Database` 分别位于 `session_repo`、`persona_repo`；
> 调用方统一通过 [`Database`] 使用，无需感知文件划分。

### 原 L16 · 文档注释
关联代码：`pub struct Database {`

> SQLite 连接持有者，所有持久化操作的入口。
> 连接由上层以 `Arc<Mutex<Database>>` 共享，因此这里的方法都只借用 `&self`：
> 单条语句依赖 SQLite 自身的串行化，需要多语句原子性的方法在内部显式开事务。

### 原 L25 · 文档注释
关联代码：`pub fn new() -> Result<Self> {`

> 打开（必要时创建）磁盘上的数据库文件，并保证表结构与迁移就绪。
> 副作用：创建父目录、建表、执行迁移。`migrate_tables` 的每一步都可重复执行，
> 因此重复调用是安全的。

### 原 L33 · 文档注释
关联代码：`pub fn open_at(db_path: PathBuf) -> Result<Self> {`

> 打开指定路径的数据库文件，并保证表结构与迁移就绪。
> 与 [`Database::new`] 的唯一区别是路径由调用方注入，供 daemon 的
> `--data-dir` 与隔离测试使用。

### 原 L50 · 文档注释
关联代码：`fn configure_connection(conn: &Connection) -> Result<()> {`

> 配置连接级 PRAGMA：先设忙等待超时，再开启 WAL，降低并发写时出现
> `SQLITE_BUSY` 的概率；两者都是连接打开后只需执行一次的状态。

### 原 L58 · 文档注释
关联代码：`pub fn default_db_path() -> PathBuf {`

> 数据库文件的固定位置：`<系统数据目录>/agent/agent.db`。
> 取不到系统数据目录时退化为当前目录，便于受限环境下启动。

### 原 L67 · 文档注释
关联代码：`#[cfg(any(test, feature = "test-util"))]`

> 创建一个仅存在于内存中的测试数据库，表结构与迁移与真实库一致。
> 只在测试构建中可用（本 crate 单测或下游 crate 开启 `test-util` 特性时），
> 测试之间互不共享数据。

### 原 L79 · 文档注释
关联代码：`fn init_tables(conn: &Connection) -> Result<()> {`

> 建立全部表、索引、FTS5 虚表与触发器（均带 `IF NOT EXISTS`，可重复执行）。
> 注意：这里刻意保持 `PRAGMA foreign_keys = OFF`，级联删除由各仓储方法显式处理。

### 原 L196 · 行注释
关联代码：`conn.execute_batch(`

> 会话摘要表，用于对话生命周期管理（压缩历史消息）。

### 原 L290 · 文档注释
关联代码：`fn recover_sessions_old(conn: &Connection) -> Result<()> {`

> 清理 v1 重建失败留下的 `sessions_old` 残留表。
> - `sessions` 为空：直接丢弃空壳并把旧表改名回来（原结构、原数据）。
> - `sessions` 已有新数据：按列名把旧表里缺失的行补进来，再删旧表。
> 旧表若不含 `provider` 列（v14 之前的结构），说明不是本次中断留下的，
> 保留给后续迁移处理。

### 原 L331 · 行注释
关联代码：`let has_new_provider = conn`

> `provider` 是最后新增的列：主表若有它，其余列必然齐全。
> 主表缺 provider 说明还停留在重建后的空壳阶段，只能按核心列合并。

### 原 L363 · 文档注释
关联代码：`pub fn legacy_memory_contents(&self) -> Result<Vec<String>> {`

> 读取旧 `memories` 表中全部记忆正文，按创建时间升序。
> 旧库可能没有 `memories` 表（全新安装或表已被清理），此时返回空列表。

### 原 L384 · 文档注释
关联代码：`#[cfg(any(test, feature = "test-util"))]`

> 测试辅助：建立最小旧 `memories` 表并插入一条正文。
> 只用于验证一次性导出逻辑；`created_at` 用单调计数保证升序稳定。

### 原 L416 · 文档注释
关联代码：`fn migrate_tables(conn: &Connection) -> Result<()> {`

> 按版本逐项补齐历史库缺失的列与表，并在需要时重建 FTS 索引。
> 每一步都先探测目标列/表是否存在，因此对已是最新结构的库是空操作。
> 迁移失败时错误向上传播，不会继续执行后续步骤。

### 原 L421 · 行注释
关联代码：`Self::recover_sessions_old(conn)?;`

> 修复历史中断：v1 重建若在 INSERT 阶段失败，真实数据会留在
> `sessions_old`，而 `sessions` 只剩空壳；之后每次启动都会卡在
> 重命名上。先把残留表并回主表。

### 原 L426 · 行注释
关联代码：`let has_legacy_model = conn`

> 迁移 v1：把远古库的 `model` 列改名为 `model_id`。
> 不能用「有 provider 列」判断旧结构——v14 之后 sessions 本来就带
> provider，否则每次启动都会误触发重建。

### 原 L460 · 行注释
关联代码：`let has_trigger_type = conn`

> 迁移 v3：为 workflow_runs 增加 trigger_type 与 step_progress 列。

### 原 L476 · 行注释
关联代码：`let has_old_table = conn`

> 迁移 v4：把 sessersations 改名为 sessions、sessersation_id 改名为 session_id。

### 原 L515 · 行注释
关联代码：`let has_title_source = conn`

> 迁移 v6：为 sessions 增加 title_source 与 archived 列。

### 原 L531 · 行注释
关联代码：`let has_persona_id = conn`

> 迁移 v7：为 sessions 增加 persona_id 列。

### 原 L546 · 行注释
关联代码：`let has_config = conn`

> 迁移 v8：为 sessions 增加 config 列。

### 原 L559 · 行注释
关联代码：`let has_mode = conn`

> 迁移 v9：为 sessions 增加 mode、execution_status 与 active_plan_id 列。

### 原 L576 · 行注释
关联代码：`let has_project_id = conn`

> 迁移 v10：为 sessions 增加 project_id 列。

### 原 L591 · 行注释
关联代码：`let has_provider_col = conn`

> 迁移 v14：为 sessions 增加 provider 列（凭证与模型解耦后按 provider 选择）。
> 旧行留空串，运行时按模型缓存推断。

### 原 L607 · 行注释
关联代码：`let has_parent_col = conn`

> 迁移 v15：为 sessions 增加父子关系与 agent 归属。
> 旧行保持主会话语义（kind='primary'、parent_session_id 为 NULL），
> 因此升级不改变既有会话的可读性与归属。

### 原 L627 · 行注释
关联代码：`let has_tool_name = conn`

> 迁移 v12：为 messages 增加工具名，避免历史里的工具结果只能叫 "tool"。

### 原 L640 · 行注释
关联代码：`let has_task_mode = conn`

> 迁移 v15：为 sessions 增加任务模式；旧会话一律按 auto 处理。

### 原 L655 · 行注释
关联代码：`let has_subagent_brief = conn`

> 迁移 v16：为 sessions 增加子代理任务简报列；旧会话一律为 NULL。

### 原 L668 · 行注释
关联代码：`let has_git_binding = conn`

> 迁移 v17：为 sessions 增加会话 Git 绑定列；旧会话一律为 NULL。

### 原 L686 · 行注释
关联代码：`conn.execute_batch(`

> 迁移 v18：删除执行计划存储，并移除 sessions 上已废弃的两列。
> 旧库可能仍有这些表与列，按存在性判断，重复执行是空操作。

### 原 L717 · 行注释
关联代码：`conn.execute_batch(`

> 迁移 v20：彻底删除意图管理遗留的旧表与列（幂等）。
> 先删三张旧表（索引随表一起删除）；再按列存在性删除 sessions 与
> session_turn_logs 上的旧列，重复执行是空操作。

### 原 L754 · 行注释
关联代码：`pub fn insert_workflow_run(&self, run: &WorkflowRunRecord) -> Result<()> {`

> ── 工作流运行记录 ──

### 原 L756 · 文档注释
关联代码：`pub fn insert_workflow_run(&self, run: &WorkflowRunRecord) -> Result<()> {`

> 插入一条工作流运行记录；不做去重，`id` 冲突会返回数据库错误。

### 原 L766 · 文档注释
关联代码：`pub fn update_workflow_run_status(`

> 更新运行状态、步骤结果与错误信息。
> `step_results` 会被序列化为 JSON，序列化失败时写入空字符串而不是报错。
> `status == "running"` 时 `finished_at` 置 NULL，否则写入当前时间，
> 因此同一方法既能表示“开始”也能表示“结束”。

### 原 L792 · 文档注释
关联代码：`pub fn list_workflow_runs(&self, limit: i64) -> Result<Vec<WorkflowRunRecord>> {`

> 按 `started_at` 倒序列出最近的运行记录，`limit` 为硬上限。

### 原 L816 · 文档注释
关联代码：`pub fn get_workflow_run(&self, id: &str) -> Result<Option<WorkflowRunRecord>> {`

> 按 id 取运行记录；不存在时返回 `None`（不报错）。

### 原 L840 · 行注释
关联代码：`pub fn get_cached_versions(&self, rt: &str) -> Result<Vec<RuntimeVersionCache>> {`

> ── 运行时版本缓存 ──

### 原 L842 · 文档注释
关联代码：`pub fn get_cached_versions(&self, rt: &str) -> Result<Vec<RuntimeVersionCache>> {`

> 取某运行时类型的全部缓存版本，按 `version` 字符串倒序（字典序，不做语义化版本比较）。

### 原 L868 · 文档注释
关联代码：`pub fn upsert_version_cache(&self, entry: &RuntimeVersionCache) -> Result<()> {`

> 以 (`runtime_type`, `version`) 为键写入或覆盖缓存条目；自增的 `id` 列不参与。

### 原 L896 · 文档注释
关联代码：`pub fn clear_version_cache(&self, rt: &str) -> Result<()> {`

> 清空某运行时类型的版本缓存；返回后该类型没有任何缓存条目。

### 原 L905 · 行注释
关联代码：`pub fn add_bound_project(&self, path: &str, name: &str) -> Result<BoundProjectModel> {`

> ── 绑定项目 ──

### 原 L907 · 文档注释
关联代码：`pub fn add_bound_project(&self, path: &str, name: &str) -> Result<BoundProjectModel> {`

> 绑定一个本地项目目录并返回新记录。
> `path` 在库中唯一，重复绑定会返回数据库错误；新记录默认 `auto_sync = true`，
> `last_scan` 与 `requirements` 为 NULL。

### 原 L931 · 文档注释
关联代码：`pub fn list_bound_projects(&self) -> Result<Vec<BoundProjectModel>> {`

> 列出全部绑定项目，按 `updated_at` 倒序。

### 原 L954 · 文档注释
关联代码：`pub fn remove_bound_project(&self, id: &str) -> Result<()> {`

> 解除绑定；记录不存在时静默成功。

### 原 L961 · 文档注释
关联代码：`pub fn get_bound_project(&self, id: &str) -> Result<Option<BoundProjectModel>> {`

> 按 id 取绑定项目；不存在返回 `None`。

### 原 L984 · 文档注释
关联代码：`pub fn update_bound_project(&self, project: &BoundProjectModel) -> Result<()> {`

> 覆盖除 `id`/`created_at` 外的字段，并把 `updated_at` 刷新为当前时间。
> 记录不存在时静默成功（不报错）。

### 原 L1003 · 行注释
关联代码：`pub fn create_project(&self, project: &Project) -> Result<()> {`

> ── 项目增删改查 ──

### 原 L1005 · 文档注释
关联代码：`pub fn create_project(&self, project: &Project) -> Result<()> {`

> 插入项目记录；`id` 冲突会返回数据库错误。

### 原 L1021 · 文档注释
关联代码：`pub fn list_projects(&self) -> Result<Vec<Project>> {`

> 列出全部项目，按 `updated_at` 倒序。

### 原 L1041 · 文档注释
关联代码：`pub fn get_project(&self, id: &str) -> Result<Option<Project>> {`

> 按 id 取项目；不存在返回 `None`。

### 原 L1061 · 文档注释
关联代码：`pub fn delete_project(&self, id: &str) -> Result<()> {`

> 删除项目记录。不会级联处理会话，调用方应先执行 [`Self::set_sessions_project_null`]。

### 原 L1068 · 文档注释
关联代码：`pub fn set_sessions_project_null(&self, project_id: &str) -> Result<()> {`

> 把归属该项目的会话的 `project_id` 置 NULL（外键关闭，必须显式解绑）。

### 原 L1077 · 文档注释
关联代码：`pub fn get_sessions_by_project(&self, project_id: &str) -> Result<Vec<Session>> {`

> 取归属某项目的会话，按 `updated_at` 倒序。

### 原 L1219 · 行注释
关联代码：`db.conn`

> 模拟全新库/已清理旧表的库：memories 表不存在。

### 原 L1259 · 行注释
关联代码：`db.conn`

> 第一个连接持有写锁时，第二个连接应等待而不是立刻返回 SQLITE_BUSY。

### 原 L1294 · 行注释
关联代码：`conn.execute_batch(`

> 模拟旧库：意图三张表、sessions 的两列与回合日志的 intent_json 都存在且有数据。

### 原 L1335 · 行注释
关联代码：`Database::migrate_tables(&conn).unwrap();`

> 第二次执行必须是空操作。

### 原 L1425 · 行注释
关联代码：`Database::migrate_tables(&conn).unwrap();`

> 与既有迁移一致：第二次执行必须是空操作。

### 原 L1550 · 行注释
关联代码：`let child = db`

> 子会话继承父会话的 Git 绑定字段与 project_id。

### 原 L1562 · 行注释
关联代码：`db.set_session_git_binding(`

> set_session_git_binding 覆盖 4 列并可读回。

### 原 L1626 · 行注释
关联代码：`conn.execute_batch(`

> 复现 v1 重建在 INSERT 阶段失败后的现场：真实表被改名，主表只剩空壳。

### 原 L1674 · 行注释
关联代码：`conn.execute("ALTER TABLE sessions RENAME TO sessions_old", [])`

> 真实表被改名；主表保留并已写入一条新行。

### 原 L1701 · 行注释
关联代码：`conn.execute_batch(`

> 模拟 v18 之前的库：补上已废弃的两列、两张计划表与索引。

### 原 L1752 · 行注释
关联代码：`Database::migrate_tables(&conn).unwrap();`

> 与既有迁移一致：第二次执行必须是空操作。

## `crates/core/src/db/session_repo.rs`

### 原 L1 · 模块文档
关联代码：`use rusqlite::{params, OptionalExtension};`

> 会话相关的数据库操作：会话、消息、会话摘要、系统提示词与设置。
> 与其他仓储文件一样，这里的方法都是 `impl Database` 的固有方法，
> 调用方统一通过 [`Database`] 使用，无需感知文件拆分。

### 原 L15 · 文档注释
关联代码：`pub fn create_session(&self, sess: &Session) -> Result<()> {`

> 插入一个会话，字段按传入值原样写入。

### 原 L25 · 文档注释
关联代码：`pub fn create_subagent_session(`

> 为子代理创建一个子会话并落库；返回从数据库读回的行。
> 子会话 `kind = "subagent"`，继承父会话的 `project_id`，
> `provider` 与 `model_id` 由调用方按解析后的 agent 配置传入；
> `brief` 是任务简报表的 JSON 文本。

### 原 L41 · 行注释
关联代码：`let base_branch = parent.as_ref().and_then(|item| item.base_branch.clone());`

> 子会话共享父会话的分支与 worktree，不另建分支。

### 原 L76 · 文档注释
关联代码：`pub fn child_sessions(&self, parent_session_id: &str) -> Result<Vec<Session>> {`

> 按父会话 id 列出子会话，按创建时间升序。

### 原 L112 · 文档注释
关联代码：`pub fn list_sessions(&self) -> Result<Vec<Session>> {`

> 列出全部会话（含已归档），按 `updated_at` 倒序。

### 原 L148 · 文档注释
关联代码：`pub fn get_session(&self, id: &str) -> Result<Option<Session>> {`

> 按 id 取会话；不存在返回 `None`。

### 原 L184 · 文档注释
关联代码：`pub fn delete_session(&self, id: &str) -> Result<()> {`

> 删除会话及其消息、摘要和请求上下文设置（`request_ctx:<id>`）。
> 四条 DELETE 语句**没有包在事务中**：极端失败情况下可能只删掉一部分。

### 原 L211 · 文档注释
关联代码：`pub fn update_session_title(&self, id: &str, title: &str) -> Result<()> {`

> 更新标题，并把 `updated_at` 刷新为当前时间。

### 原 L220 · 文档注释
关联代码：`pub fn update_session_model(&self, id: &str, provider: &str, model_id: &str) -> Result<()> {`

> 更新使用的 provider 与模型 id，并把 `updated_at` 刷新为当前时间。

### 原 L229 · 文档注释
关联代码：`pub fn update_session_system_prompt(&self, id: &str, system_prompt: &str) -> Result<()> {`

> 更新会话级系统提示词，并把 `updated_at` 刷新为当前时间。

### 原 L238 · 文档注释
关联代码：`pub fn update_session_config(&self, id: &str, config: &str) -> Result<()> {`

> 更新会话配置 JSON 字符串，并把 `updated_at` 刷新为当前时间。

### 原 L247 · 文档注释
关联代码：`pub fn update_subagent_brief(&self, id: &str, brief: Option<&str>) -> Result<()> {`

> 覆盖子代理会话保存的任务简报 JSON；传 `None` 表示清空。

### 原 L256 · 文档注释
关联代码：`pub fn set_session_git_binding(`

> 写入会话的 Git 绑定字段，并把 `updated_at` 刷新为当前时间。

### 原 L272 · 文档注释
关联代码：`pub fn update_session_task_mode(&self, id: &str, mode: &str) -> Result<()> {`

> 更新会话任务模式（`auto` / `todo` / `dag`），不刷新 `updated_at`。

### 原 L281 · 文档注释
关联代码：`pub fn upsert_session_task_state(&self, state: &SessionTaskState) -> Result<()> {`

> 写入（或覆盖）会话当前任务表示；同一会话只保留一行。

### 原 L300 · 文档注释
关联代码：`pub fn load_session_task_state(&self, session_id: &str) -> Result<Option<SessionTaskState>> {`

> 读取会话当前任务表示；没有写过时返回 `None`。

### 原 L320 · 文档注释
关联代码：`pub fn clear_messages(&self, session_id: &str) -> Result<()> {`

> 清空会话的全部消息，并把会话的 `updated_at` 刷新为当前时间。

### 原 L333 · 行注释
关联代码：`pub fn insert_summary(&self, summary: &SessionSummary) -> Result<()> {`

> ── 会话摘要 CRUD ──

### 原 L335 · 文档注释
关联代码：`pub fn insert_summary(&self, summary: &SessionSummary) -> Result<()> {`

> 插入一条会话摘要；不校验起止消息 id 是否真实存在。

### 原 L345 · 文档注释
关联代码：`pub fn get_session_summaries(&self, session_id: &str) -> Result<Vec<SessionSummary>> {`

> 取会话的全部摘要，按 `created_at` 升序（即时间线顺序）。

### 原 L370 · 文档注释
关联代码：`pub fn get_latest_summary_end_id(&self, session_id: &str) -> Result<Option<String>> {`

> 取最近一条摘要覆盖到的最后一条消息 id；没有任何摘要时返回 `None`。

### 原 L381 · 文档注释
关联代码：`pub fn list_archivable_sessions(&self, archive_after_days: u32) -> Result<Vec<String>> {`

> 找出可归档的会话 id：未归档且 `updated_at` 早于 N 天前。仅查询，不执行归档。

### 原 L393 · 文档注释
关联代码：`pub fn set_session_archived(&self, id: &str, archived: bool) -> Result<()> {`

> 设置归档标记；不刷新 `updated_at`。

### 原 L402 · 文档注释
关联代码：`pub fn update_session_title_with_source(`

> 同时更新标题与标题来源（`title_source`），并刷新 `updated_at`。

### 原 L416 · 文档注释
关联代码：`pub fn insert_message(&self, msg: &Message) -> Result<()> {`

> 插入一条消息，并把所属会话的 `updated_at` 刷新为当前时间。
> 两条语句未包事务；且外键关闭，会话不存在时消息仍可能插入成功。

### 原 L431 · 文档注释
关联代码：`pub fn get_messages(&self, session_id: &str) -> Result<Vec<Message>> {`

> 取会话的全部消息，按 `created_at` 升序；时间戳相同的消息相对顺序由 SQLite 决定。

### 原 L454 · 文档注释
关联代码：`pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {`

> 写入或覆盖一个键值设置（upsert）。

### 原 L460 · 文档注释
关联代码：`pub fn get_setting(&self, key: &str) -> Result<Option<String>> {`

> 读取设置；键不存在返回 `None`。

### 原 L469 · 文档注释
关联代码：`pub fn get_all_settings(&self) -> Result<Vec<Setting>> {`

> 读取全部设置，**无序**：调用方不应依赖返回顺序。

### 原 L483 · 文档注释
关联代码：`pub fn create_system_prompt(&self, prompt: &SystemPrompt) -> Result<()> {`

> 插入系统提示词。若 `is_default` 为真，先清空其他默认标记；两条语句未包事务。

### 原 L496 · 文档注释
关联代码：`pub fn list_system_prompts(&self) -> Result<Vec<SystemPrompt>> {`

> 列出全部提示词，按 `created_at` 倒序。

### 原 L513 · 文档注释
关联代码：`pub fn get_system_prompt(&self, id: &str) -> Result<Option<SystemPrompt>> {`

> 按 id 取提示词；不存在返回 `None`。

### 原 L532 · 文档注释
关联代码：`pub fn delete_system_prompt(&self, id: &str) -> Result<()> {`

> 删除提示词；不存在时静默成功。

### 原 L539 · 文档注释
关联代码：`pub fn set_default_system_prompt(&self, id: &str) -> Result<()> {`

> 把指定提示词设为唯一默认（先清空所有默认标记）。
> id 不存在时不会留下任何默认项，也不报错。

### 原 L552 · 文档注释
关联代码：`pub fn get_default_system_prompt(&self) -> Result<Option<SystemPrompt>> {`

> 取默认提示词；没有默认项时返回 `None`。

## `crates/core/src/db/turn_log_repo.rs`

### 原 L1 · 模块文档
关联代码：`use rusqlite::{params, OptionalExtension};`

> 会话回合日志（`session_turn_logs`）的读写。
> 条目以 JSON 整体存在 `entries_json`：写入发生在回合结束时，查询按需
> 反序列化，不做条目级查询。方法沿用 `impl Database` 的 `&self` 模式。

### 原 L13 · 文档注释
关联代码：`pub fn insert_turn_log(&self, record: &TurnLogRecord) -> Result<()> {`

> 写入（或覆盖）一条回合日志。
> 同一 `turn_id` 重复写入是幂等的：正常流程中 `finish` 只会调用一次，
> 这里用 `INSERT OR REPLACE` 兜住极端重试。

### 原 L42 · 文档注释
关联代码：`pub fn list_turn_logs(&self, session_id: &str) -> Result<Vec<TurnLogSummary>> {`

> 列出某会话的回合摘要，按开始时间倒序（最新在前）。

### 原 L71 · 文档注释
关联代码：`pub fn get_turn_log(&self, turn_id: &str) -> Result<Option<TurnLogRecord>> {`

> 读取单个回合的完整日志；不存在时返回 `None`。

## `crates/core/src/error.rs`

### 原 L1 · 模块文档
关联代码：`use serde::Serialize;`

> 应用统一错误类型。
> 所有跨层传播的错误最终都收敛为 [`AppError`]，通过 `?` 运算符向上冒泡。

### 原 L7 · 文档注释
关联代码：`#[derive(Debug, thiserror::Error)]`

> 应用统一错误类型。
> 每个变体对应一个具体的失败来源，便于日志与排查时定位到正确的子系统。

### 原 L12 · 文档注释
关联代码：`#[error("Database error: {0}")]`

> SQLite 存储层错误。

### 原 L16 · 文档注释
关联代码：`#[error("HTTP error: {0}")]`

> HTTP 请求或响应处理错误。

### 原 L20 · 文档注释
关联代码：`#[error("Serialization error: {0}")]`

> JSON / YAML 序列化或反序列化错误。

### 原 L24 · 文档注释
关联代码：`#[error("IO error: {0}")]`

> 文件系统读写错误。

### 原 L28 · 文档注释
关联代码：`#[error("Config error: {0}")]`

> 配置加载或保存错误。

### 原 L32 · 文档注释
关联代码：`#[error("Provider error: {0}")]`

> 模型 provider 调用错误（鉴权失败、参数非法等）。

### 原 L36 · 文档注释
关联代码：`#[error("Rig error: {0}")]`

> Rig 框架内部错误。

### 原 L40 · 文档注释
关联代码：`#[error("Tool error: {0}")]`

> 工具执行错误。

### 原 L44 · 文档注释
关联代码：`#[error("Approval denied: {0}")]`

> 人工审批拒绝（或等待超时）。

### 原 L48 · 文档注释
关联代码：`#[error("Not found: {0}")]`

> 目标对象不存在。

### 原 L52 · 文档注释
关联代码：`#[error("Invalid input: {0}")]`

> 调用方传入的参数非法。

### 原 L56 · 文档注释
关联代码：`#[error("Skill error: {0}")]`

> 技能（skill）子系统错误。

### 原 L60 · 文档注释
关联代码：`#[error("Skill validation error: {0}")]`

> 技能定义校验失败。

### 原 L64 · 文档注释
关联代码：`#[error("Execution error: {0}")]`

> 任务执行错误。

### 原 L68 · 文档注释
关联代码：`#[error("Orchestrator error: {0}")]`

> 编排器（orchestrator）错误。

### 原 L72 · 文档注释
关联代码：`#[error("Worker error: {0}")]`

> Worker 执行错误。

### 原 L76 · 文档注释
关联代码：`#[error("Critic error: {0}")]`

> 评审（critic）错误。

### 原 L80 · 文档注释
关联代码：`#[error("Workspace error: {0}")]`

> 工作区（workspace）错误。

### 原 L84 · 文档注释
关联代码：`#[error("MCP error: {0}")]`

> MCP（Model Context Protocol）服务器连接或工具调用错误。
> 单独成变体而不是复用 [`AppError::Skill`]：日志里出现 `Skill`
> 会把排查者引向 `features/skills/`，而实际问题在 MCP 管理器。

### 原 L91 · 文档注释
关联代码：`#[error("Turn limit reached: {0}")]`

> 工具循环触达最大回合上限（可续跑的预算边界，而非硬失败）。

### 原 L95 · 文档注释
关联代码：`#[error("{0}")]`

> 目标会话已有一个进行中的回合（并发发送被拒绝）。
> 直接展示调用方给出的可读说明，不再加英文前缀。

### 原 L103 · 文档注释
关联代码：`fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>`

> 按纯文本序列化，供前端直接展示错误消息。

### 原 L112 · 文档注释
关联代码：`pub type Result<T> = std::result::Result<T, AppError>;`

> 本项目统一的结果类型，错误分支固定为 [`AppError`]。

### 原 L116 · 文档注释
关联代码：`pub fn is_retryable(&self) -> bool {`

> 判断该错误是否值得重试。
> 网络类故障（超时、连接重置、5xx）与 IO 错误可以重试；
> 鉴权失败、参数非法、数据层错误重试无意义。

### 原 L123 · 行注释
关联代码：`if e.is_timeout() || e.is_connect() || e.is_request() {`

> 超时、连接失败或请求发送失败都可以重试

### 原 L127 · 行注释
关联代码：`if let Some(status) = e.status() {`

> 服务端错误（5xx）可以重试

### 原 L131 · 行注释
关联代码：`true`

> 其余网络层错误也视为可重试

### 原 L134 · 行注释
关联代码：`AppError::Provider(_) => false,`

> 鉴权/参数错误重试无意义

### 原 L156 · 文档注释
关联代码：`pub fn code(&self) -> i64 {`

> 稳定的错误码，供 IPC / JSON-RPC 层映射。

## `crates/core/src/events.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Mutex;`

> 事件出口抽象。
> 业务层（`agent` / `features`）只认识 [`EventSink`]，不认识 Tauri。
> 桌面端用 `TauriEventSink` 转发成 `app.emit`，独立服务端用协议事件泵，
> 测试用 [`RecordingSink`]。

### 原 L9 · 文档注释
关联代码：`pub type SinkEvent = (String, Option<String>, Option<String>, serde_json::Value);`

> 一条待投递的事件。

### 原 L12 · 文档注释
关联代码：`pub trait EventSink: Send + Sync {`

> 事件出口。
> `session_id` / `turn_id` 是 Phase B 的事件路由与补发所需的归属信息，
> 单进程阶段可以为 `None`。

### 原 L17 · 文档注释
关联代码：`fn emit(`

> 投递一条事件。实现方不得 panic，也不得阻塞调用线程。

### 原 L27 · 文档注释
关联代码：`#[derive(Default)]`

> 测试替身：把事件留在内存里。

### 原 L34 · 文档注释
关联代码：`pub fn events(&self) -> Vec<SinkEvent> {`

> 取出已记录的事件（克隆一份，不消费）。

### 原 L63 · 文档注释
关联代码：`pub fn emit_serde<T: serde::Serialize>(`

> 序列化后投递；序列化失败只记日志，不影响调用方。
> 迁移期调用点大量是「把已有结构体推给前端」，用这个避免每处重复
> `to_value` + 错误分支。

## `crates/core/src/ipc.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 前后端 IPC 通信的数据结构。
> 这些类型经 Tauri 的 `invoke` 与 `emit` 在前后端之间传递，
> 属于对外契约——改动字段需要考虑前端兼容性。

### 原 L9 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 流式响应的一个增量片段。
> 前端 `crates/desktop/frontend/src/types/index.ts` 中的 `StreamChunk` 与之对应。

### 原 L14 · 文档注释
关联代码：`pub content: String,`

> 本片段的文本内容；纯事件通知时为空串。

### 原 L16 · 文档注释
关联代码：`pub done: bool,`

> 是否为流结束标记。

### 原 L18 · 文档注释
关联代码：`pub tool_calls: Option<Vec<ToolCallEvent>>,`

> 本片段携带的工具调用事件；无工具事件时为 `None`。

### 原 L20 · 文档注释
关联代码：`#[serde(skip_serializing_if = "Option::is_none")]`

> 当前阶段标识（如 `thinking` / `executing_tool` / `completed`），无阶段变化时为 `None`。

### 原 L23 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 所属会话标识；用于前端按会话归集流式片段，未知时为 `None`。

### 原 L28 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 一次工具调用的状态事件。
> 前端按 `status` 区分渲染样式（`calling` / `completed` / `failed`）。

### 原 L33 · 文档注释
关联代码：`pub id: String,`

> 工具调用 id，与模型侧的调用 id 对应。

### 原 L35 · 文档注释
关联代码：`pub name: String,`

> 工具名称。

### 原 L37 · 文档注释
关联代码：`pub status: String,`

> 调用状态：`calling` / `completed` / `failed`。

### 原 L39 · 文档注释
关联代码：`pub result: Option<String>,`

> 工具返回内容；尚未返回时为 `None`。

### 原 L41 · 文档注释
关联代码：`#[serde(default)]`

> 工具是否执行失败。
> 来自 Rig 的 `ToolResult::is_error`，此前项目丢弃了该字段，
> 导致工具失败被一律上报为 `completed`。
> 带 `#[serde(default)]` 以兼容不认识该字段的旧前端。

### 原 L48 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 模型给出的参数；仅 `calling` 事件携带。

### 原 L57 · 文档注释
关联代码：`fn chunk_with_session(session_id: Option<&str>) -> StreamChunk {`

> 构造一个只带会话标识的测试用 chunk。

## `crates/core/src/keychain.rs`

### 原 L1 · 模块文档
关联代码：`use keyring::{Entry, Error};`

> 基于操作系统钥匙串的 API Key 安全存储。
> 真实钥匙串不可用时（CI、无头环境等），读取会返回 `Ok(None)`、
> 写入与删除会返回错误，由上层决定是否退回明文配置。

### 原 L10 · 文档注释
关联代码：`pub fn store_api_key(model_id: &str, api_key: &str) -> Result<(), String> {`

> 把某个模型的 API Key 写入操作系统钥匙串，覆盖同名旧值。

### 原 L19 · 文档注释
关联代码：`pub fn get_api_key(model_id: &str) -> Result<Option<String>, String> {`

> 从操作系统钥匙串读取 API Key。
> 未存储或钥匙串不可用时返回 `Ok(None)`，这两种情况都不视为错误。

### 原 L34 · 文档注释
关联代码：`pub fn delete_api_key(model_id: &str) -> Result<(), String> {`

> 删除某个模型的 API Key；不存在或钥匙串不可用时静默成功（幂等）。

### 原 L38 · 行注释
关联代码：`Err(_) => return Ok(()),`

> 没有可删除的内容

### 原 L45 · 文档注释
关联代码：`pub fn resolve_api_key(model_id: &str, fallback: &str) -> String {`

> 解析某个模型最终使用的 API Key。
> 优先使用传入的明文 `fallback`；它为空时才查操作系统钥匙串。
> 两者都取不到时返回空串，调用方需自行判断是否可用。

### 原 L56 · 文档注释
关联代码：`const PROVIDER_PREFIX: &str = "provider:";`

> provider 级钥匙串键前缀，与旧的按模型 id 存储区分。

### 原 L59 · 文档注释
关联代码：`pub fn delete_provider_key(provider_id: &str) -> Result<(), String> {`

> 删除 provider 级 API Key；不存在或钥匙串不可用时静默成功（幂等）。

### 原 L64 · 文档注释
关联代码：`pub fn store_provider_key(provider_id: &str, api_key: &str) -> Result<(), String> {`

> 把 provider 的 API Key 写入钥匙串（键 = `provider:<id>`）。

### 原 L69 · 文档注释
关联代码：`pub fn resolve_provider_key(`

> 解析 provider 最终使用的 API Key。
> 优先级：provider 键 → 旧 `legacy_model_id` 键 → 明文 `fallback`。
> keychain 不可用时静默跳过，返回 fallback（可能为空串）。

### 原 L100 · 行注释
关联代码：`assert_eq!(`

> 无对应钥匙串条目（无权限/无条目）时退回明文 fallback，不 panic。

## `crates/core/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod clarify;`

> 基础设施层：错误、IPC 数据契约、事件出口、数据库与加密工具。
> 本 crate 不依赖任何其他项目内 crate，也不依赖 tauri——
> 上层（runtime / llm / agent / features / server / desktop）都可以引用它。

## `crates/core/src/llm_trace.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> LLM 原文留痕出口。
> 上层（api / agent / llm）在每次调用模型前后，把请求与响应组装成
> [`LlmTraceRecord`] 交给 [`LlmTraceSink`]；实现方负责缓冲/落库/推送，
> 调用方只投递。用 trait 而不是具体类型，避免下层 crate 反向依赖 api。

### 原 L13 · 文档注释
关联代码：`pub trait LlmTraceSink: Send + Sync {`

> LLM 原文留痕出口：实现方负责缓冲与持久化，调用方只投递。

### 原 L15 · 文档注释
关联代码：`fn record(&self, rec: LlmTraceRecord);`

> 记录一次 LLM 子调用。实现方应尽量非阻塞。

### 原 L19 · 文档注释
关联代码：`#[derive(Clone)]`

> 传给下层调用的上下文：谁在记录 + 属于哪个回合/阶段。

### 原 L22 · 文档注释
关联代码：`pub sink: Arc<dyn LlmTraceSink>,`

> 投递出口。

### 原 L24 · 文档注释
关联代码：`pub turn_id: String,`

> 所属回合。

### 原 L26 · 文档注释
关联代码：`pub session_id: String,`

> 所属会话。

### 原 L28 · 文档注释
关联代码：`pub stage: String,`

> 当前阶段（route/plan/execute/...）。

### 原 L33 · 文档注释
关联代码：`pub fn child(&self, stage: &str) -> Self {`

> 派生一个阶段不同的子上下文，共享同一出口与回合。

### 原 L43 · 文档注释
关联代码：`pub fn record_ok(`

> 记录一次成功调用：请求/响应对象按 JSON 原文投递。
> `model_id` 由调用方给出（下层拿不到时可传 `None`）；`started_at` 是调用
> 开始时间，`elapsed_ms` 由调用方计时。

### 原 L66 · 文档注释
关联代码：`pub fn record_err(`

> 记录一次失败调用：响应位置留空，错误信息单独存。

### 原 L86 · 文档注释
关联代码：`pub fn record_round(`

> 记录一次工具轮次（由流事件重建，没有原始字节）。
> 与 [`Self::record_ok`] 的差别：`round` 带轮次序号，`elapsed_ms` 可为空
> （重建无法精确计时），响应里带 `reconstructed: true` 由调用方标注。

### 原 L118 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 底层投递：补齐 id / 回合 / 阶段后交给 sink。

### 原 L177 · 行注释
关联代码：`child.sink.record(LlmTraceRecord {`

> 共享同一出口：经由 child 投递会命中原 sink。

## `crates/core/src/prompts/frontmatter.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 极简 frontmatter 解析：只认 `---` 包围的 `key: value` 行。

### 原 L5 · 文档注释
关联代码：`pub fn parse(text: &str) -> Option<(BTreeMap<String, String>, String)> {`

> 解析 frontmatter，返回（字段表，正文）。缺少合法头或未闭合时返回 `None`。

## `crates/core/src/prompts/ids.rs`

### 原 L1 · 模块文档
关联代码：`pub const TASK_PROTOCOL_COMMON: &str = "task_protocol.common";`

> 提示词 id 常量。代码只引用这里，正文在同目录 `builtin/` 下。

### 原 L30 · 文档注释
关联代码：`pub const ALL: &[&str] = &[`

> 全部已知 id；新增 id 必须同时加内置文件（有覆盖测试）。

## `crates/core/src/prompts/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod frontmatter;`

> 提示词正文：内置默认写在 `builtin/**/*.md`，代码只引用 [`ids`] 里的常量。

### 原 L12 · 文档注释
关联代码：`const BUILTIN_SOURCES: &[&str] = &[`

> 内置提示词正文（编译期嵌入，用户层不可删除）。

### 原 L42 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]`

> 提示词分类；关键类别拒绝保存空白正文。

### 原 L83 · 文档注释
关联代码：`pub fn is_critical(&self) -> bool {`

> 关键类别：正文空白或只剩占位符时拒绝保存。

### 原 L97 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq)]`

> 生效正文的来源层。

### 原 L122 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 一份提示词文档。

### 原 L133 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`

> 覆盖写入的目标层。

### 原 L167 · 文档注释
关联代码：`#[derive(Debug, Default, Clone)]`

> 内置默认 + 生效正文；`invalid` 记录被忽略的覆盖文件 id。

### 原 L175 · 文档注释
关联代码：`pub fn load(global_root: Option<&Path>, project_root: Option<&Path>) -> Self {`

> 按「内置 → 全局 → 项目」加载。

### 原 L200 · 文档注释
关联代码：`pub fn get(&self, id: &str) -> &str {`

> 取生效正文；内置缺失时返回空串并告警。

### 原 L215 · 文档注释
关联代码：`pub fn docs(&self) -> Vec<&PromptDoc> {`

> 全部生效文档，按分类与 id 排序。

### 原 L280 · 文档注释
关联代码：`pub type PromptStore = Arc<RwLock<Arc<PromptCatalog>>>;`

> 共享的当前快照句柄：读侧只做一次 Arc clone。

### 原 L290 · 文档注释
关联代码：`pub fn snapshot(store: &PromptStore) -> Arc<PromptCatalog> {`

> 取当前快照；锁中毒时取回内部值，避免读侧 panic。

### 原 L298 · 文档注释
关联代码：`pub fn builtin_catalog() -> Arc<PromptCatalog> {`

> 只有内置默认的快照，供测试与无 AppState 的场景使用。

### 原 L307 · 文档注释
关联代码：`pub fn is_placeholder_body(body: &str) -> bool {`

> 正文只剩空白或纯 `{{...}}` 占位时视为无效。

### 原 L325 · 文档注释
关联代码：`pub fn save_override(`

> 写入覆盖文件，返回路径；关键类别拒绝空白正文。

### 原 L363 · 文档注释
关联代码：`pub fn reset_override(`

> 删除单个覆盖文件；返回是否真的删掉了。

### 原 L390 · 文档注释
关联代码：`pub fn reset_all(`

> 清空某一层的全部覆盖文件；返回删除数量。

## `crates/core/src/task_mode.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 会话任务模式：LLM 自主选择（auto）、线性清单（todo）或依赖图（dag）。

### 原 L5 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]`

> 会话任务表示与调度模式。

### 原 L9 · 文档注释
关联代码：`#[default]`

> 由模型在本回合使用清单。

### 原 L12 · 文档注释
关联代码：`Todo,`

> 强制线性状态机任务清单。

### 原 L14 · 文档注释
关联代码：`Dag,`

> 基于依赖图调度执行。

### 原 L19 · 文档注释
关联代码：`pub fn as_str(self) -> &'static str {`

> 稳定的对外字符串（与数据库、IPC 取值一致）。

### 原 L28 · 文档注释
关联代码：`pub fn parse(value: &str) -> Option<Self> {`

> 解析数据库或 IPC 传入的值；非法值返回 `None`。

## `crates/core/src/tool_names.rs`

### 原 L1 · 模块文档
关联代码：`pub const SHELL: &str = "shell";`

> 内置工具名常量：策略判定与注册表特判统一引用，避免硬编码字面量漂移。

### 原 L3 · 文档注释
关联代码：`pub const SHELL: &str = "shell";`

> shell 执行工具。

### 原 L5 · 文档注释
关联代码：`pub const SHELL_OUTPUT: &str = "shell_output";`

> 后台 shell 输出查询工具。

### 原 L7 · 文档注释
关联代码：`pub const SHELL_KILL: &str = "shell_kill";`

> 后台 shell 终止工具。

### 原 L9 · 文档注释
关联代码：`pub const ASK_USER: &str = "ask_user";`

> 向用户澄清提问的工具（自带交互通道，无需再审批）。

### 原 L11 · 文档注释
关联代码：`pub const SUBAGENT: &str = "subagent";`

> 子代理委派工具。

### 原 L13 · 文档注释
关联代码：`pub const TODO_WRITE: &str = "todo_write";`

> 线性任务清单工具。

### 原 L15 · 文档注释
关联代码：`pub const READ: &str = "read";`

> 读取文件工具。

### 原 L17 · 文档注释
关联代码：`pub const WRITE: &str = "write";`

> 写入文件工具。

### 原 L19 · 文档注释
关联代码：`pub const EDIT: &str = "edit";`

> 编辑文件工具。

### 原 L21 · 文档注释
关联代码：`pub const LIST: &str = "list";`

> 列出目录工具。

### 原 L23 · 文档注释
关联代码：`pub const DELETE: &str = "delete";`

> 删除文件工具。

### 原 L25 · 文档注释
关联代码：`pub const MOVE: &str = "move";`

> 移动文件工具。

### 原 L27 · 文档注释
关联代码：`pub const SEARCH: &str = "search";`

> 搜索文件内容工具。

### 原 L29 · 文档注释
关联代码：`pub const PROJECT_OVERVIEW: &str = "project_overview";`

> 项目概况工具。

### 原 L31 · 文档注释
关联代码：`pub const FETCH: &str = "fetch";`

> 网络抓取工具。

### 原 L33 · 文档注释
关联代码：`pub const NOW: &str = "now";`

> 当前时间工具。

### 原 L35 · 文档注释
关联代码：`pub const TOOLCHAIN_STATUS: &str = "toolchain_status";`

> 工具链状态工具。

### 原 L37 · 文档注释
关联代码：`pub const REMEMBER: &str = "remember";`

> 长期记忆写入工具。

## `crates/core/src/util.rs`

### 原 L1 · 模块文档
关联代码：`pub fn truncate_chars(s: &str, max_chars: usize) -> &str {`

> 通用工具函数。
> 这里放与具体业务无关、但被多层共享的小工具。
> 约束：`core` 层不得引用 `llm|agent|features|app|runtime`。

### 原 L6 · 文档注释
关联代码：`pub fn truncate_chars(s: &str, max_chars: usize) -> &str {`

> 按字符数截断字符串，保证不会切断 UTF-8 多字节字符。
> 与 `&s[..s.len().min(n)]` 的区别：后者按**字节**切片，当切口落在多字节字符
> （例如中文，一个字符 3 字节）中间时会 panic。本应用的大模型输出经常包含中文，
> 因此所有「截取预览」类场景都必须走这个函数。
> # 参数
> * `s` —— 待截断的字符串
> * `max_chars` —— 最多保留的字符数（不是字节数）
> # 示例
> use agent_core::util::truncate_chars;
> // 中文按字符计数，不会 panic
> assert_eq!(truncate_chars("你好世界", 2), "你好");
> // 字符串比上限短时原样返回
> assert_eq!(truncate_chars("ab", 10), "ab");

### 原 L34 · 文档注释
关联代码：`pub fn extract_abs_paths(command: &str) -> Vec<std::path::PathBuf> {`

> 提取命令串中出现的绝对路径（Windows 盘符形式与 Unix `/...` 起始形式）。

### 原 L54 · 行注释
关联代码：`let is_abs = p.is_absolute() || s.starts_with('/');`

> Windows 下 `/usr/...` 不算 absolute，但本函数刻意把它也算进来
> （shell 命令里的 Unix 绝对路径）。

### 原 L72 · 行注释
关联代码：`assert_eq!(truncate_chars("你好世界", 2), "你好");`

> "你好" 占 6 字节，按字节切会切出半个字符

## `crates/core/src/workflow_models.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 工作流定义的序列化模型（共享底层，供 agent 与 features 复用）。
> 这些类型直接对应 YAML 结构：`trigger` 与 `steps` 用 `type` 字段做标签
> 区分，缺省值由 serde 默认函数补齐，使最小配置也能解析。

### 原 L10 · 文档注释
关联代码：`#[derive(Debug, Clone, Default, Serialize, Deserialize)]`

> 工作流的触发方式。
> 缺省为手动触发；`cron` 与 `file_watch` 目前只做描述，调度由外部完成。

### 原 L16 · 文档注释
关联代码：`#[default]`

> 手动运行。

### 原 L19 · 文档注释
关联代码：`Cron { schedule: String },`

> 按 cron 表达式定时触发。

### 原 L21 · 文档注释
关联代码：`FileWatch { path: String, pattern: String },`

> 监听指定路径的文件变化触发。

### 原 L25 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一条工作流定义，对应一个 YAML 文件。

### 原 L28 · 文档注释
关联代码：`pub name: String,`

> 工作流名称，作为运行记录里的标识。

### 原 L30 · 文档注释
关联代码：`#[serde(default)]`

> 面向用户的说明，缺省为空。

### 原 L33 · 文档注释
关联代码：`#[serde(default)]`

> 触发方式，缺省为手动。

### 原 L36 · 文档注释
关联代码：`#[serde(default)]`

> 顺序执行的步骤列表。

### 原 L41 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 单个步骤的定义，用 `type` 字段区分三类步骤。

### 原 L45 · 文档注释
关联代码：`ToolCall {`

> 调用一个已注册的工具。

### 原 L47 · 文档注释
关联代码：`id: String,`

> 步骤 id，用于后续步骤引用其结果。

### 原 L49 · 文档注释
关联代码：`tool: String,`

> 工具名。

### 原 L51 · 文档注释
关联代码：`#[serde(default)]`

> 工具参数，字符串值支持模板渲染。

### 原 L54 · 文档注释
关联代码：`#[serde(default)]`

> 重试配置；缺省表示只执行一次。

### 原 L57 · 文档注释
关联代码：`#[serde(default = "default_on_error")]`

> 重试耗尽后的行为：`fail`（默认）或 `skip`。

### 原 L60 · 文档注释
关联代码：`#[serde(default)]`

> 单次尝试的超时秒数；缺省不设超时。

### 原 L64 · 文档注释
关联代码：`LlmCall {`

> 调用 LLM 生成一段文本。

### 原 L66 · 文档注释
关联代码：`id: String,`

> 步骤 id。

### 原 L68 · 文档注释
关联代码：`#[serde(default)]`

> 用户提示词，支持模板渲染。

### 原 L71 · 文档注释
关联代码：`#[serde(default)]`

> 模型 id；缺省使用 provider 注册表的默认模型。

### 原 L74 · 文档注释
关联代码：`#[serde(default)]`

> 系统提示词。

### 原 L77 · 文档注释
关联代码：`#[serde(default)]`

> 生成 token 上限（当前引擎未使用）。

### 原 L80 · 文档注释
关联代码：`#[serde(default)]`

> 采样温度（当前引擎未使用）。

### 原 L83 · 文档注释
关联代码：`#[serde(default)]`

> 重试配置。

### 原 L86 · 文档注释
关联代码：`#[serde(default = "default_on_error")]`

> 重试耗尽后的行为。

### 原 L89 · 文档注释
关联代码：`#[serde(default)]`

> 单次尝试的超时秒数。

### 原 L93 · 文档注释
关联代码：`Condition {`

> 计算一个布尔条件，可选提前结束工作流。

### 原 L95 · 文档注释
关联代码：`id: String,`

> 步骤 id。

### 原 L97 · 文档注释
关联代码：`condition: String,`

> 条件表达式，渲染后按真假值字符串判断。

### 原 L99 · 文档注释
关联代码：`#[serde(default = "default_on_false")]`

> 条件为假时的行为：`end`（默认）结束工作流，其他值继续。

### 原 L105 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 步骤的重试策略。

### 原 L108 · 文档注释
关联代码：`pub max: u32,`

> 最大尝试次数。

### 原 L110 · 文档注释
关联代码：`#[serde(default = "default_retry_delay")]`

> 两次尝试之间的等待秒数。

### 原 L125 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 推送给前端的单步执行进度。

### 原 L128 · 文档注释
关联代码：`pub step_id: String,`

> 步骤 id。

### 原 L130 · 文档注释
关联代码：`pub status: String,`

> 状态字符串：`running` / `completed` / `failed`。

### 原 L132 · 文档注释
关联代码：`pub duration_ms: Option<u64>,`

> 已耗时毫秒数，运行中为空。

### 原 L134 · 文档注释
关联代码：`pub error: Option<String>,`

> 失败原因。

### 原 L136 · 文档注释
关联代码：`pub result_summary: Option<String>,`

> 结果摘要，仅成功时有值。

### 原 L142 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 前端工作流列表项，聚合定义与最近一次运行信息。

### 原 L145 · 文档注释
关联代码：`pub name: String,`

> 工作流名称。

### 原 L147 · 文档注释
关联代码：`pub description: String,`

> 工作流说明。

### 原 L149 · 文档注释
关联代码：`pub step_count: usize,`

> 步骤数量。

### 原 L151 · 文档注释
关联代码：`pub file_path: String,`

> YAML 文件路径。

### 原 L153 · 文档注释
关联代码：`pub trigger: String,`

> 触发方式的展示文本。

### 原 L155 · 文档注释
关联代码：`pub next_run_at: Option<String>,`

> 下次运行时间（当前未计算）。

### 原 L157 · 文档注释
关联代码：`pub last_run_status: Option<String>,`

> 最近一次运行状态。

### 原 L159 · 文档注释
关联代码：`pub last_run_at: Option<String>,`

> 最近一次运行时间。

### 原 L164 · 文档注释
关联代码：`pub fn render_template(`

> 渲染 `{{ steps.<id>.result }}`、`{{ vars.<key> }}`、
> `{{ secrets.<key> }}` 三类占位符。
> 只做字面替换：未知占位符原样保留，值按字符串直接拼接，不做转义。

## `crates/core/src/workflow_scanner.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> 工作流文件扫描。
> 在固定用户目录下扫描 `*.yaml` / `*.yml`，解析为 [`WorkflowDef`]。
> 单个文件的读取或解析失败只记日志并跳过，不影响其他工作流。
> 实现放在 core 层，供 `agent`（orchestrator）与 `features`（workflow）共用，
> 避免两个上层 crate 各自维护一份相同扫描逻辑。

### 原 L14 · 文档注释
关联代码：`const PIPELINE_DIRS: &[&str] = &[".config/agent/workflows"];`

> 相对用户主目录的工作流目录。

### 原 L17 · 文档注释
关联代码：`pub fn scan_workflow_files() -> Result<Vec<(PathBuf, WorkflowDef)>> {`

> 扫描标准目录下的工作流 YAML 文件，返回路径与解析后的定义。

### 原 L58 · 文档注释
关联代码：`fn is_workflow_file(path: &Path) -> bool {`

> 只接受 `.yaml` / `.yml` 扩展名。

### 原 L66 · 文档注释
关联代码：`pub fn list_workflows() -> Result<Vec<WorkflowInfo>> {`

> 扫描并转换为界面展示用的 [`WorkflowInfo`]。
