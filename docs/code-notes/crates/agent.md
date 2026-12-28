# 代码说明：agent

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/agent/src/agents_catalog/agent_def.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 运行时可配置的 agent 定义与目录。
> 内置 [`AgentProfile`](crate::agents_catalog::profile::AgentProfile) 只作为种子；
> 运行时以本模块的 owned 类型与 [`AgentCatalog`] 为唯一查询入口，支持从
> Markdown 文件加载并覆盖内置项。

### 原 L14 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> agent 的接入方式。

### 原 L18 · 文档注释
关联代码：`Primary,`

> 只能作为会话主 agent。

### 原 L20 · 文档注释
关联代码：`Subagent,`

> 只能被子代理工具启动。

### 原 L22 · 文档注释
关联代码：`All,`

> 两者皆可。

### 原 L26 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> 权限规则的效果。

### 原 L36 · 文档注释
关联代码：`pub fn as_str(self) -> &'static str {`

> 稳定的对外字符串（与 frontmatter 的取值一致）。

### 原 L46 · 文档注释
关联代码：`#[derive(Debug, Clone, Default, PartialEq, Eq)]`

> agent 定义的来源。

### 原 L55 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 模型覆盖。

### 原 L64 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 一条权限规则；`action`/`resource` 支持 `*` 与简单 glob。

### 原 L72 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`

> 一个 agent 的完整定义。

### 原 L83 · 文档注释
关联代码：`#[serde(default)]`

> 注入该角色回合/节点的技能附录（已安装 skill 名称）。

### 原 L86 · 文档注释
关联代码：`#[serde(default)]`

> 声明该角色使用的 MCP 服务器名（执行期收窄后续实现）。

### 原 L103 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 执行期使用的已解析 agent。

### 原 L109 · 文档注释
关联代码：`#[derive(Debug, Default, Clone)]`

> agent 目录：id → 已解析定义。

### 原 L116 · 文档注释
关联代码：`pub fn from_defs(defs: Vec<AgentDef>) -> Self {`

> 按顺序合并定义；同一 id 后到覆盖先到。

### 原 L125 · 文档注释
关联代码：`pub fn get(&self, id: &str) -> Option<&ResolvedAgent> {`

> 按 id 查找；大小写不敏感。

### 原 L137 · 文档注释
关联代码：`pub fn visible_subagents(&self) -> Vec<(&str, &str)> {`

> 可被模型启动的子代理：排除 `primary`、`hidden`、`disabled`。

### 原 L150 · 文档注释
关联代码：`pub fn entries(&self) -> Vec<&ResolvedAgent> {`

> 全部已解析定义，按 id 升序（`BTreeMap` 天然有序）。

### 原 L155 · 文档注释
关联代码：`pub fn builtin_seeds() -> Vec<AgentDef> {`

> 内置角色转成的种子定义；文件定义可按同 id 覆盖。

## `crates/agent/src/agents_catalog/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod agent_def;`

> agent 目录与角色元数据：定义、角色配置与产出 schema。
> 这里只保留被角色目录、人设与提示词引用的配置元数据，不包含旧执行实现。

### 原 L11 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]`

> 角色可承接的 worker 类型，用于角色配置与目录展示。

### 原 L25 · 文档注释
关联代码：`pub fn as_str(&self) -> &'static str {`

> 返回用于日志与持久化的稳定字符串标识。

## `crates/agent/src/agents_catalog/output.rs`

### 原 L1 · 模块文档
关联代码：`use serde_json::{json, Value};`

> 角色产出的固定 metadata schema 与上游上下文渲染。
> 约定：
> - 角色回答末尾以 ` ```metadata ` 围栏块返回符合 `output_schema` 的 JSON；
> - [`build_metadata`] 把它包装成 `{schema_version, role, <根字段>: payload}`；
> - 模型没有按约定返回时根字段为 `null`，只记 warn，不中断任务。

### 原 L12 · 文档注释
关联代码：`pub const METADATA_SCHEMA_VERSION: &str = "1";`

> metadata 的格式版本；字段语义变化时必须递增。

### 原 L15 · 文档注释
关联代码：`const METADATA_FENCE_LANG: &str = "metadata";`

> metadata 围栏块的语言标记。

### 原 L18 · 文档注释
关联代码：`pub fn schema_root(profile: &AgentProfile) -> &str {`

> 从角色的 `output_schema` 推导根字段名。
> 例：`files_changed[{path,kind,summary}]` → `files_changed`；没有任何结构
> 时回落到 `output`。

### 原 L37 · 文档注释
关联代码：`pub fn metadata_instruction(profile: &AgentProfile) -> String {`

> 角色系统提示的产出约定：要求模型以围栏块返回 metadata。

### 原 L53 · 文档注释
关联代码：`fn is_metadata_fence(line: &str) -> bool {`

> 判断一行是否是 metadata 围栏块的起始行（支持 ```metadata 与 ```json metadata）。

### 原 L67 · 文档注释
关联代码：`fn is_closing_fence(line: &str) -> bool {`

> 判断一行是否是围栏块的结束行。

### 原 L72 · 文档注释
关联代码：`pub fn split_metadata(content: &str) -> (String, Option<Value>) {`

> 从回答中截出 metadata 围栏块，返回「去掉块的正文 + 解析后的 payload」。
> 多个围栏块时只取第一个 metadata 块；解析失败按「没有 metadata」处理。

### 原 L106 · 行注释
关联代码：`if in_block {`

> 未闭合的围栏块不当作 metadata，保留原文，避免吞掉正常内容。

### 原 L118 · 文档注释
关联代码：`pub fn build_metadata(profile: &AgentProfile, payload: Option<Value>) -> Value {`

> 把角色产出包装成固定 schema 的 metadata。
> 缺失或无法解析的 payload 记为 `null` 并记 warn，保证下游始终能读到
> `schema_version` 与 `role`。

### 原 L131 · 行注释
关联代码：`let payload = payload.map(|value| match value {`

> 约定是 `{"<root>": ...}`；模型偶尔直接给根值，这里容错地按原样收下。

### 原 L144 · 文档注释
关联代码：`pub fn context_prompt(context: Option<&Value>, summary: Option<&str>) -> Option<String> {`

> 渲染上游上下文：结构化 metadata 的 JSON + 可选文本摘要。
> 两者都为空时返回 `None`，调用方据此避免注入空段落。

### 原 L240 · 行注释
关联代码：`let metadata = build_metadata(&EXPLORER, Some(json!([{"path": "lib.rs"}])));`

> 模型没按围栏约定包根字段时，按原样收下而不是丢掉。

## `crates/agent/src/agents_catalog/profile.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 角色配置：按职责定义子 agent 的工具、产出、并发与评审契约。
> 角色是配置而不是新类型：`AgentProfile` 复用现有 [`WorkerKind`]，把
> 「谁来做、能用什么工具、产出什么、能不能并行」集中到一张静态表里。
> 工具交集由 [`effective_tools`] 统一计算，避免每条路径各写一份。

### 原 L13 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> 并发类别：决定调度器能否把节点放进同一批并行执行。

### 原 L17 · 文档注释
关联代码：`ReadParallel,`

> 只读角色，可与其他只读节点并发。

### 原 L19 · 文档注释
关联代码：`WriteSerial,`

> 有副作用的角色，必须串行执行。

### 原 L21 · 文档注释
关联代码：`Exclusive,`

> 独占角色（如规划），执行期间不允许其他节点并行。

### 原 L25 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> 模型档位：规划与评审用强模型，执行可用快模型。

### 原 L33 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy)]`

> 一个角色的静态配置。

### 原 L36 · 文档注释
关联代码：`pub name: &'static str,`

> 稳定的角色名，用于日志与配置引用。

### 原 L38 · 文档注释
关联代码：`pub kinds: &'static [WorkerKind],`

> 可承接的 worker 类型；主角色在首位。

### 原 L40 · 文档注释
关联代码：`pub prompt_id: &'static str,`

> 角色身份提示词 id；正文在提示词目录，不包含具体任务指令。

### 原 L42 · 文档注释
关联代码：`pub tools: &'static [&'static str],`

> 角色能力边界；实际可用工具还要与会话上限取交集。

### 原 L44 · 文档注释
关联代码：`pub output_schema: &'static str,`

> 结构化产出的 schema 名。

### 原 L46 · 文档注释
关联代码：`pub concurrency: ConcurrencyClass,`

> 并发类别。

### 原 L48 · 文档注释
关联代码：`pub review_rubric: &'static [&'static str],`

> 评审维度；Critic 按角色 rubric 评审。

### 原 L50 · 文档注释
关联代码：`pub model_tier: ModelTier,`

> 默认模型档位。

### 原 L52 · 文档注释
关联代码：`pub max_rounds: u8,`

> 单节点最大评审/重试轮数。

### 原 L56 · 文档注释
关联代码：`pub const PLANNER: AgentProfile = AgentProfile {`

> 规划角色：拆解目标、选角色、建 DAG、汇总；不直接操作文件。

### 原 L69 · 文档注释
关联代码：`pub const EXPLORER: AgentProfile = AgentProfile {`

> 探索角色：定位代码、读取证据；只读。

### 原 L82 · 文档注释
关联代码：`pub const EDITOR: AgentProfile = AgentProfile {`

> 编辑角色：按计划改文件；有副作用，必须串行并审批。

### 原 L99 · 文档注释
关联代码：`pub const RUNNER: AgentProfile = AgentProfile {`

> 执行角色：跑测试/构建/git；有副作用，必须串行并审批。

### 原 L112 · 文档注释
关联代码：`pub const REVIEWER: AgentProfile = AgentProfile {`

> 评审角色：对照目标审查改动；只读。

### 原 L125 · 文档注释
关联代码：`pub const RESEARCHER: AgentProfile = AgentProfile {`

> 研究角色：外部资料与记忆召回；只读。

### 原 L138 · 文档注释
关联代码：`pub const BUILTIN_PROFILES: &[AgentProfile] =`

> 全部内置角色。

### 原 L142 · 文档注释
关联代码：`pub fn effective_tools(`

> 计算节点真正可用的工具：角色边界与会话上限的交集。
> 语义：
> - `None` 表示会话层不限制，不参与收窄；
> - 角色恒有工具集，因此返回值恒为 `Some`；
> - 交集为空时返回 `Some(vec![])`，调用方按「无工具」执行并记录告警，
>   不得静默放行。

### 原 L167 · 行注释
关联代码：`if effective.is_empty() && session_ceiling.is_some() {`

> 上限存在但交集为空时必须告警，调用方按「无工具」执行。

### 原 L178 · 文档注释
关联代码：`pub fn by_name(name: &str) -> Option<&'static AgentProfile> {`

> 按角色名或 worker 类型名查找内置角色。
> 角色名优先；worker 类型名（如 "code_explorer"）只在唯一对应一个角色时
> 生效——`thinker` 同时对应 Planner 与 Reviewer，属于歧义，返回 `None`，
> 由调用方记录告警并保留原上限。

### 原 L206 · 文档注释
关联代码：`pub fn effective_tools_for_role(`

> 解析角色名并计算该角色可用的工具。
> 未知或歧义角色不静默放行：记录告警后保留传入的上限。交集为空同样记录
> 告警，并按「无任何工具」返回——不得静默扩权。

### 原 L219 · 行注释
关联代码：`effective_tools(profile, session_ceiling)`

> 空交集的告警在 `effective_tools` 内统一记录，这里不再重复。

### 原 L244 · 行注释
关联代码：`assert!(RUNNER.tools.contains(&"read"));`

> 确认启动/构建约定需要读配置文件，shell 角色不只给 shell。

### 原 L306 · 行注释
关联代码：`assert!(AgentProfile::by_name("thinker").is_none());`

> thinker 同时是 Planner 与 Reviewer 的 worker 类型，无法判定。

### 原 L318 · 行注释
关联代码：`let kept = effective_tools_for_role("nope", Some(&ceiling)).expect("未知角色");`

> 未知角色保留调用方上限，既不静默放行也不清空。

### 原 L322 · 行注释
关联代码：`let write_only = names(&["write"]);`

> 空交集显式返回空列表，不静默放宽。

## `crates/agent/src/clarify.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 可复用澄清 broker：把待回答的澄清请求留在进程内，等前端回复或回合取消。
> 与审批门不同，这里**没有任何超时**：澄清是用户主动要看的输入，永久等待是硬约束。

### 原 L13 · 文档注释
关联代码：`pub type ClarificationCallback = Box<dyn FnOnce(ClarificationOutcome) + Send>;`

> 回调式澄清的结算回调；`respond` / `cancel_turn` 时被调用一次。

### 原 L16 · 文档注释
关联代码：`pub struct ClarificationPrompt {`

> 发起一次澄清请求的输入。

### 原 L18 · 文档注释
关联代码：`pub session_id: Option<String>,`

> 发起请求的会话；`None` 表示无法确定归属（取消时不会被 `cancel_turn` 命中）。

### 原 L20 · 文档注释
关联代码：`pub title: Option<String>,`

> 请求标题，展示给前端。

### 原 L22 · 文档注释
关联代码：`pub questions: Vec<ClarificationQuestion>,`

> 待回答的问题列表。

### 原 L26 · 文档注释
关联代码：`enum Resolver {`

> 一个待结算请求的结算方式。

### 原 L28 · 文档注释
关联代码：`Wait(oneshot::Sender<ClarificationOutcome>),`

> 等待方通过 oneshot 拿到结果。

### 原 L30 · 文档注释
关联代码：`Callback(ClarificationCallback),`

> 结果交给调用方提供的回调。

### 原 L35 · 文档注释
关联代码：`fn resolve(self, outcome: ClarificationOutcome) {`

> 用最终结果结算该请求。

### 原 L39 · 行注释
关联代码：`let _ = sender.send(outcome);`

> 接收端已丢弃时忽略即可。

### 原 L47 · 文档注释
关联代码：`struct Pending {`

> 一个待结算的澄清请求。

### 原 L49 · 文档注释
关联代码：`session_id: Option<String>,`

> 所属会话。

### 原 L51 · 文档注释
关联代码：`event: ClarificationRequestEvent,`

> 发给前端的事件副本，供重连/刷新后重放。

### 原 L53 · 文档注释
关联代码：`resolver: Resolver,`

> 结算方式。

### 原 L57 · 文档注释
关联代码：`pub struct ClarificationBroker {`

> 进程级澄清 broker：按请求 id 路由回复，支持按会话批量取消。

### 原 L64 · 文档注释
关联代码：`pub fn new(events: Arc<dyn EventSink>) -> Self {`

> 创建 broker。

### 原 L72 · 文档注释
关联代码：`pub async fn ask(&self, prompt: ClarificationPrompt) -> ClarificationOutcome {`

> 发起澄清并永久等待结果；发送端被丢弃视为取消。

### 原 L76 · 行注释
关联代码：`let _guard = PendingGuard {`

> Drop 守卫保证 future 被丢弃（任务 abort）时不残留 pending。

### 原 L84 · 文档注释
关联代码：`pub fn ask_with(&self, prompt: ClarificationPrompt, callback: ClarificationCallback) -> String {`

> 发起澄清并立即返回请求 id；结果通过回调交付。
> 回调式请求没有 future Drop 守卫：如果业务侧放弃等待，调用方必须保留返回的
> id 并在放弃时调用 [`ClarificationBroker::cancel_turn`]，否则条目会永久残留。

### 原 L92 · 文档注释
关联代码：`pub fn pending_for(&self, session_id: &str) -> Vec<ClarificationRequestEvent> {`

> 克隆某会话下全部待结算请求事件（不消费条目），供前端重放。

### 原 L105 · 文档注释
关联代码：`pub fn respond(&self, id: &str, outcome: ClarificationOutcome) -> bool {`

> 结算指定请求；找不到对应请求时返回 `false`。

### 原 L121 · 文档注释
关联代码：`pub fn cancel_turn(&self, session_id: &str) -> usize {`

> 取消某个会话下全部待结算请求，逐个以 `Cancelled` 结算，返回数量。

### 原 L145 · 文档注释
关联代码：`fn register(&self, prompt: ClarificationPrompt, resolver: Resolver) -> String {`

> 插入 pending 并发出 `clarification_request` 事件，返回请求 id。

### 原 L180 · 文档注释
关联代码：`struct PendingGuard<'a> {`

> future 被丢弃（任务 abort）时清理对应 pending 条目。

### 原 L284 · 行注释
关联代码：`let mut found = None;`

> 等第二个澄清事件出现

### 原 L298 · 行注释
关联代码：`assert!(broker.respond(&second_id, answered_one("粗粒度")));`

> 乱序回复：先回复后发起的

### 原 L340 · 行注释
关联代码：`assert!(broker.respond(&second_id, ClarificationOutcome::Skipped));`

> sess-2 仍可正常回复

### 原 L358 · 行注释
关联代码：`for _ in 0..100 {`

> 让 abort 生效、Drop 守卫运行

### 原 L401 · 行注释
关联代码：`assert!(broker.respond(&id_one, ClarificationOutcome::Skipped));`

> 重放不消费条目，仍可正常回复。

## `crates/agent/src/fast_loop.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 工具循环：把消息交给 LLM，执行其请求的工具调用，直到得到最终回答。
> 同时提供非流式与流式两个入口；流式入口会把文本增量、工具调用与工具结果
> 封装成 [`StreamEvent`] 推给上层。

### 原 L20 · 文档注释
关联代码：`#[derive(Clone, Default)]`

> 回合取消令牌：可克隆，任意持有者调用 [`Self::cancel`] 后所有克隆立即感知。

### 原 L28 · 文档注释
关联代码：`pub fn new() -> Self {`

> 创建一个未取消的令牌。

### 原 L33 · 文档注释
关联代码：`pub fn cancel(&self) {`

> 触发取消并唤醒所有等待者。

### 原 L39 · 文档注释
关联代码：`pub fn is_cancelled(&self) -> bool {`

> 是否已请求取消。

### 原 L44 · 文档注释
关联代码：`pub async fn cancelled(&self) {`

> 等待取消发生；已取消时立即返回。

### 原 L64 · 行注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> IPC 类型 —— 结构保持不变以兼容 Tauri 前端。

### 原 L68 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 工具循环向上层推送的流式事件。

### 原 L71 · 文档注释
关联代码：`Content(String),`

> 文本增量。

### 原 L73 · 文档注释
关联代码：`ToolCall(ToolCallInfo),`

> 模型发起了一次工具调用。

### 原 L75 · 文档注释
关联代码：`ToolResult(ToolResultInfo),`

> 工具调用返回了结果。

### 原 L77 · 文档注释
关联代码：`Error(String),`

> 流式错误：上层应把它展示为失败，而不是当普通文本追加。

### 原 L79 · 文档注释
关联代码：`TurnLimitReached,`

> 工具循环触达最大回合上限（段结束，可由上层续跑）。

### 原 L81 · 文档注释
关联代码：`Done,`

> 流结束。

### 原 L85 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq)]`

> 一段工具循环的结束原因。

### 原 L88 · 文档注释
关联代码：`Completed,`

> 模型正常结束本段。

### 原 L90 · 文档注释
关联代码：`HitTurnLimit,`

> 触达工具循环最大回合上限。

### 原 L92 · 文档注释
关联代码：`Failed(String),`

> 硬错误（provider、取消等）。

### 原 L96 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 一段工具循环的结果：输出文本 + 结束原因。

### 原 L99 · 文档注释
关联代码：`pub output: String,`

> 本段累积的最终文本。

### 原 L101 · 文档注释
关联代码：`pub end: SegmentEnd,`

> 本段结束原因。

### 原 L105 · 文档注释
关联代码：`fn classify_loop_error(error: &AppError) -> SegmentEnd {`

> 把工具循环错误归类为段结束原因；达到轮次上限由类型化错误变体表达。

### 原 L113 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 一次工具调用的标识信息。

### 原 L116 · 文档注释
关联代码：`pub id: String,`

> 工具调用 id。

### 原 L118 · 文档注释
关联代码：`pub name: String,`

> 工具名称。

### 原 L120 · 文档注释
关联代码：`pub arguments: serde_json::Value,`

> 模型给出的参数（用于前端展示与落库）。

### 原 L124 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 一次工具调用的返回结果。

### 原 L127 · 文档注释
关联代码：`pub call_id: String,`

> 对应的工具调用 id。

### 原 L129 · 文档注释
关联代码：`pub name: String,`

> 工具名称。

### 原 L131 · 文档注释
关联代码：`pub result: String,`

> 工具返回的文本内容。

### 原 L133 · 文档注释
关联代码：`pub is_error: bool,`

> 工具是否执行失败。
> 直接透传 Rig 的 `ToolResult::is_error`。此前该字段被丢弃，
> 上层只能靠匹配没有生产者的字符串前缀来判断失败，导致工具失败
> 永远被当作成功上报给前端。

### 原 L141 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy)]`

> 连续工具失败计数器：任一次成功即清零，驱动 fast→deep 升级阀。
> 只负责计数与「刚好达到阈值」判定，升级动作由调用方决定。

### 原 L151 · 文档注释
关联代码：`pub fn new(threshold: usize) -> Self {`

> `threshold == 0` 表示禁用升级，`record` 永远返回 `false`。

### 原 L159 · 文档注释
关联代码：`pub fn record(&mut self, is_error: bool) -> bool {`

> 记录一次工具结果，返回是否「刚好」达到升级阈值。
> 只有连续失败才累加；一旦出现成功立即清零。

### 原 L171 · 文档注释
关联代码：`pub fn count(&self) -> usize {`

> 当前连续失败次数。

### 原 L177 · 文档注释
关联代码：`fn history_json(history: &[Message]) -> serde_json::Value {`

> 把对话历史序列化成留痕里的 JSON；序列化失败时退化为空数组。

### 原 L182 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 结束当前轮次：投递一条重建记录，并把该轮追加进后续轮次的历史。
> 空轮次（没有文本、没有工具调用、没有结果）直接跳过。

### 原 L242 · 行注释
关联代码：`pub struct ToolLoop {`

> ToolLoop —— 内部使用 ProviderBox 的简化 agent 循环。
> 直接调用 ProviderBox::prompt() / chat() / prompt_with_tools()。
> 旧的 AgentLoop 及其依赖的 ChatRequest/ChatResponse 已一并移除。

### 原 L249 · 文档注释
关联代码：`pub struct ToolLoop {`

> 简化版 agent 循环：在单次或多次迭代中驱动模型与工具。

### 原 L254 · 文档注释
关联代码：`workspace: Option<std::path::PathBuf>,`

> 本轮工作区根目录；`None` 时文件工具与 shell 使用进程 CWD。

### 原 L256 · 文档注释
关联代码：`trace: Option<TraceCtx>,`

> 原文留痕出口；`None` 时不记录（测试与后台内部调用）。

### 原 L258 · 文档注释
关联代码：`session_id: Option<String>,`

> 本回合所属会话 id；绑定后才会暴露 `subagent` 工具。

### 原 L260 · 文档注释
关联代码：`policy: Option<crate::tools::policy::RunPolicy>,`

> 本回合的运行级权限策略；`None` 时沿用全局审批名单。

### 原 L262 · 文档注释
关联代码：`subagent_agents: Option<Vec<(String, String)>>,`

> 本回合允许启动的子代理 `(id, description)`；`None` 表示不暴露该工具。

### 原 L264 · 文档注释
关联代码：`task_extras: Option<Vec<crate::tools::convert::ToolEntry>>,`

> 本回合的任务工具（`todo_write`）；`None` 表示不暴露。

### 原 L266 · 文档注释
关联代码：`cancel: CancelToken,`

> 本回合取消令牌；触发后尽快停止启动新的模型/工具轮次。

### 原 L271 · 文档注释
关联代码：`pub fn new(providers: Arc<Mutex<ProviderRegistry>>, tools: Arc<Mutex<ToolRegistry>>) -> Self {`

> 用共享的 provider 与工具注册表构造循环，默认最多 10 轮。

### 原 L287 · 文档注释
关联代码：`pub fn with_cancel(mut self, cancel: CancelToken) -> Self {`

> 绑定本回合取消令牌。

### 原 L293 · 文档注释
关联代码：`pub fn with_trace(mut self, trace: Option<TraceCtx>) -> Self {`

> 绑定原文留痕出口：每次工具轮次都会投递一条重建记录。

### 原 L299 · 文档注释
关联代码：`pub fn with_max_iterations(mut self, max_iterations: usize) -> Self {`

> 设置最大迭代轮数（至少 1 轮）。

### 原 L305 · 文档注释
关联代码：`pub fn with_workspace(mut self, workspace: Option<std::path::PathBuf>) -> Self {`

> 绑定工作区根目录：内置文件工具与 shell 以它为相对路径基准。

### 原 L311 · 文档注释
关联代码：`pub fn with_session_id(mut self, session_id: Option<String>) -> Self {`

> 绑定本回合的会话 id：只有绑定时才会向模型暴露 `subagent` 工具。

### 原 L317 · 文档注释
关联代码：`pub fn with_policy(mut self, policy: Option<crate::tools::policy::RunPolicy>) -> Self {`

> 绑定本回合的运行级权限策略。

### 原 L323 · 文档注释
关联代码：`pub fn with_subagent_agents(mut self, agents: Option<Vec<(String, String)>>) -> Self {`

> 绑定本回合可启动的子代理列表（已按权限收窄）。

### 原 L329 · 文档注释
关联代码：`pub fn with_task_extras(`

> 绑定本回合的任务工具条目（已按任务模式收窄）。

### 原 L338 · 文档注释
关联代码：`async fn build_runtime(`

> 按会话、策略与临时工具组装本轮的工具集合。

### 原 L374 · 文档注释
关联代码：`pub async fn run(`

> 非流式运行。
> 接收调用方已构造好的 `Vec<Message>`，拆出系统提示词与最后一条用户消息，
> 再交给 ProviderBox。启用工具时走 Rig 的 agent 工具循环
> （`prompt_with_tools` / `chat_with_tools`）。

### 原 L397 · 行注释
关联代码：`let request = serde_json::json!({`

> 非流式入口拿不到逐轮事件，只能记一条整体调用（标注非重建）。

### 原 L456 · 文档注释
关联代码：`pub async fn run_segment(`

> 非流式运行一段，并把 max turns 错误结构化为 [`SegmentEnd::HitTurnLimit`]。
> 与 [`Self::run`] 的唯一区别是错误不再向上抛出，而是归类为段结束原因，
> 供上层执行器决定续跑、验收或失败。

### 原 L482 · 文档注释
关联代码：`pub async fn run_stream(`

> 流式运行，支持工具调用。
> 消费 Rig 的 agent 流，并通过返回通道把文本增量、工具调用、工具结果
> 与最终响应以 [`StreamEvent`] 的形式转发给调用方。

### 原 L507 · 行注释
关联代码：`let model_id = model_id.to_string();`

> 后台任务要求 `'static`：模型 id 与会话 id 先转成自有字符串。

### 原 L513 · 行注释
关联代码：`let mut stream = tokio::select! {`

> 取消信号到达时立即停止启动新的模型轮次。

### 原 L562 · 行注释
关联代码：`let mut transcript: Vec<serde_json::Value> = Vec::new();`

> 逐轮重建：Rig 把内部多轮工具往返封装起来，拿不到原始字节，
> 因此按「文本增量 / 工具调用 / 工具结果」重组每一轮的请求与响应。

### 原 L587 · 行注释
关联代码：`if matches!(&e, rig::completion::PromptError::MaxTurns { .. }) {`

> Rig 流内错误类型为 PromptError：max turns 由类型化变体判定。

### 原 L601 · 行注释
关联代码：`break;`

> 文本已经通过增量发过；这里只结束流，避免最终回答重复。

### 原 L607 · 行注释
关联代码：`if !results.is_empty() {`

> 上一轮的工具结果已回灌，新的文本意味着进入下一轮。

### 原 L691 · 行注释
关联代码：`flush_round(`

> 收尾：把最后一轮（没有后续工具结果的那一轮）也落一条。

### 原 L711 · 行注释
关联代码：`let _ = tx.send(StreamEvent::Done).await;`

> 所有正常/异常退出路径都恰好发一次 Done。

### 原 L718 · 文档注释
关联代码：`pub async fn run_with_agent(`

> 构造一个带工具集的 Rig Agent 并运行。
> 工具通过 [`ProviderBox::prompt_with_tools()`] 与
> `ToolRegistry::to_rig_tools()` 注入；Rig 的 agent 会执行模型请求的
> 工具调用并回灌结果，直到模型停止。

### 原 L749 · 行注释
关联代码：`pub(crate) fn merge_preamble(preamble: String, appendix: Option<&str>) -> String {`

> 辅助函数：把 Vec<Message> 拆成 (preamble, prompt, history)

### 原 L753 · 文档注释
关联代码：`pub(crate) fn merge_preamble(preamble: String, appendix: Option<&str>) -> String {`

> 从消息列表拆出系统提示词、最后一条用户消息与其余历史。
> 把已解析的技能附录拼到系统提示词末尾；空附录原样返回。

### 原 L781 · 行注释
关联代码：`let preamble = messages`

> 所有 system 消息都并入 preamble：人设、角色技能、任务协议与记忆都在
> 独立的 system 消息里，丢掉除第一条外的任何一条都会让对应指令失效。

### 原 L809 · 行注释
关联代码：`if let Some(pos) = history`

> 从历史中移除最后一条用户消息 —— 它就是本次的 prompt。

### 原 L820 · 行注释
关联代码：`pub fn estimate_tokens(content: &str) -> usize {`

> 工具函数：token 估算
> 保留为独立公共函数，summarizer 与 compactor 生命周期模块仍在使用。

### 原 L826 · 文档注释
关联代码：`pub fn estimate_tokens(content: &str) -> usize {`

> 估算一段文本的 token 数。
> 规则：CJK 字符按 2 token、ASCII 按 4 字符 1 token、其他字符按 1 token 计。
> 这是给上下文裁剪用的近似值，不追求与具体分词器一致。

### 原 L861 · 行注释
关联代码：`#[cfg(test)]`

> 测试

### 原 L883 · 行注释
关联代码：`assert!(!streak.record(false));`

> 成功清零，重新计数。

### 原 L888 · 行注释
关联代码：`assert!(streak.record(true));`

> 第三次连续失败刚好触发。

### 原 L891 · 行注释
关联代码：`assert!(!streak.record(true));`

> 已达阈值后继续失败不再重复触发。

### 原 L981 · 文档注释
关联代码：`struct DropGuard(Arc<AtomicBool>);`

> 底层流被丢弃时置位的守卫，用于证明取消/断开后模型流已释放。

### 原 L990 · 文档注释
关联代码：`struct SlowStreamProvider {`

> 可控慢流 provider：每 20ms 产出一个文本增量，记录调用次数与产出条数。

### 原 L1143 · 文档注释
关联代码：`#[tokio::test]`

> 取消令牌触发后：流在有限时间内停止并释放，不再继续产出模型轮次。

### 原 L1161 · 行注释
关联代码：`let first = tokio::time::timeout(Duration::from_secs(2), rx.recv())`

> 等到首个文本增量，证明模型流确实在运行。

### 原 L1200 · 文档注释
关联代码：`#[tokio::test]`

> 接收端断开后：发送失败让流任务退出并释放底层模型流，不再继续产出。

## `crates/agent/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod agents_catalog;`

> agent 引擎层：工具循环、计划预览、工具实现、角色目录与工作流转换。
> 分层约束：本 crate 可以依赖 `agent-core`、`agent-llm`、`agent-runtime`，
> 但不得反向被它们依赖。

## `crates/agent/src/orchestrator/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod pipeline_adapter;`

> 计划预览层：把目标转成计划（供确认前预览与步骤装配）。
> 子模块职责：
> - `planner`：自然语言目标 → `ExecutionPlan`；
> - `pipeline_adapter`：YAML 工作流 → 计划（规划器模板使用）。

## `crates/agent/src/orchestrator/pipeline_adapter.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> YAML 工作流的适配层：把 `WorkflowDef` 转成可执行的 `ExecutionPlan`。
> 这里只做「结构转换 + 模板渲染」，不执行任何步骤；真正的执行由
> `runtime` 的 `ExecStep::Pipeline` 分支负责。

### 原 L16 · 文档注释
关联代码：`const LABEL_PREVIEW_CHARS: usize = 40;`

> 步骤标签中模板预览的最大字符数。

### 原 L19 · 文档注释
关联代码：`pub struct PipelineAdapter;`

> 将 YAML 工作流定义转为 ExecutionPlan

### 原 L23 · 文档注释
关联代码：`pub fn convert(`

> 转换 WorkflowDef → ExecutionPlan
> `vars` 是调用方传入的模板变量，会渲染进每个步骤的参数与提示词。

### 原 L48 · 行注释
关联代码：`edges: Vec::new(),`

> 模板按 YAML 顺序执行：不声明依赖边，保持现有顺序语义。

### 原 L53 · 文档注释
关联代码：`fn convert_step(step: &StepDef, vars: &HashMap<String, String>) -> PlanStep {`

> 把单个工作流步骤转换为 `PlanStep`。

### 原 L141 · 文档注释
关联代码：`pub fn load_by_name(name: &str) -> Result<WorkflowDef, ExecutionError> {`

> 按名称扫描并加载工作流

### 原 L155 · 文档注释
关联代码：`pub fn list_workflow_names() -> Result<Vec<String>, ExecutionError> {`

> 列出所有可用工作流名称

### 原 L161 · 文档注释
关联代码：`fn scan_dirs() -> Result<Vec<(PathBuf, WorkflowDef)>, ExecutionError> {`

> 扫描所有工作流目录并解析出工作流定义。

### 原 L168 · 文档注释
关联代码：`fn render_params(`

> 渲染工具参数中的字符串模板，非字符串值原样保留。

## `crates/agent/src/orchestrator/plan_error.rs`

### 原 L1 · 模块文档
关联代码：`use agent_core::error::AppError;`

> 执行错误类型，以及到应用级错误 [`AppError`] 的转换。
> `Display` 文案属于对外契约（会被写入 DB 与展示给前端），保持英文不变。

### 原 L7 · 文档注释
关联代码：`#[derive(Debug, thiserror::Error)]`

> 计划执行过程中可能出现的错误。

### 原 L10 · 文档注释
关联代码：`#[error("Plan not found: {0}")]`

> 指定的计划不存在。

### 原 L13 · 文档注释
关联代码：`#[error("Step execution failed at step {step}: {message}")]`

> 某个步骤执行失败。

### 原 L16 · 文档注释
关联代码：`#[error("Execution cancelled")]`

> 执行被用户取消。

### 原 L19 · 文档注释
关联代码：`#[error("Approval denied: {reason}")]`

> 人工审批拒绝；不可重试（重试只会再次弹窗）。

### 原 L22 · 文档注释
关联代码：`#[error("Execution paused")]`

> 执行被暂停。

### 原 L25 · 文档注释
关联代码：`#[error("Max retries exceeded for step {step}")]`

> 重试次数耗尽。

### 原 L28 · 文档注释
关联代码：`#[error("Internal execution error: {0}")]`

> 运行时内部错误（配置缺失、非法状态等）。

## `crates/agent/src/orchestrator/plan_types.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 执行计划的类型定义：会话模式、步骤类型、计划状态、进度事件与执行句柄。
> 本模块只描述数据结构与状态迁移的取值，不包含任何执行逻辑。
> 约束：所有会写入 SQLite 的枚举必须保持 `serde` 的序列化取值不变，
> 否则历史数据将无法反序列化；需要字符串形式时使用各枚举的 `as_str()`。

### 原 L15 · 行注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]`

> ── 会话模式与状态 ──

### 原 L17 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]`

> Session 执行模式

### 原 L27 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`

> 一次计划运行的执行范围。
> `Autonomous` 保留原有行为：运行时接管会话执行状态
> （`sessions.mode`、`active_plan_id`、`execution_status`）。
> `Interactive` 用于聊天轮次：计划仍会被持久化，但不触碰会话状态，
> 会话因此保持普通的 `chat` 模式。
> `Planned` 用于用户确认后的会话级计划：持久化计划、写入
> `active_plan_id` 与 `execution_status`，但**不改** `sessions.mode`。

### 原 L43 · 文档注释
关联代码：`pub fn writes_session_mode(self) -> bool {`

> 是否接管 `sessions.mode`（只有自主模式会把它改成 `autonomous`）。

### 原 L48 · 文档注释
关联代码：`pub fn writes_session_state(self) -> bool {`

> 是否写会话执行状态（`active_plan_id` 与 `execution_status`）。

### 原 L54 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]`

> Session 执行状态（序列化为 JSON 存储在 DB）

### 原 L79 · 行注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> ── 执行步骤类型 ──

### 原 L81 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 统一执行步骤

### 原 L95 · 文档注释
关联代码：`#[serde(default, rename = "task_appendix", alias = "system_prompt_appendix")]`

> 该步骤的任务补充说明；执行时并入任务上下文，不进入角色 system 提示。
> 旧计划把同一内容写在 `system_prompt_appendix` 里，别名保证仍可读取。

### 原 L100 · 文档注释
关联代码：`#[serde(default)]`

> 该步骤承担的内置角色名（如 `explorer`、`editor`）。
> 执行时按角色注入身份提示、轮数上限与工具边界；旧计划没有该字段，
> 缺省时按无角色执行。

### 原 L134 · 文档注释
关联代码：`Pipeline {`

> 执行一个预定义的 YAML 工作流作为子 Plan

### 原 L163 · 文档注释
关联代码：`pub fn exec_step_type_name(step: &ExecStep) -> &'static str {`

> 将 ExecStep 变体映射为类型字符串（用于 checkpoint）

### 原 L174 · 行注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> ── 计划（Plan） ──

### 原 L176 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> Plan 来源

### 原 L184 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`

> 两个计划步骤之间的依赖边：`to` 依赖 `from`。

### 原 L192 · 文档注释
关联代码：`pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {`

> 创建一条从 `from` 指向 `to` 的依赖边。

### 原 L201 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 执行计划

### 原 L212 · 文档注释
关联代码：`#[serde(default)]`

> 计划拆解的取舍理由；旧计划没有该字段。

### 原 L215 · 文档注释
关联代码：`#[serde(default)]`

> 步骤依赖边；空表示按数组顺序执行（旧计划与旧 `plan_json`）。

### 原 L220 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy)]`

> 计划级预算：节点数、重规划次数与 LLM 型步骤上限。
> `max_llm_calls` 按「计划的 LLM 型步骤数 + 1 次规划调用」估算，不统计
> `ToolLoop` 内部的每轮调用。

### 原 L242 · 文档注释
关联代码：`pub fn check(&self, plan: &ExecutionPlan) -> Result<(), String> {`

> 校验计划是否在预算内；返回可读的超限原因。

### 原 L274 · 文档注释
关联代码：`pub const VERIFY_STEP_ID: &str = "step_verify";`

> 计划末尾自动附加的验证步骤 id（幂等标记）。

### 原 L277 · 文档注释
关联代码：`pub fn append_verify_step(plan: &mut ExecutionPlan, max_nodes: usize) -> bool {`

> 在计划末尾追加一个 `reviewer` 角色的验证步骤。
> 返回是否追加：计划为空、已存在验证步骤或会超出 `max_nodes` 时不追加。
> 计划带依赖边时，把所有没有后继的终端步骤连到验证步骤，确保它最后执行；
> 没有依赖边时保持数组顺序，验证步骤天然在末尾。

### 原 L355 · 文档注释
关联代码：`pub fn as_str(&self) -> &'static str {`

> 返回写入 `execution_plans.status` 的字符串。
> 取值与 `serde` 的 `snake_case` 序列化结果完全一致，改动会破坏
> 已落库的历史数据，因此这里集中定义，调用点不再硬编码字面量。

### 原 L370 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> Plan 中的单个步骤

### 原 L386 · 文档注释
关联代码：`#[serde(default)]`

> 拆解时该步骤的置信度。

### 原 L389 · 文档注释
关联代码：`#[serde(default)]`

> 置信度低于阈值；只影响展示，不放宽任何配方。

### 原 L392 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 步骤的提示词补充，随步骤持久化以便确认卡与执行时都能看到。

### 原 L395 · 文档注释
关联代码：`#[serde(default, skip_serializing_if = "Option::is_none")]`

> 步骤绑定的工作流名；空表示该步骤不使用工作流。

### 原 L413 · 文档注释
关联代码：`pub fn as_str(&self) -> &'static str {`

> 返回写入 `plan_steps.status` 的字符串。
> 与 [`PlanStatus::as_str`] 相同，取值必须与 `serde` 序列化结果一致。

### 原 L427 · 行注释
关联代码：`#[derive(Debug, Clone)]`

> ── 运行结果 ──

### 原 L429 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 计划运行期间成功完成的单个步骤。

### 原 L438 · 文档注释
关联代码：`#[derive(Debug, Clone, Default)]`

> 所有步骤均成功完成时的运行结果。

### 原 L447 · 文档注释
关联代码：`pub fn combined_result(&self) -> Option<String> {`

> 把已完成步骤中非空的文本结果拼接起来。

### 原 L453 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 计划被接受且执行已经开始之后的失败。
> 携带失败前已完成步骤的结果，让调用方可以展示部分产出，
> 而不是丢弃已经发生的副作用。

### 原 L465 · 文档注释
关联代码：`pub fn combined_result(&self) -> Option<String> {`

> 把已完成步骤中非空的文本结果拼接起来。

### 原 L470 · 文档注释
关联代码：`pub fn to_execution_error(&self) -> ExecutionError {`

> 转换回旧版错误类型，使既有调用方无需改动。

### 原 L500 · 行注释
关联代码：`pub use agent_protocol::events::ExecutionLogEntry;`

> ── 事件 ──
> 负载类型已下沉到 `agent-protocol`，这里只做转出，保持既有路径不变。

### 原 L505 · 行注释
关联代码：`pub struct ExecutionHandle {`

> ── 执行句柄 ──

### 原 L507 · 文档注释
关联代码：`pub struct ExecutionHandle {`

> 运行时执行句柄，用于外部控制暂停/取消

### 原 L516 · 文档注释
关联代码：`pub fn new(session_id: String, plan_id: String) -> Self {`

> 为一次计划运行创建句柄，初始状态为「未取消、未暂停」。

### 原 L526 · 文档注释
关联代码：`pub fn cancel(&self) {`

> 请求取消：运行循环在下一个检查点退出。

### 原 L531 · 文档注释
关联代码：`pub fn pause(&self) {`

> 请求暂停：运行循环在步骤之间自旋等待，直到 [`Self::resume`]。

### 原 L536 · 文档注释
关联代码：`pub fn resume(&self) {`

> 解除暂停。

### 原 L546 · 文档注释
关联代码：`#[test]`

> 历史计划（缺少新增元数据与提示词附录）必须仍能反序列化。

### 原 L570 · 文档注释
关联代码：`#[test]`

> 新字段必须随计划一起持久化，才能在确认卡上展示。

### 原 L676 · 行注释
关联代码：`let error = budget`

> 2 个 LLM 型步骤 + 1 次规划调用 = 3 > 2。

### 原 L707 · 行注释
关联代码：`assert!(plan.edges.is_empty());`

> 无依赖边的旧计划保持顺序语义。

### 原 L731 · 行注释
关联代码：`plan.edges = vec![PlanEdge::new("step-0", "step-1")];`

> 0 → 1，2 独立：两个终端都要连到验证步骤，否则验证会提前并发运行。

### 原 L745 · 文档注释
关联代码：`#[test]`

> 旧 `plan_json` 没有 rationale 时必须能反序列化，字段为 `None`。

## `crates/agent/src/orchestrator/planner.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> LLM 规划器：把自然语言目标拆解为可执行的 [`ExecutionPlan`]。
> 规划器只负责「目标 → 计划」；计划如何执行、如何落库由 `runtime` 负责。
> 约束：规划器可见的工具目录必须与本次运行的策略一致，否则会生成
> 运行时必然拒绝的 `tool_call` 步骤。

### 原 L24 · 文档注释
关联代码：`const RAW_RESPONSE_PREVIEW_CHARS: usize = 200;`

> 规划器失败时回显的原始响应长度上限（按字符计）。

### 原 L27 · 文档注释
关联代码：`pub struct LlmPlanner {`

> LLM Planner — 将用户自然语言目标转为 ExecutionPlan

### 原 L35 · 文档注释
关联代码：`pub fn new(providers: Arc<Mutex<ProviderRegistry>>, tools: Arc<Mutex<ToolRegistry>>) -> Self {`

> 用共享的 provider 与工具注册表构造规划器。

### 原 L44 · 文档注释
关联代码：`pub fn with_prompts(mut self, prompts: agent_core::prompts::PromptStore) -> Self {`

> 注入提示词快照句柄；热加载后下一次规划自动读到新正文。

### 原 L50 · 文档注释
关联代码：`pub async fn generate_plan(`

> 用默认策略生成执行计划（不限制工具、启用工具、无对话上下文）。

### 原 L61 · 文档注释
关联代码：`pub async fn generate_plan_with_policy(`

> 在轮次工具策略约束下生成执行计划。
> `allowed_tools` 只是免确认勾选集合，未勾选工具仍可经用户确认后执行，
> 因此不再从规划器目录隐藏。`tools_enabled == false` 时完全禁用工具。
> `context` 是调用方已截断的近期对话片段，会拼接在目标之前。

### 原 L87 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 同 [`Self::generate_plan_with_policy`]，并把规划调用的请求/响应原文
> 投递给留痕出口。

### 原 L127 · 行注释
关联代码：`if let (Some(trace), Some(rationale)) = (trace, rationale.as_deref()) {`

> 计划理由必须可回溯：除原始响应外，再写一条只含 rationale 的留痕。

### 原 L156 · 文档注释
关联代码：`pub fn plan_from_template(`

> 用命名计划模板（工作流 YAML）编译计划，不调用模型。
> 模板不存在时返回 `PlanNotFound`，调用方据此回落到 LLM 生成。

### 原 L168 · 文档注释
关联代码：`async fn collect_tool_catalog(`

> 收集规划器可见的工具目录（在获取 provider 锁之前完成）。

### 原 L203 · 文档注释
关联代码：`#[allow(clippy::too_many_arguments)]`

> 解析模型并调用规划器，返回 `(模型 id, 原始响应)`。
> 拿到 provider 后立即释放注册表锁，避免 LLM 调用期间阻塞其他使用者。

### 原 L295 · 文档注释
关联代码：`fn parse_planner_json(content: &str) -> Result<serde_json::Value, ExecutionError> {`

> 从规划器响应中提取并解析 JSON 对象。
> 响应可能被 ```json 代码块包裹，因此先走 [`extract_json`]；
> 解析失败时回显响应前 200 个字符，便于定位模型输出问题。

### 原 L310 · 文档注释
关联代码：`fn parse_plan_steps(steps_array: &[serde_json::Value], goal: &str) -> Vec<PlanStep> {`

> 把 JSON 中的 `steps` 数组解析为 `PlanStep` 列表。

### 原 L352 · 文档注释
关联代码：`fn parse_step_execution(`

> 按 `type` 与 `params` 解析单个步骤的执行体。
> 未知类型统一回落到 `AgentTask`，保证计划始终可执行。

### 原 L368 · 行注释
关联代码：`log::warn!(`

> 工具名为空时回落到 AgentTask，避免生成无法执行的步骤。

### 原 L442 · 文档注释
关联代码：`fn agent_task_step(instruction: &str, max_iterations: Option<usize>) -> ExecStep {`

> 构造一个使用默认参数的 agent 任务步骤。

### 原 L455 · 文档注释
关联代码：`fn filter_allowed_tools(`

> 计算规划器可见的工具列表。
> 勾选集合只影响执行时是否免确认，未勾选工具仍可通过用户确认执行，故不隐藏；
> 仅 `tools_enabled == false` 时返回空列表。

### 原 L470 · 文档注释
关联代码：`fn parse_plan_edges(plan_value: &serde_json::Value) -> Vec<PlanEdge> {`

> 从规划器 JSON 顶层取依赖边；缺失或字段不全的边被忽略。

### 原 L489 · 文档注释
关联代码：`fn parse_rationale(plan_value: &serde_json::Value) -> Option<String> {`

> 从规划器 JSON 顶层取 `rationale`；缺失或空白视为没有理由。

### 原 L499 · 文档注释
关联代码：`fn build_planner_prompt(`

> 构造规划器的系统提示词。
> `tool_lines` 是预渲染的工具目录条目（`- \`name\`: ...`）。工具被禁用或
> 目录为空时，提示词会明确禁止生成 `tool_call` 步骤，而不是留空。
> 模板正文在 `planner.system`；工具清单与 `tools_enabled` 分支在代码里拼接。

### 原 L534 · 文档注释
关联代码：`fn build_planner_user_message(`

> 构造规划器的用户消息。
> `context` 是调用方已截断的近期对话片段；模板正文在 `planner.decompose`。

### 原 L558 · 文档注释
关联代码：`#[test]`

> 回归测试：规划器返回非 JSON 的中文内容时，错误路径上的响应预览
> 不能 panic（按字节切片会切在多字节字符中间）。

### 原 L574 · 文档注释
关联代码：`#[test]`

> 回归测试：响应预览按字符（而非字节）截断，中文不会被切成半个字符。

### 原 L577 · 行注释
关联代码：`let chinese = "规划器".repeat(200);`

> 600 字节 / 400 字符

### 原 L711 · 文档注释
关联代码：`#[test]`

> 规划器给出的角色名必须原样落到执行步骤上，执行器才能按角色注入约束。

### 原 L724 · 文档注释
关联代码：`#[test]`

> 没有角色时保持 `None`，旧计划与不支持角色的调用方不受影响。

### 原 L737 · 文档注释
关联代码：`#[test]`

> 顶层 rationale 必须原样进入计划，供 trace 与前端展示。

### 原 L751 · 文档注释
关联代码：`#[test]`

> 缺失或空白 rationale 视为没有，不写一条空留痕。

### 原 L758 · 文档注释
关联代码：`#[test]`

> 依赖边按 from/to 解析，残缺或自环的边被丢弃。

### 原 L776 · 文档注释
关联代码：`#[test]`

> 没有 edges 字段时是空边，旧计划走顺序路径。

### 原 L782 · 文档注释
关联代码：`#[test]`

> FR-5.4：规划提示复用 Thinker 的 5 步推理骨架。

### 原 L793 · 文档注释
关联代码：`#[test]`

> 规划提示必须显式要求 rationale，否则模型不会主动给。

### 原 L803 · 文档注释
关联代码：`#[test]`

> 模板名不存在时返回 `PlanNotFound`，调用方据此回落 LLM。

## `crates/agent/src/overview.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::BTreeMap;`

> 项目概况的依赖倒置接口：引擎只认 trait，实现在上层 `api` 服务层。

### 原 L8 · 文档注释
关联代码：`#[derive(Debug, Clone, Default, Serialize, Deserialize)]`

> `project_overview` 工具请求参数。

### 原 L18 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> `project_overview` 工具返回给模型的投影。

### 原 L22 · 文档注释
关联代码：`pub sections: BTreeMap<String, String>,`

> 返回的投影分节：`section=Some` 时只有该节文本，否则全部节。

### 原 L24 · 文档注释
关联代码：`pub facts: serde_json::Value,`

> L1 事实（features 的 Facts 序列化后的 JSON）。

### 原 L29 · 文档注释
关联代码：`pub notice: Option<String>,`

> 给调用方的提示（审批被拒、冷却中、首次生成失败等）。

### 原 L33 · 文档注释
关联代码：`#[async_trait::async_trait]`

> 项目概况提供者：查询 / 刷新一个工作区分支的概况快照。

### 原 L36 · 文档注释
关联代码：`async fn overview(`

> 查询 / 刷新一个工作区分支的概况快照。
> - `workspace_root`：会话 worktree 或项目根（由注册表绑定）。
> - `trigger_session_id`：触发会话，仅用于审批归属与会话分支解析。
> - `gate`：审批通道；`None` 表示无法确认（按未确认处理）。

## `crates/agent/src/search.rs`

### 原 L6 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 全文搜索（ripgrep）返回的一条命中。

### 原 L14 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 文件树列表中的一项。

### 原 L22 · 文档注释
关联代码：`pub const EXCLUDED_DIRS: &[&str] = &[`

> 递归遍历时需要跳过的目录。

### 原 L33 · 文档注释
关联代码：`pub const SUSPICIOUS_DIR_NAMES: &[&str] = &[`

> 到达时视为疑似全局路径的文件夹名称启发式（大小写不敏感）。

### 原 L45 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]`

> 审计发现的一次疑似全局目录：遍历停止但继续记录。

### 原 L52 · 文档注释
关联代码：`pub const WORKSPACE_SCAN_GUARD_DIRS: &[&str] = &[`

> 特别大的用户路径（系统用户根目录下的分区、驱动器根），
> 遍历到达时记录警告并停止，避免整条用户树被扫完。

### 原 L55 · 行注释
关联代码：`".github",`

> 约定为"占位目录"（例如 tools/ 出现在仓库根那里），非操作系统分区

### 原 L62 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]`

> 在遍历中命中的疑似全局绝对路径标记。

### 原 L65 · 文档注释
关联代码：`ApData,`

> `C:/Users/<name>/Music`

### 原 L67 · 文档注释
关联代码：`DriveRoot(String),`

> 分区驱动器根，例如 `/Users` 或 `C:/`

### 原 L71 · 文档注释
关联代码：`pub fn detect_global_marker(path: &Path) -> Option<GlobalMarker> {`

> 检测绝对路径 `path` 是否落在疑似"全局"搜索范围里，返回标记。

### 原 L79 · 文档注释
关联代码：`fn is_suspect_dir(dir_name: &str) -> bool {`

> 疑似全局命名的文件夹名称判定（大小写不敏感，与 [`SUSPICIOUS_DIR_NAMES`] 一致）。

### 原 L86 · 文档注释
关联代码：`pub fn audit_agent_workspace_relative_reads() -> Result<Vec<WorkspaceReadAudit>> {`

> 审计工作区相对路径遍历：从 `.` 开始递归，到达疑似全局命名的目录时记录
> [`WorkspaceReadAudit`] 并停止递归，返回收集到的审计结果。

### 原 L94 · 文档注释
关联代码：`pub struct SearchEngine;`

> 提供工作区文件搜索能力：
> - **grep**：通过 ripgrep（`rg`）做全文搜索
> - **glob**：按模式匹配文件名
> - **tree**：带深度控制的递归目录列表
> - **is_rg_available**：检查是否安装了 ripgrep

### 原 L103 · 文档注释
关联代码：`pub fn grep(pattern: &str, root: &Path, file_pattern: Option<&str>) -> Result<Vec<GrepMatch>> {`

> 使用 ripgrep 做全文搜索，返回命中的行与文件路径。
> # 参数
> * `pattern` — 要搜索的文本（忽略大小写）
> * `root` — 搜索根目录
> * `file_pattern` — 可选的 glob 过滤（如 `"*.rs"`），通过 `-g` 传入
> # 错误
> ripgrep 未安装或异常失败时返回 `AppError::Workspace`。
> 没有命中时返回空 `Vec`，不算错误。

### 原 L137 · 行注释
关联代码：`if !output.status.success() {`

> rg 无命中时退出码为 1 —— 视为空结果而非错误。

### 原 L155 · 行注释
关联代码：`let re = regex::Regex::new(r"^(.+?):(\d+):(.*)$")`

> 解析输出行：path:line:content
> 用正则从左侧锚定，路径或内容里的冒号不会干扰分组。

### 原 L179 · 文档注释
关联代码：`pub fn glob(pattern: &str, root: &Path) -> Result<Vec<PathBuf>> {`

> glob 文件搜索：递归遍历目录，找出匹配模式的文件。
> 跳过常见产物目录（`.git`、`node_modules`、`target` 等），返回排序后
> 的路径。
> # 参数
> * `pattern` — glob 模式（如 `"*.txt"`、`"**/*.rs"`、`"src/**/*.ts"`）
> * `root` — 搜索根目录

### 原 L199 · 文档注释
关联代码：`pub fn tree(root: &Path, max_depth: usize) -> Result<Vec<TreeEntry>> {`

> 带深度控制的快速文件树列表。
> 排序规则：目录在前、文件在后，组内按字母序；跳过常见产物目录。
> # 参数
> * `root` — 要列出的根目录
> * `max_depth` — 最大递归深度（0 表示只列直接子项）

### 原 L210 · 行注释
关联代码：`entries.sort_by(|a, b| {`

> 排序：目录在前、文件在后，组内按字母序

### 原 L213 · 行注释
关联代码：`if a.is_dir {`

> 目录（is_dir=true）排在文件之前

### 原 L226 · 文档注释
关联代码：`pub fn is_rg_available() -> bool {`

> 检查系统上是否可用 ripgrep。

### 原 L235 · 行注释
关联代码：`fn walk_glob(`

> 内部辅助函数

### 原 L239 · 文档注释
关联代码：`fn walk_glob(`

> 递归遍历 `dir`，收集文件名或相对路径匹配 `pattern` 的路径。

### 原 L252 · 行注释
关联代码：`Err(_) => return Ok(()),`

> 跳过无权限的目录

### 原 L269 · 行注释
关联代码：`if let Ok(relative) = path.strip_prefix(root) {`

> 同时检查完整相对路径与纯文件名

### 原 L285 · 文档注释
关联代码：`pub fn walk_tree(`

> 带最大深度递归遍历 `dir`，收集 [`TreeEntry`]；疑似全局命名的目录
> 进入时记录警告并停止（不递归）。

### 原 L300 · 行注释
关联代码：`Err(_) => return Ok(()),`

> 跳过无权限的目录

### 原 L303 · 行注释
关联代码：`let mut local_entries: Vec<(PathBuf, bool)> = Vec::new();`

> 先收集原始条目，便于在当前目录内排序

### 原 L320 · 行注释
关联代码：`if let Some(audit) = audit.as_deref_mut() {`

> 遇到疑似全局命名：记录并停止，不再递归。

### 原 L334 · 行注释
关联代码：`local_entries.sort_by(|(path_a, is_dir_a), (path_b, is_dir_b)| {`

> 排序：目录在前、文件在后，组内按字母序

### 原 L388 · 行注释
关联代码：`assert!(!entries.iter().any(|e| e.path.ends_with("inner.txt")));`

> StarSpace 的子内容不会被列出。

### 原 L434 · 行注释
关联代码：`}`

> 未安装 rg 时跳过该用例

## `crates/agent/src/tools/approval.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 人工确认闸门。
> 审批是**同步等待**的：工具调用在 dispatch 边界暂停，直到前端弹窗给出
> 允许 / 拒绝，或 120 秒超时。服务本身只负责通道与排队，判定逻辑在
> [`agent_llm::provider::decide`]。

### 原 L20 · 文档注释
关联代码：`pub const APPROVAL_TIMEOUT_SECS: u64 = 120;`

> 等待用户响应的上限。

### 原 L23 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize)]`

> 发给前端的一次审批请求。

### 原 L26 · 文档注释
关联代码：`pub id: String,`

> 审批 id（即工具调用 id）。

### 原 L28 · 文档注释
关联代码：`pub tool_name: String,`

> 工具名。

### 原 L30 · 文档注释
关联代码：`pub arguments: Value,`

> 本次调用的参数。

### 原 L32 · 文档注释
关联代码：`pub reason: String,`

> 为什么需要确认。

### 原 L34 · 文档注释
关联代码：`#[serde(skip_serializing_if = "Option::is_none")]`

> 发起请求的会话；`None` 表示只能确定是本机某个回合。

### 原 L39 · 文档注释
关联代码：`pub struct ToolApprovalService {`

> 持有待确认请求的审批服务。

### 原 L47 · 文档注释
关联代码：`pub fn new(events: Arc<dyn EventSink>, policy: ToolPolicy) -> Self {`

> 创建服务。

### 原 L56 · 文档注释
关联代码：`pub fn respond(&self, id: &str, approved: bool) -> bool {`

> 前端回复审批；找不到对应请求时返回 `false`（可能已超时）。

### 原 L89 · 文档注释
关联代码：`async fn request_in_session(`

> 带会话归属的审批请求；`session_id` 会随事件发给前端。

### 原 L123 · 行注释
关联代码：`rx.await.unwrap_or_default()`

> shell 没有超时：用户没看到提示不等于拒绝。

### 原 L141 · 行注释
关联代码：`self.pending`

> 超时 / 取消后清掉残留；`respond` 已经移除时这里是空操作。

### 原 L151 · 文档注释
关联代码：`pub struct SessionApprovalGate {`

> 给审批请求补上会话归属的包装网关。
> 审批通道本身是进程级单例（按调用 id 路由回复），因此只能在每次工具运行时
> 包一层，让事件带上发起请求的会话；判定逻辑仍完全委托给底层服务。

### 原 L161 · 文档注释
关联代码：`pub fn new(inner: Arc<ToolApprovalService>, session_id: impl Into<String>) -> Self {`

> 包一层底层审批服务，并记录请求所属会话。

### 原 L195 · 文档注释
关联代码：`fn emit_phase(events: &dyn EventSink, phase: &str) {`

> 上报审批阶段，让前端在弹窗之外也有状态提示。

## `crates/agent/src/tools/ask_user.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashSet;`

> `ask_user` 工具：向用户发起澄清提问并等待回答。

### 原 L17 · 文档注释
关联代码：`const MAX_ASKS_PER_TURN: u8 = 3;`

> 单回合最多澄清次数。

### 原 L19 · 文档注释
关联代码：`const MAX_QUESTIONS: usize = 6;`

> 单次澄清最多问题数。

### 原 L21 · 文档注释
关联代码：`const MAX_OPTIONS: usize = 8;`

> 单题最多选项数。

### 原 L23 · 文档注释
关联代码：`const MAX_FREEFORM_CHARS: usize = 2000;`

> 自由输入最大字符数。

### 原 L26 · 文档注释
关联代码：`fn default_true() -> bool {`

> `allow_freeform` 缺省为 `true`。

### 原 L31 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `ask_user` 参数：一次向用户提出 1-6 道澄清题。

### 原 L35 · 文档注释
关联代码：`pub title: Option<String>,`

> 本次澄清的标题（可选，展示给用户）。

### 原 L37 · 文档注释
关联代码：`pub questions: Vec<AskUserQuestion>,`

> 待回答的问题列表，1-6 题。

### 原 L41 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> 单道澄清问题。

### 原 L45 · 文档注释
关联代码：`pub header: Option<String>,`

> 问题短标题（可选）。

### 原 L47 · 文档注释
关联代码：`pub prompt: String,`

> 完整提问文本。

### 原 L49 · 文档注释
关联代码：`#[serde(default)]`

> 是否允许多选，缺省 `false`。

### 原 L52 · 文档注释
关联代码：`#[serde(default = "default_true")]`

> 是否允许自由文本补充，缺省 `true`。

### 原 L55 · 文档注释
关联代码：`#[serde(default)]`

> 预设选项，至多 8 个；为空时仅当允许自由输入才合法。

### 原 L60 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> 单个预设选项。

### 原 L64 · 文档注释
关联代码：`pub label: String,`

> 选项标签，同题内唯一。

### 原 L66 · 文档注释
关联代码：`pub description: Option<String>,`

> 选项补充说明（可选）。

### 原 L70 · 文档注释
关联代码：`#[derive(Clone)]`

> 绑定会话与 broker 的 `ask_user` 工具。

### 原 L73 · 文档注释
关联代码：`broker: Arc<ClarificationBroker>,`

> 进程级澄清 broker。

### 原 L75 · 文档注释
关联代码：`session_id: Option<String>,`

> 发起请求的会话 id。

### 原 L77 · 文档注释
关联代码：`asks: Arc<AtomicU8>,`

> 本回合已澄清次数。

### 原 L82 · 文档注释
关联代码：`pub fn new(broker: Arc<ClarificationBroker>, session_id: Option<String>) -> Self {`

> 用 broker 与会话 id 构造；每个实例单独计数一个回合的澄清次数。

### 原 L92 · 文档注释
关联代码：`pub(crate) fn validate_args(args: &AskUserArgs) -> Result<Vec<ClarificationQuestion>, String> {`

> 校验模型参数并转换为 core 澄清问题（题 id 依次 `q1..q6`，选项值即 label）。

### 原 L151 · 文档注释
关联代码：`pub(crate) fn validate_answers(answers: &[ClarificationAnswer]) -> Result<(), String> {`

> 校验用户回答：每题必须有选中项或非空自由输入，自由输入不超过 2000 字符。

### 原 L171 · 文档注释
关联代码：`pub(crate) fn format_outcome(`

> 把澄清结果格式化为模型可读的文本。

## `crates/agent/src/tools/base.rs`

### 原 L1 · 模块文档
关联代码：`use serde::{Deserialize, Serialize};`

> 工具的前端展示信息。
> 工具契约已统一到 [`rig::tool::Tool`]；这里只保留给前端 / 规划器看的元数据。

### 原 L8 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 工具的前端展示信息。

### 原 L11 · 文档注释
关联代码：`pub name: String,`

> 注册名。

### 原 L13 · 文档注释
关联代码：`pub description: String,`

> 面向模型的描述。

### 原 L15 · 文档注释
关联代码：`pub parameters: Value,`

> 参数 JSON Schema。

### 原 L17 · 文档注释
关联代码：`pub enabled: bool,`

> 是否对模型可见。

### 原 L19 · 文档注释
关联代码：`pub read_only: bool,`

> 是否只读。

### 原 L21 · 文档注释
关联代码：`pub destructive: bool,`

> 是否可能破坏数据。

### 原 L23 · 文档注释
关联代码：`pub open_world: bool,`

> 是否访问外部资源。

### 原 L25 · 文档注释
关联代码：`pub source: String,`

> 来源：`builtin` 或 `mcp:<server>`。

### 原 L27 · 文档注释
关联代码：`pub category: String,`

> 管理页分组（见 [`category_of`]）。

### 原 L29 · 文档注释
关联代码：`pub default_enabled: bool,`

> 出厂时是否默认启用。

### 原 L33 · 文档注释
关联代码：`pub fn category_of(name: &str) -> &'static str {`

> 管理页分组。注册名是稳定契约，分类不交给各工具自己声明。

## `crates/agent/src/tools/convert.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 类型化工具 → 动态工具的转换层。
> 项目只保留一种编写形态（[`rig::tool::Tool`]）与一种运行时形态
> （[`rig::tool::DynamicTool`]）。本模块负责把前者转成后者，并**额外**产出一个
> footprint 解析器：`DynamicTool` 的 `Serve::footprint` 默认返回 `None`，
> 策略层（审批、并行冲突判定）拿不到本次调用碰了什么，只能自己保存一份。

### 原 L14 · 文档注释
关联代码：`pub use agent_llm::provider::FootprintFn;`

> 由 JSON 参数算出本次调用碰到的东西；参数解析失败时返回 `None`。
> 失败时**不**退回注解推导：调用级信息缺失时交给策略层的 `destructive` 兜底，
> 比在这里假装「只读」安全。

### 原 L20 · 文档注释
关联代码：`#[derive(Clone)]`

> 注册表存放的工具条目。
> 交给 Rig 执行的始终是 [`Self::tool`]；[`Self::footprint`] 只服务策略层。

### 原 L25 · 文档注释
关联代码：`pub tool: DynamicTool,`

> 可存储、可跨路径复用的动态工具。

### 原 L27 · 文档注释
关联代码：`pub footprint: Option<FootprintFn>,`

> 该工具的 footprint 解析器。

### 原 L32 · 文档注释
关联代码：`pub fn from_dynamic(tool: DynamicTool) -> Self {`

> 包装一个已构造好的动态工具，不提供 footprint。
> 适用于运行时才知道结构的工具（MCP）：它们的范围只能从服务器给的注解推。

### 原 L42 · 文档注释
关联代码：`pub fn footprint_for(&self, args: &serde_json::Value) -> Option<Touches> {`

> 按参数算出本次调用的范围。

### 原 L47 · 文档注释
关联代码：`pub fn name(&self) -> String {`

> 工具注册名。

### 原 L53 · 文档注释
关联代码：`pub fn into_dynamic<T>(tool: T) -> ToolEntry`

> 把类型化工具转成可存储、可跨路径复用的动态工具。
> `T` 需要 `Clone`：`ToolAdapter::new` 按值消费工具，而 footprint 闭包还要用
> 同一个工具。内置工具都是无状态的 unit struct，克隆没有成本。

### 原 L63 · 行注释
关联代码：`let footprint_tool = tool.clone();`

> 先克隆一份留给 footprint，再把原值交给 adapter。

### 原 L74 · 文档注释
关联代码：`pub fn into_dynamic_with<T>(`

> 把类型化工具转成动态工具，并显式指定策略元数据。
> `#[rig_tool]` 生成的 `Tool` 实现没有 `annotations` / `footprint` 覆盖，
> 直接用会退回「destructive = true」的默认值，导致只读工具也弹审批。
> 工具模块通过 `tool_entry()` 在这里补上真实的注解与 footprint。

### 原 L90 · 行注释
关联代码：`let footprint = footprint.or_else(|| {`

> 没有显式 footprint 时按注解推导：只读 → Reads(Anything)，否则 Writes(Anything)。
> 参数解析失败返回 `None`，交给策略层用同一份注解兜底。

### 原 L112 · 行注释
关联代码：`.with_annotations(definition.annotations.clone());`

> `new_with_context` 只构造 `ToolDefinition::new(...)`，不带注解，
> 必须显式补上，否则策略层拿不到风险信息。

## `crates/agent/src/tools/fetch.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::OnceLock;`

> `fetch` 工具：抓取 URL 并把 HTML 转成可读文本。
> 只允许 http/https。非 2xx 也返回正文，交给调用方判断。正文超过 5 MB 会被
> 截断，正文再按 `start` / `max_chars` 分页，末尾给出下一页的 `start`。

### 原 L15 · 文档注释
关联代码：`const MAX_BODY_BYTES: usize = 5 * 1024 * 1024;`

> 正文上限：5 MB。

### 原 L17 · 文档注释
关联代码：`const DEFAULT_MAX_CHARS: usize = 20_000;`

> 分页默认与上限。

### 原 L21 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> fetch 参数。

### 原 L25 · 文档注释
关联代码：`pub url: String,`

> 要抓取的 URL，仅支持 http/https。

### 原 L27 · 文档注释
关联代码：`pub format: Option<String>,`

> `text` 时把 HTML 转文本；`html` 保留原始标记。默认 `text`。

### 原 L29 · 文档注释
关联代码：`pub start: Option<usize>,`

> 正文分页起点（字节偏移）。

### 原 L31 · 文档注释
关联代码：`pub max_chars: Option<usize>,`

> 单次返回的最大字符数，默认 20000，上限 200000。

### 原 L35 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, Default)]`

> fetch 工具。

### 原 L122 · 文档注释
关联代码：`pub fn converts_html(content_type: &str, format: &str) -> bool {`

> 判断是否需要把正文从 HTML 转为文本。

### 原 L160 · 文档注释
关联代码：`pub fn html_to_text(html: &str) -> String {`

> 把 HTML 粗转为纯文本：去脚本样式、块级标签转换行、去标签、解码实体。

### 原 L182 · 行注释
关联代码：`numeric`

> `&amp;` 最后解码，避免二次解码。

### 原 L193 · 文档注释
关联代码：`pub fn paginate_text(text: &str, start: usize, max_chars: usize) -> String {`

> 按字符区间分页，末尾附脚注。

## `crates/agent/src/tools/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod approval;`

> 内置工具实现与工具注册表。
> 每个工具实现 [`rig::tool::Tool`]（唯一编写形态），由 `convert` 转成
> [`rig::tool::DynamicTool`]（唯一运行时形态），再由 `registry` 统一注册。

## `crates/agent/src/tools/now.rs`

### 原 L1 · 模块文档
关联代码：`use chrono::{DateTime, Local};`

> `now` 工具：返回当前时间（UTC、本地、偏移、Unix 毫秒）。

### 原 L9 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `now` 无参数。

### 原 L14 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, Default)]`

> 当前时间工具。

### 原 L49 · 文档注释
关联代码：`pub fn render_now(now: DateTime<Local>) -> String {`

> 渲染四行时间信息。

## `crates/agent/src/tools/plan_dag.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::{HashMap, HashSet};`

> `plan_dag` 工具：把目标拆成依赖图并交给上层调度执行。

### 原 L16 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `plan_dag` 参数：完整依赖图定义。

### 原 L20 · 文档注释
关联代码：`pub rationale: String,`

> 为什么这样拆图。

### 原 L22 · 文档注释
关联代码：`pub nodes: Vec<DagNode>,`

> 节点列表。

### 原 L24 · 文档注释
关联代码：`pub edges: Vec<DagEdge>,`

> 依赖边；`from` 必须先于 `to` 完成。

### 原 L28 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]`

> DAG 节点。

### 原 L32 · 文档注释
关联代码：`pub id: String,`

> 节点 id，同一图内唯一。

### 原 L34 · 文档注释
关联代码：`pub role: String,`

> 执行角色（如 explorer / editor / runner / reviewer）。

### 原 L36 · 文档注释
关联代码：`pub instruction: String,`

> 节点任务说明。

### 原 L38 · 文档注释
关联代码：`#[serde(default)]`

> 需要先完成的节点 id；与 `edges` 表达同一依赖时可只填一处。

### 原 L43 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]`

> DAG 依赖边。

### 原 L47 · 文档注释
关联代码：`pub from: String,`

> 上游节点 id。

### 原 L49 · 文档注释
关联代码：`pub to: String,`

> 下游节点 id。

### 原 L53 · 文档注释
关联代码：`#[derive(Clone, Debug)]`

> 交给上层的图执行请求。

### 原 L56 · 文档注释
关联代码：`pub rationale: String,`

> 拆图理由。

### 原 L58 · 文档注释
关联代码：`pub nodes: Vec<DagNode>,`

> 节点列表。

### 原 L60 · 文档注释
关联代码：`pub edges: Vec<DagEdge>,`

> 依赖边。

### 原 L64 · 文档注释
关联代码：`#[derive(Clone)]`

> 绑定单回合状态的 `plan_dag` 工具。

### 原 L72 · 文档注释
关联代码：`pub fn new(turn: Arc<TaskTurn>, runner: Arc<dyn TaskExecutor>) -> Self {`

> 用回合状态与执行器构造。

### 原 L77 · 文档注释
关联代码：`pub async fn apply(&self, args: PlanDagArgs) -> Result<String, String> {`

> 校验、锁定、持久化并执行图。

### 原 L121 · 文档注释
关联代码：`fn validate(args: &PlanDagArgs) -> Result<(), String> {`

> 校验节点非空且唯一、依赖引用存在、无环。

### 原 L159 · 文档注释
关联代码：`fn detect_cycle(args: &PlanDagArgs) -> Result<(), String> {`

> Kahn 拓扑排序判环；存在依赖环返回错误。

## `crates/agent/src/tools/policy.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 三态权限：规则求值、运行级策略与按运行包装的审批闸门。
> 规则求值（通配匹配、最后匹配生效、规则+勾选折算）唯一实现在
> `agent_llm::tool_policy`，本模块只做类型适配与 agent 运行级策略。

### 原 L16 · 文档注释
关联代码：`#[derive(Debug, Clone, Default)]`

> 一次运行的权限策略。

### 原 L19 · 文档注释
关联代码：`pub tools: Option<Vec<String>>,`

> 角色工具上限；`None` 表示不额外限制。

### 原 L21 · 文档注释
关联代码：`pub rules: Vec<PermissionRule>,`

> 工具类规则（不含 `subagent`）。

### 原 L23 · 文档注释
关联代码：`pub subagent_rules: Vec<PermissionRule>,`

> `subagent` 门控规则。

### 原 L27 · 文档注释
关联代码：`pub fn wildcard_match(pattern: &str, text: &str) -> bool {`

> 简单通配匹配：复用 `agent_llm::tool_policy::wildcard_match`。

### 原 L32 · 文档注释
关联代码：`fn to_rule_effect(effect: Effect) -> RuleEffect {`

> 角色规则 → llm 规则结论。

### 原 L41 · 文档注释
关联代码：`fn to_effect(effect: RuleEffect) -> Effect {`

> 规则结论 → 角色规则三态。

### 原 L50 · 文档注释
关联代码：`pub fn effect_for(rules: &[PermissionRule], action: &str, resource: &str) -> Option<Effect> {`

> 按「最后匹配生效」求值；无匹配返回 `None`。

### 原 L66 · 文档注释
关联代码：`pub fn decide_for_rules(`

> 规则 + 勾选状态 → 审批结论（与 llm 的 `decide` 同一套判定源）。

### 原 L86 · 文档注释
关联代码：`pub fn compile_policy(def: &ResolvedAgent) -> RunPolicy {`

> 从 agent 定义编译运行策略：`subagent` 规则单独存放。

### 原 L104 · 文档注释
关联代码：`pub struct ScopedGate {`

> 用运行策略覆盖审批名单；底层仍委托给原网关。

## `crates/agent/src/tools/project_overview.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 内置工具 `project_overview`：透传查询 / 刷新项目概况。

### 原 L12 · 文档注释
关联代码：`const SECTION_NAMES: [&str; 5] = [`

> 合法的 5 个概况分节名。

### 原 L21 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `project_overview` 工具参数。

### 原 L31 · 文档注释
关联代码：`#[derive(Clone)]`

> 项目概况工具；绑定工作区、会话与审批通道后由模型调用。

### 原 L41 · 文档注释
关联代码：`pub fn unbound() -> Self {`

> 构造全 `None` 的占位实例，仅供注册表目录展示。

## `crates/agent/src/tools/registry/aliases.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 工具别名映射、名称解析与 ToolResolver 钩子。

### 原 L12 · 文档注释
关联代码：`pub(super) fn tool_aliases() -> HashMap<&'static str, &'static str> {`

> 工具别名表：把常见替代写法映射到已注册的工具名。

### 原 L15 · 行注释
关联代码：`m.insert("read_file", tool_names::READ);`

> 文件类：旧名字拆到 rig-tools 的具体工具上。

### 原 L28 · 行注释
关联代码：`m.insert("execute", tool_names::SHELL);`

> 执行类：旧 code_executor 统一落到 shell。

### 原 L38 · 文档注释
关联代码：`#[async_trait::async_trait]`

> 工具按需解析钩子（例如 MCP 按需连接）。
> 注册表本身不发起连接：解析必须在**未持有注册表锁**时进行，否则连接流程
> 里的工具注册会与调用方互锁。因此调用方先查注册表、放开锁，再调用本钩子。

### 原 L44 · 文档注释
关联代码：`async fn resolve(&self, name: &str) -> bool;`

> 尝试让 `name` 变得可用；返回 `true` 表示可以重新尝试调用。

### 原 L49 · 文档注释
关联代码：`pub fn get(&self, name: &str) -> Result<ToolEntry> {`

> 按名称查找工具。
> 依次尝试：精确匹配 → 别名 → 忽略大小写；都失败时返回错误。

### 原 L53 · 行注释
关联代码：`if let Some(tool) = self.tools.get(name) {`

> 先做精确匹配。

### 原 L57 · 行注释
关联代码：`if let Some(alias) = self.aliases.get(name) {`

> 再查别名。

### 原 L63 · 行注释
关联代码：`let lower = name.to_lowercase();`

> 最后忽略大小写兜底。

### 原 L73 · 文档注释
关联代码：`pub fn canonical_name(&self, name: &str) -> Option<String> {`

> 解析别名后的规范注册名。

### 原 L92 · 文档注释
关联代码：`pub fn allowed_in_scope(&self, name: &str, allowed: &[String]) -> bool {`

> 判断 `name` 是否落在给定白名单内。
> 两侧都先做别名归一（`read_file` → `read`），因此白名单可以沿用旧名。
> 未注册的名字一律视为「不在范围内」。

### 原 L105 · 文档注释
关联代码：`pub(super) fn matches_selection(&self, name: &str, selection: &[String]) -> bool {`

> 勾选判断：已注册名字走别名归一，未注册的临时工具按原名比较。

## `crates/agent/src/tools/registry/dispatch.rs`

### 原 L1 · 模块文档
关联代码：`use std::future::Future;`

> 工具执行分发：作用域守门、审批判定与结果渲染。

### 原 L14 · 文档注释
关联代码：`pub fn execute(`

> 以 JSON 对象调用工具，不施加调用期作用域限制。
> 返回 JSON 的工具直接解析；返回纯文本的工具则原样包成字符串。
> 不做「解析失败即报错」——工具输出形态本来就允许是文本。

### 原 L26 · 文档注释
关联代码：`pub fn execute_with_policy(`

> 带调用期作用域的调用：`allowed` 为 `None` 表示不限制。
> 这是 Rig 之外三条旁路（deep 路径、MCP 桥接、工作流）的唯一守门点：
> 工具名先归一别名再比对；未勾选时向审批网关请求确认，只有用户拒绝
> 或没有确认通道时才失败。

### 原 L40 · 文档注释
关联代码：`pub fn execute_with_policy_in_session(`

> 同 [`Self::execute_with_policy`]，但把会话归属透传给 shell。

### 原 L51 · 文档注释
关联代码：`pub fn execute_in_workspace(`

> 带工作区的调用：内置工具绑定到 `base`；`None` 时用默认根目录。

### 原 L62 · 文档注释
关联代码：`pub fn execute_in_workspace_with_session(`

> 同 [`Self::execute_in_workspace`]，但附带会话归属。

### 原 L77 · 行注释
关联代码：`if let Some(gate) = self.gate.as_ref() {`

> 不做硬拒绝：未勾选的工具先问用户，只有用户拒绝才失败。

### 原 L114 · 文档注释
关联代码：`async fn run_entry(`

> 真正执行工具条目（审批闸门 + 运行 + 结果渲染）。

### 原 L123 · 行注释
关联代码：`let entry = match base.or(self.root.as_deref()) {`

> deep 路径没有会话工作区，统一绑定到默认根目录，保证相对路径不落进程 CWD。

### 原 L129 · 行注释
关联代码：`if let Some(gate) = &self.gate {`

> 审批闸门：deep 路径没有 Rig 的 dispatch hook，必须在注册表入口
> 走同一套判定，否则同一条策略在两条路径上不一致。

## `crates/agent/src/tools/registry/gates.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 审批/会话门控与策略接线。

### 原 L15 · 文档注释
关联代码：`pub fn set_approval_service(`

> 注入具体审批服务；设置后每次工具运行会包一层补上会话归属。

### 原 L23 · 文档注释
关联代码：`pub(super) fn session_gate(&self, session_id: Option<&str>) -> Option<Arc<dyn ApprovalGate>> {`

> 本次运行使用的审批网关：能拿到会话时包一层，让事件带 `session_id`。

### 原 L34 · 文档注释
关联代码：`pub(super) fn bypasses_approval(name: &str) -> bool {`

> 该工具是否自带用户交互通道、无需工具审批（目前仅 `ask_user`）。

## `crates/agent/src/tools/registry/mod.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 工具注册表：注册、启用开关、别名解析与调用。
> 注册表只做**策略**：保存已构造好的 [`ToolEntry`]（动态工具 + footprint
> 解析器）、维护启用状态与别名。工具的定义、参数校验与错误语义全部来自
> Rig，注册表不重复实现。
> 约束：别名只做「名字 → 已注册工具名」的映射，不会隐式注册新工具。

### 原 L30 · 文档注释
关联代码：`#[derive(Clone)]`

> 工具注册表，维护工具条目、启用状态、来源与别名。
> 派生 `Clone` 用于在锁内取只读快照，放锁后再异步执行工具。

### 原 L37 · 文档注释
关联代码：`sources: HashMap<String, String>,`

> 来源标注：`builtin` 或 `mcp:<server>`。

### 原 L39 · 文档注释
关联代码：`defaults: HashMap<String, bool>,`

> 出厂默认启用状态，用于「恢复默认」。

### 原 L42 · 文档注释
关联代码：`gate: Option<Arc<dyn ApprovalGate>>,`

> 人工确认通道；`None` 表示不启用。

### 原 L44 · 文档注释
关联代码：`approval_service: Option<Arc<crate::tools::approval::ToolApprovalService>>,`

> 具体审批服务（可包一层补会话归属）；`None` 表示没有可包装的实现。

### 原 L46 · 文档注释
关联代码：`root: Option<std::path::PathBuf>,`

> 默认工作区根目录：内置工具（文件类与 shell）始终绑定到它，
> 从不回退到进程 CWD（开发模式下那是 crates/desktop）。

### 原 L49 · 文档注释
关联代码：`subagent_runner: Option<Arc<dyn crate::tools::subagent::SubagentRunner>>,`

> 子代理运行器；`None` 时不暴露 `subagent` 工具。

### 原 L51 · 文档注释
关联代码：`shell_processes: Option<Arc<crate::tools::shell_process::ShellProcesses>>,`

> 后台 shell 进程表；注入后 shell 后台运行与两个控制工具才可用。

### 原 L53 · 文档注释
关联代码：`project_overview: Option<Arc<dyn crate::overview::ProjectOverviewProvider>>,`

> 项目概况提供者；`None` 时工具返回未绑定错误。

### 原 L55 · 文档注释
关联代码：`memory_writer: Option<Arc<dyn crate::tools::remember::MemoryWriter>>,`

> 记忆写入通道；`None` 时 `remember` 工具返回未就绪错误。

### 原 L60 · 文档注释
关联代码：`pub fn new() -> Self {`

> 创建注册表并注册全部内置工具（默认启用）。

### 原 L87 · 行注释
关联代码：`registry.register(`

> 本地跨平台/网络/时间工具。

### 原 L128 · 文档注释
关联代码：`pub fn register(&mut self, name: &str, entry: ToolEntry, enabled: bool) {`

> 注册（或覆盖）一个内置工具，并设置其启用状态。

### 原 L133 · 文档注释
关联代码：`pub fn register_mcp(&mut self, server: &str, name: &str, entry: ToolEntry, enabled: bool) {`

> 注册一个 MCP 工具，来源标为 `mcp:<server>`。

### 原 L139 · 文档注释
关联代码：`fn insert_with_source(&mut self, name: &str, entry: ToolEntry, enabled: bool, source: &str) {`

> 内部注册入口。

### 原 L147 · 文档注释
关联代码：`pub fn apply_builtin_enabled(&mut self, enabled_names: &[String]) {`

> 按配置刷新**内置**工具的启用状态。
> MCP 工具的启用状态由各自服务器配置决定，不能被这份列表覆盖。

### 原 L159 · 文档注释
关联代码：`pub fn is_enabled(&self, name: &str) -> bool {`

> 某个已注册工具当前是否启用（不解析别名）。

### 原 L164 · 文档注释
关联代码：`pub fn is_builtin(&self, name: &str) -> bool {`

> 是否为内置工具（来源标记为 `builtin`）。

### 原 L172 · 文档注释
关联代码：`pub fn default_enabled(&self, name: &str) -> bool {`

> 出厂是否默认启用；MCP 工具在注册时记为 true，重置不覆盖。

### 原 L177 · 文档注释
关联代码：`pub fn reset_builtin_enabled(&mut self) -> Vec<String> {`

> 把内置工具恢复到出厂启用状态，返回重置后的内置启用名单。

### 原 L194 · 文档注释
关联代码：`pub fn set_root(&mut self, root: Option<std::path::PathBuf>) {`

> 注入人工确认通道。
> 设置默认工作区根目录（`None` 表示不绑定，仅供测试）。

### 原 L200 · 文档注释
关联代码：`pub fn set_shell_processes(&mut self, procs: Arc<crate::tools::shell_process::ShellProcesses>) {`

> 注入后台 shell 进程表；shell 后台分支与 `shell_output` / `shell_kill` 依赖它。

### 原 L205 · 文档注释
关联代码：`pub fn set_project_overview_provider(`

> 注入项目概况提供者；注入后 `project_overview` 工具才可用。

### 原 L213 · 文档注释
关联代码：`pub fn set_memory_writer(&mut self, writer: Arc<dyn crate::tools::remember::MemoryWriter>) {`

> 注入记忆写入通道；注入后 `remember` 工具才能写入。

### 原 L218 · 文档注释
关联代码：`pub fn set_subagent_runner(&mut self, runner: Arc<dyn crate::tools::subagent::SubagentRunner>) {`

> 注入子代理运行器；注入后运行期可按会话构造 `subagent` 工具。

### 原 L223 · 文档注释
关联代码：`pub fn has_subagent_runner(&self) -> bool {`

> 是否存在子代理运行器。

### 原 L228 · 文档注释
关联代码：`pub fn subagent_entry(`

> 为某个父会话构造 `subagent` 工具条目；未装配运行器时返回 `None`。
> `agents` 必须是**已按权限收窄**的 `(id, description)` 列表：
> 工具只会在这些 id 中选择，越权请求在工具层失败关闭。

### 原 L246 · 文档注释
关联代码：`pub fn catalog(&self) -> Vec<ToolInfo> {`

> 工具目录：含真实描述、参数 schema 与风险注解，供前端与规划器使用。

### 原 L273 · 文档注释
关联代码：`pub fn list(&self) -> Vec<ToolInfo> {`

> 列出所有工具及其启用状态（供前端展示）。

### 原 L278 · 文档注释
关联代码：`pub fn unregister(&mut self, name: &str) {`

> 移除工具及其启用状态与来源记录。

### 原 L286 · 文档注释
关联代码：`pub fn is_registered(&self, name: &str) -> bool {`

> 判断某个名字是否已注册（不解析别名）。

### 原 L291 · 文档注释
关联代码：`pub fn toggle(&mut self, name: &str, enabled: bool) -> Result<()> {`

> 开关某个已注册的工具；未注册时返回错误。

### 原 L317 · 文档注释
关联代码：`fn echo_entry(name: &str) -> ToolEntry {`

> 构造一个不触碰外部世界的假工具：总是返回 `"ok"`。

### 原 L332 · 文档注释
关联代码：`fn fake_registry(tools: &[&str]) -> ToolRegistry {`

> 只含指定工具的注册表，别名表与真实注册表一致。

### 原 L387 · 行注释
关联代码：`assert!(registry.default_enabled("srv__foo"));`

> MCP 的出厂默认恒为 true，启用与否由服务器配置决定。

### 原 L400 · 文档注释
关联代码：`struct RecordingProvider {`

> 记录绑定信息的假项目概况提供者。

### 原 L572 · 文档注释
关联代码：`struct FixedGate {`

> 固定答复的审批闸门。

### 原 L677 · 行注释
关联代码：`assert!(registry`

> 白名单用旧名，调用用新名。

### 原 L682 · 行注释
关联代码：`assert!(registry`

> 调用用旧名，白名单用新名。

## `crates/agent/src/tools/registry/runtime.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 运行时组合装配：按作用域/策略构造 ToolRuntime 与内置工具绑定。

### 原 L19 · 文档注释
关联代码：`pub fn tool_runtime(&self, allowed: Option<&[String]>) -> ToolRuntime {`

> 组装交给 Rig 的工具集合与策略元数据。

### 原 L24 · 文档注释
关联代码：`pub fn tool_runtime_in(&self, allowed: Option<&[String]>, base: Option<&Path>) -> ToolRuntime {`

> 同 [`Self::tool_runtime`]，但内置文件类工具与 shell 绑定到工作区 `base`。
> `base` 为 `None` 时与 `tool_runtime` 完全一致（相对路径走进程 CWD）。

### 原 L44 · 文档注释
关联代码：`pub fn tool_runtime_with_extra(`

> 同 [`Self::tool_runtime_in`]，但附带一个运行期临时工具（如 `subagent`）。
> 临时工具不经过启用开关与角色工具上限，可见性由构造它的一方收窄。

### 原 L57 · 文档注释
关联代码：`pub fn tool_runtime_with_extras(`

> 同 [`Self::tool_runtime_with_extra`]，但允许附带多个运行期临时工具。

### 原 L85 · 文档注释
关联代码：`pub fn tool_runtime_with_policy(`

> 同 [`Self::tool_runtime_in`]，但按运行级 [`RunPolicy`] 覆盖审批名单。
> 工具不再因 `Deny` 或未勾选而被移除：`Deny` 与 `Ask` 进入确认名单，
> 勾选且规则为 `Allow` 的工具进入放行名单；未命中规则按放行处理。

### 原 L106 · 文档注释
关联代码：`pub fn tool_runtime_with_policy_extras(`

> 同 [`Self::tool_runtime_with_policy`]，但允许附带多个运行期临时工具。
> `ask_user` 自身就是向用户提问的通道，不得再触发工具审批。

### 原 L131 · 行注释
关联代码：`for entry in extras {`

> 运行期临时工具（如绑定父会话的 `subagent`）：可见性已由调用方收窄，
> 这里只按勾选与工具级规则决定放行/确认，不参与角色工具上限。

### 原 L139 · 行注释
关联代码：`if bypasses_approval(&name) {`

> `ask_user` 是向用户提问的通道，始终放行，不再叠加工具审批。

### 原 L164 · 文档注释
关联代码：`pub(super) fn bind_entry(`

> 内置工具换成绑定工作区、进程表与会话的版本；MCP 工具原样返回。

### 原 L206 · 文档注释
关联代码：`fn runtime_from(&self, entries: Vec<ToolEntry>, trusted_root: Option<&Path>) -> ToolRuntime {`

> 由已选定的条目组装 Rig 运行时与策略元数据。

### 原 L219 · 行注释
关联代码：`if name == tool_names::SHELL {`

> shell 的绝对路径写入由自有函数审计（`Writes(Anything)` 会掩盖路径）。

### 原 L242 · 文档注释
关联代码：`pub fn active(&self, _allowed: Option<&[String]>) -> Vec<ToolEntry> {`

> 当前启用的工具集合。
> 勾选列表只决定执行时是否免确认，未勾选工具仍需保留以便经用户确认后执行，
> 因此这里只按启用开关过滤。

### 原 L254 · 文档注释
关联代码：`pub fn to_rig_tools(&self, allowed: Option<&[String]>) -> Vec<rig::tool::DynamicTool> {`

> 把生效的工具转成 Rig 的 [`DynamicTool`](rig::tool::DynamicTool)。
> 注册表存的是 [`ToolEntry`]，但交给 Rig 执行的只有其中的 `tool`——
> 执行形态保持唯一。

### 原 L265 · 文档注释
关联代码：`fn selection_policy(&self, entries: &[ToolEntry], selection: &[String]) -> ToolPolicy {`

> 按勾选列表生成放行/确认名单：勾选放行，未勾选进入确认流程。

### 原 L283 · 文档注释
关联代码：`fn selected_for_policy(`

> 判断工具是否同时落在调用方勾选列表与角色工具上限内。

## `crates/agent/src/tools/remember.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::{Path, PathBuf};`

> `remember` 工具：把一条长期记忆追加到当前记忆源（内置文件或 MCP 桥）。

### 原 L14 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `remember` 工具参数。

### 原 L18 · 文档注释
关联代码：`pub content: String,`

> 要记住的内容。

### 原 L22 · 文档注释
关联代码：`#[async_trait::async_trait]`

> 记忆写入通道：由上层（api）注入具体实现（文件 provider 或 MCP 桥）。

### 原 L25 · 文档注释
关联代码：`async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;`

> 追加一条记忆；`workspace` 为当前会话工作区。

### 原 L29 · 文档注释
关联代码：`#[derive(Clone, Default)]`

> `remember` 工具；绑定写入通道与工作区后由模型调用。

### 原 L37 · 文档注释
关联代码：`pub fn unbound() -> Self {`

> 构造未绑定写入通道的占位实例，仅供注册表目录展示。

### 原 L87 · 文档注释
关联代码：`struct RecordingWriter {`

> 记录调用的测试写入器。

## `crates/agent/src/tools/rig_tools.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::Path;`

> 官方 `rig-tools` 编码工具接入。
> 读写、编辑、搜索、列目录、删除、移动由 `rig-tools` 提供；`shell` 由本项目的
> 跨平台实现（`crate::tools::shell`）接管。它们自带 `annotations` 与按
> 参数计算的 `footprint`，因此审批与并行冲突判定可以原样复用。
> 默认行为：相对路径从进程工作目录解析，绝对路径不受限制；写入仍受审批闸门
> 保护。会话有工作区时，[`workspace_entry`] 把这些工具绑定到该目录。

### 原 L17 · 文档注释
关联代码：`pub fn tool_entries() -> Vec<ToolEntry> {`

> 构造全部 rig-tools 工具条目。

### 原 L30 · 文档注释
关联代码：`pub fn workspace_entry(name: &str, base: &Path) -> Option<ToolEntry> {`

> 构造绑定到工作区 `base` 的内置工具条目；非内置文件类工具返回 `None`。
> 相对路径以 `base` 为基准，绝对路径仍不受限制（`confine` 保持关闭）。

## `crates/agent/src/tools/shell_control.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> `shell_output` 与 `shell_kill` 两个后台进程控制工具。

### 原 L12 · 文档注释
关联代码：`#[derive(Clone, Debug, Default)]`

> 查看后台进程输出与列表。

### 原 L15 · 文档注释
关联代码：`pub procs: Option<Arc<ShellProcesses>>,`

> 后台进程表；未注入时工具不可用。

### 原 L19 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `shell_output` 参数。

### 原 L23 · 文档注释
关联代码：`pub id: String,`

> 进程 id。

### 原 L25 · 文档注释
关联代码：`pub offset: Option<u64>,`

> 读取起始字节偏移；省略时从 0 开始。

### 原 L68 · 文档注释
关联代码：`#[derive(Clone, Debug, Default)]`

> 结束后台进程树。

### 原 L71 · 文档注释
关联代码：`pub procs: Option<Arc<ShellProcesses>>,`

> 后台进程表；未注入时工具不可用。

### 原 L75 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `shell_kill` 参数。

### 原 L79 · 文档注释
关联代码：`pub id: String,`

> 要结束的进程 id。

### 原 L121 · 文档注释
关联代码：`fn render_status(status: &ProcessStatus) -> String {`

> 进程状态的文本展示。

## `crates/agent/src/tools/shell_process.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::{HashMap, HashSet};`

> shell 后台进程表：非阻塞启动、日志增量读取、进程树终止与会话归属。
> 进程输出写进 `<log_dir>/<id>.log`，单文件 10 MB 上限；表内保存状态，
> 监视任务在子进程退出后只更新仍处于 `Running` 的条目。

### 原 L18 · 文档注释
关联代码：`const READ_CHUNK: usize = 256 * 1024;`

> 单次读取的最大字节数。

### 原 L20 · 文档注释
关联代码：`const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;`

> 单个日志文件上限（10 MB）。

### 原 L22 · 文档注释
关联代码：`const LOG_CAP_NOTICE: &str = "[输出已达上限，已停止记录]";`

> 达到上限后追加的提示行。

### 原 L24 · 文档注释
关联代码：`const LOG_BODY_LIMIT: usize = MAX_LOG_BYTES as usize - LOG_CAP_NOTICE.len() - 1;`

> 可写正文的软上限：为提示行（含换行）预留字节。

### 原 L26 · 文档注释
关联代码：`const MAX_LOG_FILES: usize = 200;`

> 日志目录内文件数量上限。

### 原 L29 · 文档注释
关联代码：`#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]`

> 后台进程状态；序列化带标签，如 `{"state":"exited","value":0}`。

### 原 L33 · 文档注释
关联代码：`Running,`

> 正在运行。

### 原 L35 · 文档注释
关联代码：`Exited(i32),`

> 正常退出，携带退出码。

### 原 L37 · 文档注释
关联代码：`Killed,`

> 被主动终止。

### 原 L39 · 文档注释
关联代码：`Failed(String),`

> 启动或等待失败。

### 原 L43 · 文档注释
关联代码：`#[derive(Clone, Debug, Serialize, Deserialize)]`

> 后台进程元信息。

### 原 L46 · 文档注释
关联代码：`pub id: String,`

> 进程 id（`bg-` 前缀）。

### 原 L48 · 文档注释
关联代码：`pub pid: Option<u32>,`

> 系统 pid；无法获取时为 `None`。

### 原 L50 · 文档注释
关联代码：`pub command: String,`

> 启动命令。

### 原 L52 · 文档注释
关联代码：`pub cwd: Option<String>,`

> 工作目录。

### 原 L54 · 文档注释
关联代码：`pub session_id: Option<String>,`

> 所属会话 id。

### 原 L56 · 文档注释
关联代码：`pub started_at_ms: u64,`

> 启动时间（Unix 毫秒）。

### 原 L58 · 文档注释
关联代码：`pub status: ProcessStatus,`

> 当前状态。

### 原 L60 · 文档注释
关联代码：`pub log_path: String,`

> 日志文件路径。

### 原 L64 · 文档注释
关联代码：`#[derive(Clone, Debug, Serialize, Deserialize)]`

> 增量读取结果。

### 原 L67 · 文档注释
关联代码：`pub output: String,`

> 本次读到的输出。

### 原 L69 · 文档注释
关联代码：`pub next_offset: u64,`

> 下次读取应使用的偏移。

### 原 L71 · 文档注释
关联代码：`pub status: ProcessStatus,`

> 读取时的进程状态。

### 原 L75 · 文档注释
关联代码：`#[derive(Clone, Debug, Serialize, Deserialize)]`

> 进程状态变更事件。

### 原 L78 · 文档注释
关联代码：`pub id: String,`

> 进程 id。

### 原 L80 · 文档注释
关联代码：`pub status: ProcessStatus,`

> 新状态。

### 原 L84 · 文档注释
关联代码：`pub type ProcessNotify = Arc<dyn Fn(ProcessEvent) + Send + Sync>;`

> 状态变化通知回调。

### 原 L87 · 文档注释
关联代码：`pub struct ShellProcesses {`

> 后台进程表。

### 原 L103 · 文档注释
关联代码：`pub fn new(log_dir: PathBuf) -> Self {`

> 创建进程表，日志写入 `log_dir`。

### 原 L112 · 文档注释
关联代码：`pub fn with_notify(mut self, notify: ProcessNotify) -> Self {`

> 设置状态变化通知回调。

### 原 L126 · 文档注释
关联代码：`pub async fn start(`

> 启动后台进程并立即返回，不等待其退出。

### 原 L156 · 行注释
关联代码：`cmd.process_group(0);`

> 独立进程组，便于按组终止整棵进程树。

### 原 L217 · 文档注释
关联代码：`pub fn read(&self, id: &str, offset: u64) -> Result<ReadResult, ToolExecutionError> {`

> 按字节偏移增量读取日志；越界 offset 返回空输出且不报错。

### 原 L244 · 文档注释
关联代码：`pub fn list(&self) -> Vec<ProcessInfo> {`

> 列出全部进程，按启动时间倒序。

### 原 L251 · 文档注释
关联代码：`pub async fn kill(&self, id: &str) -> bool {`

> 终止指定进程树；未知或已终态返回 `false` 且不改写状态。

### 原 L273 · 文档注释
关联代码：`pub async fn kill_all(&self) {`

> 终止全部存活进程。

### 原 L288 · 文档注释
关联代码：`pub async fn kill_session(&self, session_id: &str) {`

> 终止指定会话名下的存活进程。

### 原 L306 · 文档注释
关联代码：`pub(crate) fn gc_logs(&self) {`

> 清理最旧日志，数量控制在 [`MAX_LOG_FILES`] 内，不删运行中进程的日志。

### 原 L335 · 行注释
关联代码：`if logs.len() < MAX_LOG_FILES {`

> 预留一个位置给即将新建的日志。

### 原 L363 · 文档注释
关联代码：`fn next_id(table: &HashMap<String, ProcessInfo>) -> String {`

> 生成未占用的进程 id。

### 原 L374 · 文档注释
关联代码：`async fn forward_pipe<R>(mut reader: R, log: Arc<Mutex<LogFile>>)`

> 把管道内容追加到受限日志文件。

### 原 L392 · 文档注释
关联代码：`pub(crate) struct LogFile {`

> 受限日志文件：到上限后停止追加并写一次提示行。

### 原 L400 · 文档注释
关联代码：`pub(crate) fn create(path: impl AsRef<Path>) -> std::io::Result<Self> {`

> 创建（或截断）日志文件。

### 原 L410 · 文档注释
关联代码：`pub(crate) fn append(&mut self, data: &[u8]) {`

> 追加一段字节；超过上限时截断到上限并追加提示行。

### 原 L421 · 行注释
关联代码：`let mut take = room;`

> 回退到 UTF-8 字符边界，避免截断半个字符。

### 原 L446 · 文档注释
关联代码：`fn decode_utf8_chunk(bytes: &[u8]) -> (String, usize) {`

> 解码一段可能被截断的 UTF-8：尾部不完整字符留给下一次读取，非法字节跳过。

### 原 L475 · 文档注释
关联代码：`async fn kill_pid_tree(pid: u32) {`

> 终止整个进程树。

### 原 L488 · 行注释
关联代码：`let _ = tokio::process::Command::new("kill")`

> 负 pid 表示整个进程组。

### 原 L498 · 文档注释
关联代码：`fn kill_pid_tree_blocking(pid: u32) {`

> 同步终止整个进程树（仅用于 `Drop` 兜底）。

### 原 L574 · 文档注释
关联代码：`async fn wait_stopped(procs: &ShellProcesses, id: &str) {`

> 等待短命令退出（PowerShell 冷启动可能超过 500ms）。

### 原 L586 · 行注释
关联代码：`tokio::time::sleep(Duration::from_millis(100)).await;`

> 等转发任务把管道残余内容写入日志。

## `crates/agent/src/tools/shell.rs`

### 原 L1 · 模块文档
关联代码：`use std::process::Stdio;`

> 跨平台 shell 工具。
> 之前 `shell` 依赖 `rig-tools` 的 `sh -c`，Windows 上必须有 Git Bash。这里改为
> 按平台选择解释器：Windows 依次探测 `pwsh`、`powershell`、`cmd`，Unix 用 `sh`。
> 解释器只探测一次并缓存。

### 原 L16 · 文档注释
关联代码：`const MAX_OUTPUT_BYTES: usize = 10 * 1024 * 1024;`

> stdout + stderr 合计上限。

### 原 L19 · 文档注释
关联代码：`pub const DEFAULT_SHELL_TIMEOUT_SECS: u64 = 300;`

> shell 默认超时秒数：未指定 `timeout_secs` 时也必须受约束，避免后台进程无限挂起。

### 原 L22 · 文档注释
关联代码：`fn effective_timeout(timeout_secs: Option<u64>) -> Duration {`

> 把可选超时换算成实际使用的时长：`None` 用默认值，`Some(0)` 至少 1 秒。

### 原 L31 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> shell 参数。

### 原 L35 · 文档注释
关联代码：`pub command: String,`

> 要执行的命令。

### 原 L37 · 文档注释
关联代码：`pub cwd: Option<String>,`

> 工作目录；省略时用进程当前目录。

### 原 L39 · 文档注释
关联代码：`pub timeout_secs: Option<u64>,`

> 超时秒数；省略时使用默认超时（300 秒）。

### 原 L41 · 文档注释
关联代码：`#[serde(default)]`

> 是否后台运行；`true` 时立即返回进程句柄，不等待退出。

### 原 L46 · 文档注释
关联代码：`#[derive(Clone, Debug, Default)]`

> 跨平台 shell 工具。

### 原 L49 · 文档注释
关联代码：`pub base: Option<std::path::PathBuf>,`

> 工作区根目录：未指定 `cwd` 时用它，相对 `cwd` 也以它为基准；`None` 为进程 CWD。

### 原 L51 · 文档注释
关联代码：`pub procs: Option<std::sync::Arc<crate::tools::shell_process::ShellProcesses>>,`

> 后台进程表；`None` 时后台运行不可用。

### 原 L53 · 文档注释
关联代码：`pub session_id: Option<String>,`

> 所属会话 id，写入后台进程记录。

### 原 L106 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, PartialEq, Eq)]`

> 解释器类型。

### 原 L116 · 文档注释
关联代码：`pub(crate) fn shell_kind() -> ShellKind {`

> 探测一次并缓存解释器。

### 原 L148 · 文档注释
关联代码：`fn pwsh_major() -> Option<u32> {`

> 探测 pwsh 主版本号（缓存）；运行失败时返回 `None`。

### 原 L167 · 文档注释
关联代码：`fn rewrite_for_legacy_pwsh(command: &str) -> String {`

> PowerShell <7 不支持 `&&`；用 `; if($?) { … }` 近似短路语义。

### 原 L177 · 文档注释
关联代码：`pub(crate) fn build_command(shell: ShellKind, command: &str) -> tokio::process::Command {`

> 构造命令；Windows 的 PowerShell 与 cmd 走不同的参数形态。

### 原 L212 · 文档注释
关联代码：`pub use agent_core::util::extract_abs_paths;`

> 提取命令串中出现的绝对路径（Windows 盘符形式与 Unix `/...` 起始形式）。
> 实现已下沉到 `agent_core::util`，此处保留同名转出以兼容既有调用点。

### 原 L217 · 文档注释
关联代码：`fn resolve_cwd(cwd: Option<&str>, base: Option<&std::path::Path>) -> Option<std::path::PathBuf> {`

> 解析工作目录：相对 `cwd` 以 `base` 为基准，`PathBuf::join` 遇到绝对路径直接采用它。

### 原 L232 · 行注释
关联代码：`let dir = resolve_cwd(args.cwd.as_deref(), base);`

> `PathBuf::join` 遇到绝对路径会直接采用它，因此绝对 cwd 不受工作区约束。

### 原 L274 · 文档注释
关联代码：`async fn kill_process_tree(pid: Option<u32>) {`

> 超时后杀掉整个进程树；Unix 上 `kill_on_drop` 已杀主进程，这里补一刀。

### 原 L289 · 文档注释
关联代码：`pub fn render_shell_output(exit: Option<i32>, stdout: &str, stderr: &str) -> String {`

> 渲染统一输出：首行退出码，随后 stdout，非空 stderr 前加分隔。

### 原 L309 · 文档注释
关联代码：`pub fn truncate_middle(text: &str, limit: usize) -> String {`

> 保留首尾、压缩中间的截断。

## `crates/agent/src/tools/subagent.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> `subagent` 工具：让模型按 description 自选子代理，交给运行器后台执行。
> 工具本身不执行 agent：它只持有 [`SubagentRunner`]，把「启动哪个 agent、
> 干什么」原样转交。真正的子会话创建、后台调度与回报由 `api` 层实现，
> 因此本模块可以在不依赖上层的前提下单测参数校验与权限收窄。

### 原 L15 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]`

> 主 agent 交给子代理的结构化任务简报。

### 原 L18 · 文档注释
关联代码：`pub goal: String,`

> 一句话目标（必填；缺省时回退为 prompt 原文并记录 missing_brief）。

### 原 L20 · 文档注释
关联代码：`#[serde(default)]`

> 执行约束（可选）。

### 原 L23 · 文档注释
关联代码：`#[serde(default)]`

> 期望产出 / 验收标准（可选）。

### 原 L28 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 启动子代理的请求；`parent_session_id` 由运行期工具实例绑定，模型不可指定。

### 原 L34 · 文档注释
关联代码：`pub task_id: Option<String>,`

> 续跑已有子任务时由模型回传；`None` 表示新建子会话。

### 原 L36 · 文档注释
关联代码：`pub brief: Option<SubagentBrief>,`

> 主 agent 显式给出的任务简报；`None` 为兼容旧调用。

### 原 L40 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]`

> 启动成功后返回给模型的句柄。

### 原 L47 · 文档注释
关联代码：`#[async_trait]`

> 子代理运行器：由上层实现，负责子会话与后台执行。

### 原 L50 · 文档注释
关联代码：`async fn run(&self, request: SubagentRequest) -> agent_core::error::Result<SubagentSpawn>;`

> 启动（或续跑）一个子代理任务，立即返回句柄，不等待执行完成。

### 原 L54 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `subagent` 工具参数。

### 原 L58 · 文档注释
关联代码：`pub agent: String,`

> 目标 agent id，必须是描述中列出的可见项。

### 原 L60 · 文档注释
关联代码：`pub prompt: String,`

> 交给子代理的任务说明。

### 原 L62 · 文档注释
关联代码：`#[serde(default)]`

> 之前启动返回的 task id；提供时续跑同一子会话。

### 原 L65 · 文档注释
关联代码：`#[serde(default)]`

> 结构化任务简报：目标/约束/期望产出；提供时以简报为准，缺失字段才回退。

### 原 L70 · 文档注释
关联代码：`#[derive(Clone)]`

> 运行期绑定父会话与可用 agent 列表的 `subagent` 工具。

### 原 L75 · 文档注释
关联代码：`agents: Arc<Vec<(String, String)>>,`

> 经权限收窄后的可见 `(id, description)`。

### 原 L80 · 文档注释
关联代码：`pub fn new(`

> 用运行期上下文构造工具实例。

### 原 L93 · 文档注释
关联代码：`fn resolve(&self, requested: &str) -> Result<&str, ToolExecutionError> {`

> 解析模型给出的 id；大小写不敏感，未知时返回错误（失败关闭）。

### 原 L183 · 文档注释
关联代码：`#[derive(Default)]`

> 记录调用并返回固定句柄的替身。

### 原 L358 · 行注释
关联代码：`assert_eq!(calls[0].agent_id, "reviewer");`

> 大小写归一后转发规范 id。

## `crates/agent/src/tools/task_executor.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> 任务执行器接口：todo 与 dag 两种任务共享的上层边界。
> 任务计划一旦产出（线性清单或依赖图），就交给对应执行器推进到终态；
> 主模型拿到的是执行摘要，不再逐项接管执行。

### 原 L11 · 文档注释
关联代码：`#[derive(Clone, Debug)]`

> 任务计划载荷：两种任务类型。

### 原 L14 · 文档注释
关联代码：`Todo(Vec<TodoItem>),`

> 线性清单（`todo_write`）。

### 原 L16 · 文档注释
关联代码：`Dag(DagRequest),`

> 依赖图（`plan_dag`）。

### 原 L20 · 文档注释
关联代码：`#[derive(Clone, Debug, Default, PartialEq, Eq)]`

> 一次任务执行的结果摘要。

### 原 L23 · 文档注释
关联代码：`pub summary: String,`

> 返回给主模型的摘要文本。

### 原 L25 · 文档注释
关联代码：`pub completed: usize,`

> 成功完成的项数。

### 原 L27 · 文档注释
关联代码：`pub failed: usize,`

> 失败的项数。

### 原 L29 · 文档注释
关联代码：`pub skipped: usize,`

> 被跳过的项数。

### 原 L33 · 文档注释
关联代码：`#[async_trait]`

> 任务执行器：把一份任务计划推进到终态。
> 实现按任务类型注入（清单 / 依赖图），共享节点回合执行与状态持久化。

### 原 L38 · 文档注释
关联代码：`async fn run(&self, plan: TaskPlan) -> Result<TaskRunOutcome, String>;`

> 执行任务计划，返回摘要；`Err` 表示执行入口或整体失败。

## `crates/agent/src/tools/task.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 任务工具共享的运行期状态：模式锁定与任务状态持久化。

### 原 L10 · 文档注释
关联代码：`#[async_trait]`

> 任务状态持久化：由上层实现（写 `session_task_state`）。

### 原 L13 · 文档注释
关联代码：`async fn save(&self, session_id: &str, mode: TaskMode, payload: &str) -> Result<(), String>;`

> 保存一次任务表示；`payload` 是完整 JSON。

### 原 L17 · 文档注释
关联代码：`pub struct TaskTurn {`

> 一回合的任务工具共享状态。

### 原 L20 · 文档注释
关联代码：`pub chosen: Arc<Mutex<Option<TaskMode>>>,`

> auto 模式下首次任务工具调用写入锁定；手动模式预置为对应值。

### 原 L26 · 文档注释
关联代码：`pub fn new(session_id: impl Into<String>, store: Arc<dyn TaskStateStore>) -> Self {`

> 新建回合状态；`None` 表示 auto 尚未选择。

### 原 L35 · 文档注释
关联代码：`pub fn pinned(`

> 以指定模式预置锁定（手动模式使用）。

### 原 L48 · 文档注释
关联代码：`pub async fn claim(&self, mode: TaskMode) -> Result<(), String> {`

> 认领一种任务表示；已锁定为另一模式时失败关闭。

### 原 L63 · 文档注释
关联代码：`pub async fn current(&self) -> Option<TaskMode> {`

> 当前生效模式。

## `crates/agent/src/tools/todo_write.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> `todo_write` 工具：维护会话的线性任务清单。

### 原 L15 · 文档注释
关联代码：`const STATUSES: [&str; 3] = ["pending", "in_progress", "completed"];`

> 合法状态值。

### 原 L18 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, JsonSchema)]`

> `todo_write` 参数：每次调用重写整张表。

### 原 L22 · 文档注释
关联代码：`pub todos: Vec<TodoItem>,`

> 完整任务清单，顺序即展示顺序。

### 原 L26 · 文档注释
关联代码：`#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]`

> 单个清单项。

### 原 L30 · 文档注释
关联代码：`pub id: String,`

> 稳定 id，同一清单内唯一。

### 原 L32 · 文档注释
关联代码：`pub content: String,`

> 任务说明。

### 原 L34 · 文档注释
关联代码：`pub status: String,`

> `pending` / `in_progress` / `completed`。

### 原 L38 · 文档注释
关联代码：`#[derive(Clone)]`

> 绑定单回合状态的 `todo_write` 工具。

### 原 L42 · 文档注释
关联代码：`executor: Option<Arc<dyn TaskExecutor>>,`

> 任务执行器；注入后清单落库即执行，未注入时只落库（测试/旁路）。

### 原 L47 · 文档注释
关联代码：`pub fn new(turn: Arc<TaskTurn>) -> Self {`

> 用回合状态构造。

### 原 L55 · 文档注释
关联代码：`pub fn with_executor(mut self, executor: Arc<dyn TaskExecutor>) -> Self {`

> 注入任务执行器：清单落库后由它执行到终态。

### 原 L61 · 文档注释
关联代码：`pub async fn apply(&self, args: TodoWriteArgs) -> Result<String, String> {`

> 校验并持久化清单；成功返回渲染后的文本。

### 原 L89 · 文档注释
关联代码：`fn validate(args: &TodoWriteArgs) -> Result<(), String> {`

> 校验 id 唯一、状态合法、至多一个 `in_progress`。

### 原 L116 · 文档注释
关联代码：`fn render(todos: &[TodoItem]) -> String {`

> 渲染成模型可读的文本。

## `crates/agent/src/tools/toolchain_status.rs`

### 原 L1 · 模块文档
关联代码：`use schemars::JsonSchema;`

> 运行时探测结果工具。
> 把 [`RuntimeDetector`] 的本地探测结果（已安装运行时 + 版本 + 路径）转成文本，
> 供模型在决策构建前先确认环境支持（node/python/go 等）。只读，不访问网络。

### 原 L14 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]`

> `toolchain_status` 的参数（空，保留以便未来扩展）。

### 原 L18 · 文档注释
关联代码：`const ALL_TYPES: &[RuntimeType] = &[`

> 探测所有受支持运行时类型。

### 原 L32 · 文档注释
关联代码：`fn format_info(info: Option<RuntimeInfo>) -> String {`

> 探测运行时列表的可读文本。

### 原 L55 · 文档注释
关联代码：`async fn collect_status() -> String {`

> 探测运行时列表（`display_name` 默认为 snake_case 类型名）。

### 原 L69 · 文档注释
关联代码：`#[derive(Clone, Copy, Debug, Default)]`

> 运行时探测结果工具。

## `crates/agent/src/workflow/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod models;`

> 工作流定义与扫描。
> 这两个模块原属 `features::workflow`，因 `orchestrator::pipeline_adapter`
> 需要把 `WorkflowDef` 转成 `ExecutionPlan` 而下沉到引擎层；
> `features::workflow::{models, scanner}` 保留同名转出。

## `crates/agent/src/workflow/models.rs`

### 原 L1 · 模块文档
关联代码：`pub use agent_core::workflow_models::*;`

> 工作流定义的序列化模型（定义位于共享底层 `agent_core::workflow_models`）。
> 此处保留同名转出，供 `agent` 内部与既有引用使用。

## `crates/agent/src/workflow/scanner.rs`

### 原 L1 · 模块文档
关联代码：`pub use agent_core::workflow_scanner::*;`

> 工作流扫描（转发到共享底层 `agent_core::workflow_scanner`）。
