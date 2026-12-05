# 实施计划：会话记录原文留痕 + 右侧停靠表格视图

- 日期：2026-12-05
- 设计：`docs/design/2026-12-05-session-trace-and-panel-design.md`
- PRD：`docs/prd/session-trace-panel.md`
- OpenSpec change：`openspec/changes/session-llm-trace/`
- 关联旧 change：`session-turn-log`（本 change 在其时间线之上叠加 LLM 原文留痕）

> 读者假设：会写 Rust/React、但没读过本仓库。所有“文件/符号/签名/测试”都写死；
> 遇到计划没写死的地方，按仓库既有风格做合理选择（`cargo make` 为唯一命令入口，注释用简体中文）。

## 0. 执行约定

- 每个任务都是 TDD：先写会失败的测试，再写最小实现，最后 `cargo make <task>` 验证。
- Rust 注释简体中文；标识符/日志/错误 Display 保持英文；禁止 `unwrap/expect`（`crates/desktop/clippy.toml`）。
- 前端用 pnpm；类型检查 `cargo make ui-typecheck`，测试 `cargo make ui-test-one <file>`。
- 每完成一个阶段跑一次 `cargo make rust-test`；全部完成后跑一次 `cargo make ci` + `cargo make docs-check` + `cargo make board-check` + `cargo make flow-check`。

## 1. 数据层：`session_llm_traces` 表与仓储

### 任务 1.1 建表
- 文件：`crates/core/src/db/repository.rs`（`init_tables`，紧邻 `session_turn_logs` 定义，约 353 行后）。
- 步骤：追加 `CREATE TABLE IF NOT EXISTS session_llm_traces (...)` 与索引 `idx_llm_traces_turn(turn_id, seq)`、`idx_llm_traces_session(session_id, started_at DESC)`。列见 1.2 的结构体。
- 说明：`init_tables` 用 `IF NOT EXISTS`，旧库启动自动建表，不进 `migrate_tables`。

### 任务 1.2 模型
- 文件：`crates/core/src/db/models.rs`（`TurnLogEntry` 附近，约 355 行）。
- 新增（`#[derive(Debug, Clone, Serialize, Deserialize)]`）：
  ```rust
  pub struct LlmTraceRecord {
      pub id: String,
      pub turn_id: String,
      pub session_id: String,
      pub seq: i64,
      pub stage: String,        // route/plan/answer/review/worker:<name>/tool_round
      pub round: Option<i64>,   // 工具循环轮次(0 基)，非循环为 None
      pub model_id: Option<String>,
      pub started_at: String,   // RFC3339
      pub elapsed_ms: Option<i64>,
      pub request_tokens: Option<i64>,
      pub response_tokens: Option<i64>,
      pub request_json: String,   // 完整原文对象
      pub response_json: String,  // 完整原文对象
      pub is_truncated: bool,     // 触发 5MB 安全上限
      pub is_error: bool,
      pub error: Option<String>,
  }
  pub struct LlmTraceSummary {   // 列表用，不含原文
      pub id: String, pub turn_id: String, pub session_id: String, pub seq: i64,
      pub stage: String, pub round: Option<i64>, pub model_id: Option<String>,
      pub started_at: String, pub elapsed_ms: Option<i64>,
      pub request_tokens: Option<i64>, pub response_tokens: Option<i64>,
      pub is_truncated: bool, pub is_error: bool, pub error: Option<String>,
  }
  ```
- `is_truncated`/`is_error` 以 INTEGER 存 0/1。

### 任务 1.3 仓储
- 文件：新建 `crates/core/src/db/llm_trace_repo.rs`；在 `crates/core/src/db/mod.rs` 或 `repository.rs` 的既有模块声明处登记（跟随 `turn_log_repo` 的声明方式）。
- 方法（`impl Database`，`&self` 模式，与 `turn_log_repo.rs` 一致）：
  ```rust
  pub fn insert_llm_trace(&self, rec: &LlmTraceRecord) -> Result<()>;
  pub fn list_llm_traces(&self, turn_id: &str) -> Result<Vec<LlmTraceSummary>>; // seq ASC
  pub fn get_llm_trace(&self, id: &str) -> Result<Option<LlmTraceRecord>>;
  ```
- `insert_llm_trace` 前调用 `sanitize_trace(json)`：`request_json/response_json` 超过 **5MB** 时截断到 5MB 并以 `…[truncated]` 结尾，置 `is_truncated=true`。
- 测试（`#[cfg(test)] mod tests`，用 `Database::new_test()`）：
  - `round_trip_preserves_raw`：写入含大中文原文的记录，读回逐字相等、`is_truncated=false`。
  - `oversize_marks_truncated`：构造 >5MB 的 `request_json`，读回 `is_truncated=true` 且长度 ≤ 5MB+标记。
  - `list_orders_by_seq`：同 turn 写 3 条乱序 seq，读回升序。
  - `get_unknown_returns_none`。
  - `delete_session_cascades_traces`：`delete_session` 后 `list_llm_traces` 为空（需同时改 `session_repo.rs` 的 `delete_session`，见任务 1.4）。

### 任务 1.4 级联删除
- 文件：`crates/core/src/db/session_repo.rs`（约 103 行 `DELETE FROM session_turn_logs` 旁）。
- 追加 `DELETE FROM session_llm_traces WHERE session_id = ?1`。

验证：`cargo make rust-test`（core 包相关用例通过）。

## 2. 采集骨架：trace sink 与回合缓冲

### 任务 2.1 核心 trait
- 文件：`crates/core/src/llm_trace.rs`（新建）+ 在 `crates/core/src/lib.rs` 导出 `pub mod llm_trace;`。
- 内容：
  ```rust
  use crate::db::models::LlmTraceRecord;
  /// LLM 原文留痕出口：实现方负责落库/推送，调用方只投递，不阻塞。
  pub trait LlmTraceSink: Send + Sync {
      fn record(&self, rec: LlmTraceRecord);
  }
  /// 传给下层调用的上下文：谁在记录 + 属于哪个回合/阶段。
  #[derive(Clone)]
  pub struct TraceCtx {
      pub sink: std::sync::Arc<dyn LlmTraceSink>,
      pub turn_id: String,
      pub session_id: String,
      pub stage: String,
  }
  impl TraceCtx {
      pub fn child(&self, stage: &str) -> Self { /* 复制并替换 stage */ }
  }
  ```
- 单测 `trace_ctx_child_keeps_sink`：`child()` 后 `sink` 同一指针、`turn_id/session_id` 不变、`stage` 变化。

### 任务 2.2 回合 trace 缓冲
- 文件：`crates/api/src/state.rs`（`TurnLogBook` 旁，约 244 行）。
- 新增 `pub struct TurnTraceBook`：持 `events: Option<Arc<dyn EventSink>>` 与 `buffers: StdMutex<HashMap<String, Vec<LlmTraceRecord>>>`。
  - `pub fn begin(&self, turn_id: &str, session_id: &str)`：建空 vec。
  - `impl LlmTraceSink for TurnTraceBook` 的 `record`：给 `rec.seq` 赋本回合递增序号（若调用方未定），推**摘要事件** `llm_trace`（见 2.3），push 到 buffer。
  - `pub fn drain(&self, turn_id: &str) -> Vec<LlmTraceRecord>`：回合结束时取出，供落库。
  - `#[cfg(test)] pub fn headless()`。
- `AppState` 增加字段 `pub llm_traces: Arc<TurnTraceBook>`，在 `AppState::new`（约 212 行 `turn_logs` 旁）构造。
- 测试：`record_assigns_increasing_seq`、`drain_empties_buffer`。

> 关键选择：`record` 只入内存 + 推摘要事件；**原文在 `finish` 时随 drain 落库**，避免每个子调用都 await 一次 DB 锁。回合 `finish` 处（`state.rs` 约 531 行 `db.insert_turn_log` 后）追加：`for rec in self.llm_traces.drain(turn_id) { db.insert_llm_trace(&rec) }`。如果下游 `finish` 拿不到 db 锁的时序有问题，改为在 `TurnLogBook::finish` 返回值里带出 records。

### 任务 2.3 实时事件
- `llm_trace` 负载（只摘要，不含 `request_json/response_json`）：
  ```json
  { "session_id": "...", "turn_id": "...", "trace": { LlmTraceSummary } }
  ```
- 测试：`record_emits_summary_without_raw`（用一个记录 emit 的假 EventSink，断言 payload 不含 `request_json`）。

## 3. 埋点：router / planner / fast_loop / deep

### 任务 3.1 意图路由
- 文件：`crates/llm/src/intent/router.rs`。
- `IntentRouter` 增加 `trace: Mutex<Option<TraceCtx>>` 与 `pub async fn set_trace(&self, ctx: Option<TraceCtx>)`；或让 `decompose` 接受可选 ctx（二选一，优先显式参数以免跨请求串味）。**采用**：新增 `pub async fn decompose_traced(&self, ctx: RouteContext<'_>, trace: Option<TraceCtx>) -> Decomposition`，`decompose` 委托它并传 `None`。
- 在 `decompose_inner` 内，记录一次 `stage="route"` 的请求/响应：
  - 请求对象：`{ "kind":"route", "system": <路由 system prompt>, "user": <路由 user prompt>, "history": [...] }`（由 `decompose_inner` 组装 prompt 处就地捕获，允许只含最终拼接后的 system/user 字符串）。
  - 响应对象：`{ "intents":[ids], "source": <decision source>, "confidence": <..> }` + 原始模型文本（若 decomposer 已解析则存解析前 `raw`）。
- 若 `decomposer` 内部已把请求发到 provider，最省事做法是让 `decomposer` 的 `decompose`/`narrow_scope` 返回 `(parsed, raw_request_json, raw_response_text)`；不得改变其错误语义（仍返回解析结果）。
- 测试：`decompose_traced_records_one_route_trace`（用 mock decomposer，断言 sink 收到 1 条 `stage=="route"`，`request_json` 含 user 文本，`response_json` 含意图）。
- 调用点：`crates/api/src/session.rs`（约 1920 行 `router.decompose(...)`）改为传 `Some(trace)`；trace 的 `stage="route"`、`turn_id` 取当前回合。

### 任务 3.2 规划器
- 文件：`crates/agent/src/orchestrator/planner.rs`（`call_planner` 约 129–168 行）。
- `LlmPlanner` 增加 `trace: Option<TraceCtx>` 字段 + `pub fn with_trace(self, trace: Option<TraceCtx>) -> Self`；`call_planner` 内构造 `planner_system/user_message` 后、调用前后记一条 `stage="plan"`：
  - 请求：`{ "kind":"plan", "system": planner_system, "user": user_message, "tools_enabled": bool, "tool_lines": [...] }`
  - 响应：`{ "kind":"plan", "raw": content }`
- 测试：`call_planner_records_request_and_response`（mock provider 返回固定串，断言 sink 记录 1 条 `stage=="plan"`，请求含 goal、响应对应 content）。
- 调用点：`crates/api/src/session.rs` 构造 planner 处（`generate_plan_with_policy` 内，约 3131 行附近）`.with_trace(Some(trace))`。

### 任务 3.3 快速执行（含工具轮次重建）
- 文件：`crates/agent/src/fast_loop.rs`。
- `ToolLoop` 增加 `trace: Option<TraceCtx>` + `pub fn with_trace(self, trace: Option<TraceCtx>) -> Self`。
- 在 `run_stream` 内维护“重建 transcript”：起始 `Vec<Message>` 复制自入参 `messages`。
  - 收到 `ToolCall` 前，若这是某轮的首个可观测事件，记 `round=r` 的请求：`{ "kind":"tool_round", "round": r, "messages": transcript, "tools": enabled_tools }`；收到文本增量累积为 assistant 文本。
  - 收到 `ToolCall` → 记入 response（`tool_calls:[{name,arguments}]`）、往 transcript 追加 assistant(tool_call)。
  - 收到 `ToolResult` → 往 transcript 追加 tool(result)，并记该轮 response 的收尾。
  - 收到 `Done`/最终文本 → 记最后一条 `round=r` 响应 `{ "kind":"tool_round", "text": 累积文本 }`；`round` 每完成一轮工具往返 +1。
  - 每轮请求/响应各记 1 条（stage=`execute`，`round` 从 0）。
- 工具轮次是**重建**：UI 用 `is_reconstructed=true` 标注（在 response_json 里放 `{ "reconstructed": true }`）。
- 测试：`run_stream_rebuilds_two_tool_rounds`（mock provider/工具：第 1 轮 ToolCall→ToolResult，第 2 轮文本结束；断言 sink 收到 round 0、1 的请求/响应，transcript 顺序为 user→assistant(call)→tool(result)）。
- 调用点：`crates/api/src/session.rs`（约 2422 行 `ToolLoop::new(...)`）`.with_trace(Some(trace))`；同时删掉旧的“完整提示词/模型生成”两条内联 detail 记录（或保留但标注 legacy，避免重复；优先删除，时间线仍有 question/execute 条目的摘要）。

### 任务 3.4 深度执行 worker / critic
- 文件：`crates/agent/src/orchestrator/runtime.rs`、`dispatcher.rs`、`workers/*.rs`、`critic/agent.rs`（按实际 provider 调用点）。
- 让 runtime/dispatcher 接收 `Option<TraceCtx>` 并向下透传；每个 worker 的 LLM 调用前后按 3.2 同构记 `stage="worker:<name>"` / `"review"`（critic）。
- 范围控制：先在 `runtime.rs` 的 worker 分发处埋一个通用包装（若所有 worker 都经同一处调用 provider，则只改一处）；逐 worker 补丁按调用点分散时，本任务允许拆成子任务，先覆盖 thinker / code_editor / reviewer 三个高频 worker，其余 worker 留 TODO（在 tasks.md 标注 V2）。
- 测试：`runtime_passes_trace_to_worker`（mock worker 记录收到的 trace 非空）；至少一个真实 worker 的请求/响应被记。

## 4. IPC / 协议

### 任务 4.1 协议常量
- 文件：`crates/protocol/src/methods.rs`（约 38–40 行 `SESSION_GET_TURN_*` 旁）。
- 追加：
  ```rust
  pub const SESSION_GET_LLM_TRACES: &str = "session.get_session_llm_traces";
  pub const SESSION_GET_LLM_TRACE: &str = "session.get_session_llm_trace";
  ```

### 任务 4.2 api 查询
- 文件：`crates/api/src/session.rs`（约 783 行 `get_session_turn_log` 旁）。
- 追加：
  ```rust
  pub async fn get_session_llm_traces(state: &AppState, turn_id: String)
      -> Result<Vec<agent_core::db::models::LlmTraceSummary>>;
  pub async fn get_session_llm_trace(state: &AppState, id: String)
      -> Result<Option<agent_core::db::models::LlmTraceRecord>>;
  ```
- 测试：`get_session_llm_traces_returns_summaries`（先用 repo 写入，再经 api 读回，断言不含原文——类型本身已保证）。

### 任务 4.3 server 路由
- 文件：`crates/server/src/methods/session.rs`（约 168–180 行）新增两个 handler（仿 `get_session_turn_logs/log`）。
- 文件：`crates/server/src/dispatch.rs`（约 119–124 行）新增两个 match 分支。
- 测试：`cargo make server-test` 中新增/扩展 dispatch 测试，断言两个 method 名路由到 handler 且返回形状正确。

## 5. 前端：类型、store、API

### 任务 5.1 类型与 rpc
- 文件：`crates/desktop/frontend/src/api/session.ts`（约 240 行后）。
- 追加 `LlmTraceSummary`、`LlmTraceRecord`（与后端字段一致）、`LlmTraceEvent { session_id; turn_id; trace: LlmTraceSummary }`。
- 追加：
  ```ts
  export async function getSessionLlmTraces(turnId: string): Promise<LlmTraceSummary[]>
  export async function getSessionLlmTrace(id: string): Promise<LlmTraceRecord | null>
  ```

### 任务 5.2 store
- 文件：`crates/desktop/frontend/src/store/sessionSlice.ts`（接口约 61–74 行、初值约 159–162 行、实现约 417 行）。
- 新增状态：
  - `liveLlmTraces: { turnId: string; traces: LlmTraceSummary[] } | null`
  - `llmTraceCache: Record<string, LlmTraceRecord>`（按 id 缓存原文）
  - `panelWidth: number`（默认 520，读 `localStorage['sessionLogPanelWidth']`）
- 新增动作：
  - `appendLiveTrace(payload: LlmTraceEvent)`：跨会话丢弃，按 `turn_id` 归并，按 `seq` 排序。
  - `clearLiveTraces()`。
  - `fetchLlmTraces(turnId)`：写 `llmTraceCache[turnId]`？——**否**，trace 列表按 turn 取，存 `traceByTurn: Record<string, LlmTraceSummary[]>`。
  - `loadLlmTraceRaw(id)`：命中缓存直接返回，否则 `getSessionLlmTrace(id)` 后写 `llmTraceCache`。
  - `setPanelWidth(w)`：写 state + localStorage。
  - `beginTurn`/`clearLiveLog` 同步清 `liveLlmTraces`。
- 测试：`sessionSlice.llmTrace.test.ts`：`appendLiveTrace` 归并排序、跨会话丢弃、`loadLlmTraceRaw` 命中缓存不重复请求。

### 任务 5.3 事件监听
- 文件：`crates/desktop/frontend/src/App.tsx`（约 146–169 行两个 listen 旁）。
- 追加 `listen<LlmTraceEvent>('llm_trace', e => useStore.getState().appendLiveTrace(e.payload))`；`session_log_done` 处理器里追加 `clearLiveTraces()`。

## 6. 前端：停靠面板与两级表格

### 任务 6.1 原始载荷查看器
- 文件：新建 `crates/desktop/frontend/src/components/session/RawPayloadViewer.tsx`。
- 组件 `<RawPayloadViewer json={string} label={string} />`：`<pre>` 等宽、`max-h-[60vh] overflow-auto`、格式化 JSON（`JSON.parse` 失败则原样显示）、右上角“复制”按钮（`navigator.clipboard.writeText`）、可选“放大”弹层（antd `Modal`）。
- 测试：`RawPayloadViewer.test.tsx`：渲染 JSON 文本、点击复制调用 clipboard、非法 JSON 原样显示。

### 任务 6.2 LLM 调用表
- 文件：新建 `crates/desktop/frontend/src/components/session/LlmTraceTable.tsx`。
- props：`{ turnId: string }`。用 antd `Table<LlmTraceSummary>`；`rowKey="id"`。
- 列：`#`（seq）、阶段（stage，带中文映射 + `round` 后缀）、模型、耗时（`formatDuration`）、输入 tokens、输出 tokens、状态（错误/截断徽标）。
- 行展开 `expandable`：懒加载原文（调 `loadLlmTraceRaw(id)`），展开区 `Tabs`：`原始请求`/`原始响应`（各一个 `RawPayloadViewer`）。重建轮次在阶段列加“重建”标签。
- 顶部筛选：阶段下拉、仅看错误开关、关键词搜索（客户端过滤 `stage/model_id`）。
- 测试：`LlmTraceTable.test.tsx`：渲染行、展开触发 `getSessionLlmTrace`、错误行显示徽标、搜索过滤。

### 任务 6.3 回合表 + 面板
- 文件：新建 `crates/desktop/frontend/src/components/session/SessionLogPanel.tsx`（取代 `SessionLogDrawer`）。
- 结构：`[拖拽分隔条][aside w=panelWidth]`；aside 顶部工具条（标题、刷新、关闭、筛选/搜索透传）；主体 antd `Table`：历史回合（列见设计 §7），行展开 → `Tabs`：`LLM 调用`（`<LlmTraceTable turnId>`）/ `过程事件`（复用 `SessionLogContent` 的 `EntryTimeline`，需导出该组件）。
- 当前回合实时区：`liveLlmTraces` 用同一 `LlmTraceTable`（turnId 用 `activeTurnId`）渲染，置顶。
- 拖拽调宽：`onMouseDown` 监听 `mousemove` 改 `panelWidth`（min 360 / max 720），`mouseup` 落 localStorage。
- 窄屏（`window.innerWidth < 900`）降级：用固定覆盖（保留旧遮罩行为），不挤压。
- 测试：`SessionLogPanel.test.tsx`（替换 `SessionLogDrawer.test.tsx`）：空状态、渲染回合行与路径标签、展开按需加载、拖拽改宽（模拟 mouse 事件断言 style 宽变化）、窄屏降级。

### 任务 6.4 布局接线
- 文件：`crates/desktop/frontend/src/components/session/ChatArea.tsx`（约 173–179 根容器、约 437–438 抽屉）。
- 根容器改为 `flex h-full`：左侧聊天列（原内容）`flex-1 min-w-0`，右侧 `<SessionLogPanel />`（open 时）。
- 删除 `<SessionLogDrawer />` 引入，改引 `<SessionLogPanel />` 并与聊天列同级；确认 `ChatInput`、`ToolApprovalDialog`、`PlanConfirmDialog`、`ClarifyPrompt` 仍在正确层级。
- 测试：现有 `ChatArea` 相关测试若依赖抽屉，更新为面板；或新增冒烟断言“打开面板后聊天列仍存在”。

### 任务 6.5 清理
- 删除 `SessionLogDrawer.tsx` 与 `__tests__/SessionLogDrawer.test.tsx`（其覆盖已由 `SessionLogPanel.test.tsx` 承接）。
- `SessionLogContent.tsx` 保留并 `export` 出 `EntryTimeline` 供“过程事件”Tab 复用；`SessionLogContent` 自身可保留为兼容或删除（若仅被删除的抽屉引用则删）。

## 7. 端到端验证

1. `cargo make rust-check && cargo make rust-clippy && cargo make rust-test`
2. `cargo make ui-typecheck && cargo make ui-test`
3. `cargo make server-test`
4. `cargo make docs-check`（中文注释 + IPC 文档）
5. `cargo make board-check && cargo make flow-check`
6. `cargo make ci`
7. 手动：`cargo make tauri-dev` → 发一条会触发工具的消息 → 打开右侧面板 → 确认「LLM 调用」表出现 route/plan/execute 行，展开可见完整原文，工具轮次标注“重建”，无遮罩、可拖宽、窄屏降级。

## 8. 风险与回滚

- 原文不截断增大 DB：5MB/条保险 + 摘要事件 + 懒加载；若某条打满 5MB 打标签 `is_truncated`。后续可加“每会话保留最近 N 回合”清理（不在本计划）。
- 工具轮次为重建：内容等价、格式可能有差异，UI 标注。
- 深层 worker 覆盖是渐进的：先 thinker/code_editor/reviewer，其余标注 V2。
- 回滚：前端删 `SessionLogPanel` 恢复 `SessionLogDrawer`；后端新表与新 IPC 独立，不删旧 `session_turn_logs` 路径，可安全并存。
