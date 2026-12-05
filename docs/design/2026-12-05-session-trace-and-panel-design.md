# 会话记录优化：LLM 原文留痕 + 右侧停靠表格视图

- 日期：2026-12-05
- 状态：待批准
- 关联：会话回合日志（`session_turn_logs` / `TurnLogBook` / `SessionLogDrawer`）

## 1. 背景与目标

现有「会话日志」只记录轻量时间线：回答调用仅存 `model_id / messages 数 / output_chars / answer`，
工具调用存裁剪过的 `arguments / result`，最终回答只存 200 字预览；`detail` 落库时按 **8KB** 截断，
整份 `entries_json` 上限 512KB。展示是覆盖式右侧抽屉（480px、半透明遮罩）+ 展开式时间线，
信息密度低、原文不可见。

本次目标：

1. **完整留痕**：每个回合内**每一次 LLM 子调用**都记录「发给模型的原文」与「模型返回的原文」，
   不按 8KB 截断。
2. **展示形态**：把覆盖抽屉换成**常驻停靠、可拖拽调宽的右侧分栏视图**，挤压聊天区而非遮挡。
3. **展示方式**：用 **antd 表格**呈现，字段更丰富、样式更好，支持筛选、搜索、展开看原文、一键复制。

## 2. 非目标

- 不改动 LLM 的实际调用行为（不改变 prompt 内容、温度、工具策略）。
- 不做跨会话的全局检索/分析平台。
- 不做上云或导出为独立文件（可留作后续）。
- 不重写 `session_turn_logs` 现有时间线语义（保留，作为「过程事件」维度）。

## 3. 现状与关键约束

- 采集：`crates/api/src/state.rs` 的 `TurnLogBook` 按回合收集 `TurnLogEntry`，`detail` 8KB 截断，
  写 `session_turn_logs.entries_json`。
- 原始请求其实已在内存里组装好：`PreparedTurn.fast_messages`（system+人设+意图+记忆+历史+用户，
  `crates/api/src/session.rs:866`、`assemble_fast_messages` `:2151`），并且已有一套
  `debug_messages` 事件 + `request_ctx:<session_id>` 单槽快照（`session.rs:688-698`），
  但只保存「最近一次」且不进会话记录。
- 一次 LLM 调用分三类入口：
  - 意图拆解 `IntentRouter::decompose`（`crates/llm/src/intent/router.rs`）；
  - 规划 `LlmPlanner::call_planner` → `provider.prompt(...)`（`crates/agent/src/orchestrator/planner.rs:160`）；
  - 快速/深度执行：`ToolLoop::run_stream` → `provider.stream_with_tools(...)`
    （`crates/agent/src/fast_loop.rs:147`，`crates/llm/src/rig.rs:255`），另有深度执行中的 worker / critic 调用。
- **硬约束：Rig 把「单次 stream_with_tools」内部的多次工具往返封装在 agent 内部**，上层拿不到每一轮
  的原始请求体/响应体，只能拿到 `MultiTurnStreamItem`（文本增量、ToolCall、ToolResult、FinalResponse）。
  因此「逐次子调用原文」有两种落地方式，见 §4。

## 4. 方案对比（原文如何拿到）

- **方案 A（采用）：编排层显式埋点 + 事件重建**
  - 在我们自己拥有、且知道 `turn_id / stage` 的调用点记录：router、planner、workers、critic 的
    **精确请求 `(system, history, prompt, tools)` 与精确响应（文本 + usage）**。
  - 对 `stream_with_tools` 的工具循环：记录**第 1 轮完整请求**（preamble+history+prompt+工具清单），
    并用 `ToolCall / ToolResult / 文本增量` **重建后续每一轮**的请求（上一轮 + assistant(tool_call) +
    tool(result)）与响应（assistant 文本 + tool_calls）。内容忠实，无需改 provider 核心 trait。
  - 优点：不触碰 `ProviderBox` 六个方法签名，风险可控；内容完整可读。
  - 缺点：工具轮次是「重建」而非原始字节，但内容等价（用于排查足够）。
- **方案 B（不采用）：HTTP 层抓包（reqwest 拦截 rig 的请求体）**
  - 能拿到逐字节原文，但与 provider 实现强耦合、要改 rig 的 HTTP 路径、跨 provider 难维护，且会
    泄露/冗余大量字节。排除。

结论：采用 A。埋点集中在**编排层**（api / agent orchestrator），而不是给 provider 加全局环境上下文
（后者跨 `tokio::spawn` 不可靠）。

## 5. 数据模型

新增独立表，与 8KB/512KB 的 entries 上限解耦（`init_tables` 用 `CREATE TABLE IF NOT EXISTS`，
旧库启动即自动建表，无需 ALTER 迁移）：

```sql
CREATE TABLE IF NOT EXISTS session_llm_traces (
    id              TEXT PRIMARY KEY,      -- uuid
    turn_id         TEXT NOT NULL,         -- 关联 session_turn_logs.turn_id
    session_id      TEXT NOT NULL,
    seq             INTEGER NOT NULL,      -- 回合内调用序号，从 1 开始
    stage           TEXT NOT NULL,         -- route/plan/execute/review/answer/worker:<name>/tool_round ...
    round           INTEGER,               -- 工具循环轮次（0 基），非循环调用为 NULL
    model_id        TEXT,
    started_at      TEXT NOT NULL,         -- RFC3339
    elapsed_ms      INTEGER,
    request_tokens  INTEGER,               -- provider 用量优先，否则 estimate_tokens
    response_tokens INTEGER,
    request_json    TEXT NOT NULL,         -- 完整原文：{ system, persona?, memory?, intents?, history[], user, tools[] }
    response_json   TEXT NOT NULL,         -- 完整原文：{ text, tool_calls[], usage?, finish_reason? }
    is_error        INTEGER NOT NULL DEFAULT 0,
    error           TEXT
);
CREATE INDEX IF NOT EXISTS idx_llm_traces_turn ON session_llm_traces(turn_id, seq);
```

- 单条 `request_json/response_json` 设**安全上限 5MB**（超过以 `…[truncated]` 标记，并记 `is_truncated`）；
  这是防极端膨胀的保险，不是常规截断。
- 回合摘要的「调用数/token 合计」用查询聚合，不冗余存。
- 保留策略：默认保留全部；后续可用「每会话保留最近 N 回合」的清理任务（本次不做，仅预留）。

## 6. 采集实现

- 新增 `crates/core` 轻量类型：`LlmTraceRecord`（含上表字段，`Serialize/Deserialize`）+
  `LlmTraceSink` trait（`fn record(&self, rec: LlmTraceRecord)`，实现走 `mpsc` 非阻塞投递）。
- `TurnLogBook` 旁新增 `TurnTraceBook`（或复用同一 events 通道）：持有 sink，`begin/finish` 与回合
  生命周期对齐；写入任务 `tokio::spawn` 落库并按需推轻量实时事件。
- 埋点点位（全部已知 `turn_id/stage`）：
  - `session.rs` 拆解阶段：把 `IntentRouter::decompose` 的请求/响应经 sink 记录（若 router 内部组装 prompt，
    由 api 传入 trace 句柄或让 router 返回 `(result, raw_request, raw_response)`）。
  - `planner.rs:160`：记录 `(planner_system, user_message) → content`。
  - `fast_loop.rs`：接收可选 `trace: Option<TraceHandle>`；流式循环内按事件重建每轮并 `record`。
  - 深度执行：`ExecutionRuntime` 持有 `trace`（`with_trace`），`runtime/executor.rs` 的 `ToolLoop`
    以 `stage = worker:agent` 子上下文记录每轮往返；计划内全部步骤由此覆盖。
  - **不在本次范围**：`orchestrator/dispatcher.rs` 的 `SubTask` worker（thinker / code_editor / shell /
    code_explorer / mcp_bridge）与 `critic/agent.rs` 只由独立的 `orchestrate` 命令使用，不参与会话回合；
    待该入口接入回合上下文后再补埋点（需给 `SubTask` 增加 trace 字段）。
- 实时事件 `llm_trace`（**只含摘要**，不含原文）：`{ session_id, turn_id, trace_id, seq, stage, round,
  model_id, elapsed_ms, tokens, is_error }`；原文按需 `get` 拉取，避免事件膨胀。
- provider 用量：优先读 rig 响应里的 usage；取不到则用 `estimate_tokens` 估算（`fast_loop.rs:320`）。

## 7. 展示设计（右侧停靠视图 + 表格）

### 布局
- `SessionLogDrawer` → `SessionLogPanel`：去掉 `fixed inset-0` 遮罩层，改为聊天区根容器的**水平 flex 兄弟**：
  `[ChatArea flex-1][拖拽分隔条][SessionLogPanel w={panelWidth}]`。
- 面板：可拖拽调宽（默认 520px，min 360 / max 720），宽度与开关持久化到 `localStorage`；
  无遮罩、可关闭；窄屏（< 900px）降级为覆盖式。
- 顶部工具条：标题「会话记录」、刷新、筛选（阶段/级别/模型）、搜索框、关闭。

### 两级表格（antd `Table`）
1. **历史回合表**
   列：时间、状态、路径、模型、人设、问题（截断+悬浮全文）、条目数、LLM 调用数、输入/输出 tokens、总耗时。
   行可展开 → 内嵌该回合的「LLM 调用表」+「过程事件时间线」两个 Tab。
2. **LLM 调用表**
   列：`#`、阶段、轮次、模型、耗时、输入 tokens、输出 tokens、工具数、错误。
   行可展开 → Tabs：
   - 原始请求：`<pre>` 等宽、滚动、格式化 JSON、复制按钮；
   - 原始响应：同上；
   - 工具调用：名称/参数/结果结构化展示。
3. **当前回合实时区**：与历史表同构，`llm_trace` 实时追加摘要行；展开时按需 `get` 拉原文。

### 交互细节
- 空状态、加载态、错误态齐备；原文区域支持「复制」「在弹层中放大查看」。
- 旧回合无 trace 时提示「此回合为旧版本记录，无 LLM 原文」。

## 8. 前端结构改动

- 新增 `components/session/SessionLogPanel.tsx`（停靠面板 + 两级 Table）。
- 新增 `components/session/LlmTraceTable.tsx`、`RawPayloadViewer.tsx`（复用 CodeBlock/复制）。
- 删除/重命名 `SessionLogDrawer.tsx`（保留 `SessionLogContent` 供时间线 Tab 复用）。
- `store/sessionSlice.ts`：`sessionLogOpen` 保留；新增 `sessionLlmTraces`（当前回合实时摘要）、
  `fetchSessionLlmTraces(turnId)`、`getSessionLlmTrace(id)` 缓存、`panelWidth` 持久化。
- `App.tsx`：新增 `llm_trace` 事件监听，按当前会话过滤追加。
- `ChatArea.tsx`：从「渲染抽屉」改为「与面板组成水平布局」。

## 9. IPC / 协议

- protocol：新增
  - `session.get_session_llm_traces`：`{ turn_id } -> Vec<LlmTraceSummary>`（无原文）；
  - `session.get_session_llm_trace`：`{ id } -> LlmTraceRecord`（含原文）。
- server：`methods/session.rs` 新增两个 handler + `dispatch.rs` 路由。
- api：`api/src/session.rs` 新增查询函数；`core` 增 `llm_trace_repo`。

## 10. 兼容与迁移

- 新表随 `init_tables` 自动创建；旧回合无 trace，前端降级提示。
- `session_turn_logs` 不改列；现有时间线功能保持不变。

## 11. 测试计划

- Rust：
  - `llm_trace_repo` 往返（含大字段不丢、5MB 上限标记）；
  - router / planner 埋点记录请求响应（mock provider）；
  - `fast_loop` 工具循环重建轮次（多轮 ToolCall/ToolResult 场景）；
  - IPC 序列化形状。
- 前端：
  - `SessionLogPanel` 渲染两级表格、展开按需加载原文、筛选/搜索；
  - store 实时追加与原文缓存；
  - 替换原 `SessionLogDrawer.test.tsx`。

## 12. 风险与开放项

- **数据量**：原文不截断会显著增大 DB。缓解：5MB/条保险上限、实时事件只传摘要、按需拉原文；
  后续可加「每会话保留最近 N 回合」清理。
- **工具轮次为重建**：与原始字节存在格式差异（JSON 键序/空格），内容等价；在 UI 标注「重建」。
- **深度执行覆盖面**：worker/critic 调用点较多，需逐一透传 trace 句柄——按 plan 分阶段落地。
- 开放项：是否需要「导出为 JSON 文件」与「按 token 预算自动清理」——本次不做。
