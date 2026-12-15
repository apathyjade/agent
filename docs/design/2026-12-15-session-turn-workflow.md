# 会话完整工作流程

> 面向开发者的单回合（turn）全链路说明：从用户发送一条消息，到意图路由、澄清/计划预览、模型与工具执行、TurnHarness 多段决策、结果落库与事件回流。
> 代码基线：提交 `85d6ae3`（2026-12-15）。入口、事件与持久化细节以 `crates/api/src/session.rs`、`crates/api/src/turn_harness.rs` 为准。

## 1. 总览

```text
React / Zustand (desktop frontend)
  │  api/session.ts: listen('stream_chunk') → rpc('session.send_message_stream')
  ▼
Tauri desktop（瘦客户端）
  │  JSON-RPC（agent-client）
  ▼
agent-server daemon
  │  dispatch.rs: methods::SESSION_SEND → methods/session.rs::send_message_stream
  ▼
agent-api: session::send_message_stream
  ├─ ① 会话互斥 + 回合日志（turn_logs.begin / finish）
  ├─ ② prepare_turn：意图拆解 → 澄清判定 → 计划预览 → 路由/模型/工具/提示词组装
  ├─ ③ execute_harness_streaming：ToolLoop 分段执行 + TurnHarness 决策循环
  └─ ④ 落 assistant 消息 + 生命周期钩子（自动标题 / 摘要）
                                   │
                    Ui::emit → EventSink → daemon 广播 EventFrame
                                   ▼
               desktop 原样 app.emit(topic, payload) → 前端 listen 回调
```

核心原则：

- **单回合单入口**：流式与非流式、已确认计划都复用同一个 `prepare_turn` 与同一套 `HarnessTracker` 决策内核，路由与提示词不会在两条路径上漂移。
- **回合互斥**：同一会话同一时刻只允许一个活跃 turn，由 `state.turn_logs` 维护。
- **执行分段**：一次回答由若干「段（segment）」组成，每段是一次带工具循环的模型调用；段间由 `HarnessTracker::on_segment` 决定续跑、收尾、重试、完成或中止。
- **事件驱动 UI**：实时输出通过 `stream_chunk` 等事件推送，最终文本同时落库并通过 RPC 返回值作为结束信号。

## 2. 入口与参与方

| 层 | 文件 / 符号 | 职责 |
|----|-------------|------|
| 前端发送 | `crates/desktop/frontend/src/store/index.ts` `sendMessageStream` | 追加乐观用户消息、监听 `turn_intent`、调用流式 API、按路由结局打开追问/计划确认 |
| 前端 API | `crates/desktop/frontend/src/api/session.ts` `sendMessageStream` / `executePlanStream` | 先 `listen('stream_chunk')` 再发 JSON-RPC，`finally` 解绑 |
| 前端流处理 | `crates/desktop/frontend/src/store/streamChunk.ts` `applyStreamChunk` | 追加文本、按 id 合并工具调用事件、落已完成工具消息、更新阶段；`done` 时落 assistant 消息并复位流式状态 |
| 阶段文案 | `crates/desktop/frontend/src/components/session/phaseLabel.ts` | `thinking` / `executing_tool` / `completed` / `incomplete` / `failed` 等阶段显示文案 |
| 协议 / 分发 | `crates/server/src/dispatch.rs`、`crates/server/src/methods/session.rs` | 把 `session.send_message_stream`、`execution.execute_plan` 等 RPC 转到 `agent-api` |
| 回合编排 | `crates/api/src/session.rs` | 互斥、`prepare_turn`、流式/非流式执行、`consume_segment_stream`、落库与日志 |
| 决策内核 | `crates/api/src/turn_harness.rs` | 预算、分段摘要、完成判定、失败分类、重试策略、简报与收尾文本生成 |
| 工具循环 | `crates/agent/src/fast_loop.rs` `ToolLoop::run_stream` / `run` | 调用 Rig provider、执行工具、产出 `StreamEvent` / `SegmentResult` |
| 提示词 | `crates/core/src/prompts`（`ids.rs` + `builtin/**`） | 内置提示词与项目覆盖；回合开始时快照 `PromptCatalog`，含 `session.continuation` / `session.closure` / `session.retry` |
| 生命周期 | `crates/features/src/session/lifecycle` | 回合结束后后台生成标题与摘要 |

两条 API 入口：

- `send_message_stream`：桌面端/daemon 主路径，推 `stream_chunk` / `execution_log` / `turn_intent` 等事件，返回最终文本。
- `send_message`：非流式（脚本/兼容）路径，共用 `prepare_turn` 与 `execute_harness_non_streaming`，不推实时事件，返回 `DbMessage`。

## 3. 一次回合的完整时序

### 3.1 会话互斥与回合日志

1. 若请求带 `plan_id`，直接转 `intent_plan::execute_plan`（已确认计划不是新的用户输入，不能落第二条用户消息）。
2. 检查 `state.turn_logs.turn_for_session(session_id)`：
   - 同一逻辑回合（前端复用的 `turn_id`，例如拆解后的普通聊天）放行；
   - 不同回合先 `settle_stale_turn` 清理陈旧占用；
   - 仍有活跃回合则返回 `AppError::Busy`。
3. `turn_logs.begin(session_id, turn_id, content, emit_log)` 创建或复用本回合缓冲（并落用户消息），外层 `send_message_stream` 在结果返回后统一 `turn_logs.finish(...)` 标记 `completed` / `failed`；外层包裹保证四条出口（成功、追问、预览、失败）都会收尾，避免会话永久 busy。

### 3.2 准备回合：`prepare_turn` → `TurnResolution`

`prepare_turn` 是流式与非流式共用的准备阶段，产物是三种结局之一：

| 结局 | 含义 | 是否调用模型 |
|------|------|--------------|
| `TurnResolution::Clarify` | 意图不确定/信息不足，本轮只产出追问 | 仅生成追问（可回落到模板） |
| `TurnResolution::Preview` | 命中任务意图，生成待确认计划预览 | 不产出回答，仅做意图拆解与规划 |
| `TurnResolution::Ready(PreparedTurn)` | 正常执行（可选 `plan_id` 已确认计划） | 是，进入执行器 |

准备步骤（`prepare_turn_with_inputs`）：

1. **加载输入**：会话、历史消息、项目/角色配置；`turn_id` 已有用户消息时复用，不重复插入。
2. **意图拆解** `resolve_turn_intents`：
   - 每个回合独立拆解（`per_turn_routing` 开启时），结果按 `turn_id` 写入回合日志，不写会话字段；
   - 已确认计划（`plan_id` 存在）跳过拆解，意图由计划投影得到；
   - 拆解不可用时按普通对话处理。
3. **澄清判定** `resolve_clarification_turn`（`plan_id` 为空且开启逐回合路由时）：
   - `clarification::decide_round_with_limit` 结合分类结果、是否存在待答澄清、已问轮次与 `clarify_max_rounds` 决定 `Proceed` / `CancelStale` / `StopAsking` / `Ask(round)`；
   - 命中 `Ask` 时把问题写入澄清记录并返回 `Clarify`，同时 emit `turn_intent`（`clarify`）；
   - 支持「直接执行」类指令与主题切换提前结束澄清。
4. **任务意图 → 计划预览** `build_plan_preview`：
   - 命中任务意图时把 `pending` 计划与步骤落库（`execution_plans` / `execution_plan_steps`），返回 `Preview`；
   - 本轮只落说明消息并 emit `turn_intent`（`task`），**不执行**；等用户确认。
5. **正常路径**（构造 `PreparedTurn`）：
   - `ExecutionPolicy::from_decomposition` 汇总本轮全部意图；
   - `turn_path` 选择执行路径标签 `fast` / `deep` / `orchestrate`（记录到回合日志，提示词装配使用同一策略）；
   - `resolve_turn_model` 解析模型（含角色模型回退与不可用模型上报）；
   - `resolve_persona_context`、`resolve_allowed_tools`、`resolve_workspace`；
   - 从 `PromptCatalog` 解析会话系统提示词、任务协议（`task_protocol`）、记忆提示、快速推理脚手架；
   - `assemble_fast_messages` 组装 system/persona/意图/记忆/历史，并 `compress_context_if_needed` 按上下文预算压缩；
   - 保存本回合的提示词快照 `prompt_catalog`，热加载不影响已开始的回合。

### 3.3 执行前分流

`run_stream_turn` 根据 `TurnResolution` 分流：

- `Clarify`：`emit_content(问题)` → 落 assistant 消息 → `emit_done(..., "completed")` → `finish(..., "clarify")` → 生命周期钩子 → 返回。
- `Preview`：`emit_content(摘要)` → 落 assistant 消息 → `emit_done(..., "completed")` → `finish(..., "planned")` → 返回。
- `Ready`：
  - 发 `debug_messages` 事件并把请求上下文快照写入 `settings`（`request_ctx:<session_id>`）；
  - 带 `plan_id`（已确认计划）：`execute_planned_turn` 记录确认日志后进入**同一个** `execute_harness_streaming`；
  - 否则进入 `execute_harness_streaming`（流式）或 `execute_harness_non_streaming`（非流式）。

已确认计划另有独立 RPC `execution.execute_plan`（前端 `executePlanStream`）：其 `execute_plan` 先校验会话内无冲突活跃回合，再 `prepare_planned_turn` 组装回合，最终同样进入 `execute_harness_streaming`。两条确认路径共用执行器与落库逻辑。

### 3.4 执行器：TurnHarness 分段循环

预算来自 `AppConfig.harness`（ `HarnessAppConfig::to_budget()`，默认 `per_segment_turns = 12`、`max_segments = 4`、`total_turns = 40`、`wall_time_limit_secs = 0` 表示不限时）。

```text
loop:
  ToolLoop::run_stream(messages, tools)
      ├─ Ok(stream) → consume_segment_stream：消费 StreamEvent，推送 stream_chunk，汇总 SegmentOutcome
      └─ Err(error) → failed_outcome(error)（流启动失败也走统一决策）
  pending_todos = 读取会话当前未完成待办
  summary = SegmentSummary { end, turns_used, text, failed_tools, pending_todos, last_failure }
  decision = tracker.on_segment(&summary, elapsed_secs)
  match decision:
    Continue / Closure / Retry → 按 Kind 取模板生成简报，append_briefing 追加到 messages，继续下一段
    Finish { text, completed } → 需要时补发内容 → emit_done(phase = completed | incomplete) → 返回
    Abort { error }             → emit_done(phase = failed) → 返回 Err(Provider)
```

段内采集（`consume_segment_stream`）：

- `StreamEvent::Content` 增量 → `emit stream_chunk` 并累积 `text`；
- 工具调用/结果事件 → 合并为工具事件推送（`calling` / `completed` / `failed`），统计 `failed_tools` 与最近失败摘要 `last_failure`；
- `TurnLimitReached` → `SegmentEnd::HitTurnLimit`；
- `Error(message)` → `SegmentEnd::Failed(message)`；
- 流结束：未观察到 `Done` 即异常关闭，按 `Failed` 处理；`merge_stream_end` 保证 `Failed` 粘性，不会被后续 `TurnLimitReached` / `Completed` 覆盖。

决策规则（`HarnessTracker::on_segment`）：

| 条件 | 决策 |
|------|------|
| `Failed(message)` 且为可识别的瞬时 provider 错误（408 / 429 / 5xx、超时、连接类），未达预算且本回合尚未重试 | `Retry`（使用 `session.retry` 简报，每回合至多一次） |
| 鉴权类（401/403/unauthorized/forbidden/api key/authentication）、参数错误、用户取消、预算耗尽时的失败 | 不重试，`Abort` |
| 工具循环触达段回合上限（`HitTurnLimit`）且预算未耗尽 | `Continue`（`session.continuation`，携带剩余轮次/段数） |
| 模型正常结束但仍有未完成待办或本段存在失败工具，且收尾核对未用过 | `Closure`（`session.closure`，一次核对机会） |
| 收尾后仍无剩余项且无失败工具 | `Finish { completed: true }` |
| 收尾后仍有待办/失败工具，或预算耗尽 | `Finish { completed: false }`，文本附完成清单（剩余待办、失败工具、已产出要点） |
| 其他未恢复的硬失败 | `Abort` |

简报生成（`next_briefing` → `build_continuation_briefing`）：

- 模板按 `BriefingKind` 从回合快照的 `PromptCatalog` 取 `session.continuation` / `session.closure` / `session.retry`；
- 填充目标、累计进度、剩余轮次/段数、待办与失败摘要；`{{last_failure}}` 优先取 `summary.last_failure`，其次失败工具计数，其次 `Failed` 消息，最后为「无」。

非流式 `execute_harness_non_streaming` 复用同一 `HarnessTracker` 与简报逻辑，只是不 push 事件、直接返回最终文本。

### 3.5 落库与收尾

1. `execute_harness_streaming` 返回最终文本后，`run_stream_turn` 落一条 `role = assistant` 的 `messages` 记录。
2. 写 `answer` 阶段回合日志（字数、预览、路径标签 `fast` / `deep` / `orchestrate` / `planned` / `clarify`）。
3. `spawn_lifecycle_hooks` 异步触发 `titler::maybe_generate_title` 与 `summarizer::maybe_generate_summary`。
4. `send_message_stream` 外层调用 `turn_logs.finish(&db, &turn_id, "completed" | "failed", path)`；失败时写 `notice/error` 日志。
5. 前端：`applyStreamChunk` 在收到 `done` chunk 时把累积文本落为 assistant 消息并复位 `isStreaming`；`store.sendMessageStream` 清空 `activeTurnId`，根据先前收到的 `turn_intent` 事件打开追问卡片或计划确认面板。若 turn 失败，RPC 错误写入 `error` 状态。

## 4. 事件契约

事件由 `Ui::emit` 写入 `EventSink`，daemon 经 `ProtocolEventSink` 广播为 `EventFrame`，desktop 收到后原样 `app.emit(topic, payload)`，前端 `listen(topic)` 消费。

| 事件 | 产生时机 | 关键载荷 |
|------|----------|----------|
| `stream_chunk` | 段内增量、工具事件、阶段切换、回合结束 | `StreamChunk { content, done, tool_calls, phase }`；`phase` 取值 `thinking`、`executing_tool`、`completed`、`incomplete`、`failed` |
| `turn_intent` | 意图路由得出结论（clarify / task / chat / unavailable） | 路由结局与计划 id / 追问内容 |
| `execution_log` | 续跑/收尾/重试、计划确认等过程提示 | `ExecutionLogEntry { level, step, message }` |
| `debug_messages` | 回合准备完成后 | 组装好的完整 `messages`（调试用） |
| `intent_resolved` | 意图解析完成（兼容事件） | 已解析意图列表 |

工具调用事件 `ToolCallEvent { id, name, status, result, is_error, arguments }` 的 `status` 与前端渲染分支一一对应；`is_error` 透传 Rig 的 `ToolResult::is_error`。

## 5. 数据持久化

| 表 / 存储 | 写入时机 |
|-----------|----------|
| `messages` | 用户消息在回合开始时落库（已拆解落库则复用）；assistant 消息在回合结束（含追问、计划预览）时落库；失败中止不落 assistant 消息 |
| `session_turn_logs` | 回合全过程：`question`（完整提示词）、`understand`、`route`、`prepare`、`confirm`、`answer`、`notice`；结束标记 completed/failed 与路径 |
| `execution_plans` / `execution_plan_steps` | 任务意图预览时落 pending 计划与步骤；确认执行走 `execute_plan` / `execute_planned_turn` |
| `clarification_sessions` | 澄清判定与追问记录、回答记录、完成/取消状态 |
| `session_summaries` | 生命周期钩子异步生成会话摘要 |
| `session_llm_traces` | 每次 LLM 调用的请求/响应追踪（trace 面板读取） |
| `settings` | `request_ctx:<session_id>` 最近一次请求上下文快照（仅调试） |
| `system_prompts` | 提示词覆盖层（PromptCatalog 合并内置与覆盖） |

## 6. 分支速查

| 场景 | 走向 |
|------|------|
| 普通对话 / 零意图 | `Ready` → `execute_harness_streaming`（`fast` 路径），单段完成即 `Finish` |
| 多意图 / 复杂任务形状 | 同一执行器，路由标签 `deep` / `orchestrate` 写入日志并影响提示词脚手架 |
| 意图不明确 | `Clarify`：不调模型回答，落追问消息；用户下一条消息重新路由，达最大轮次转为 `StopAsking` |
| 任务意图 | `Preview`：落 pending 计划，前端弹计划确认；用户确认后经 `session.send_message_stream(plan_id)` 或 `execution.execute_plan` 进入 `execute_planned_turn` |
| 工具循环到段上限 | `Continue` 自动续跑下一段（新段重新计数，受 `max_segments` / `total_turns` 约束） |
| 模型提前收尾但有待办/失败工具 | `Closure` 核对一次，未清空则以 `completed=false` 收尾并列出剩余项 |
| 瞬时 provider 错误（429/5xx/超时等） | 每回合 `Retry` 一次，用 `session.retry` 简报重试当前段 |
| 鉴权失败 / 参数错误 / 用户取消 | 直接 `Abort`，`emit_done(failed)`，回合标记 failed |
| 预算耗尽 | `Finish { completed: false }`，输出完成清单；前端 phase 显示「未完成」 |

## 7. 代码索引

| 关注点 | 位置 |
|--------|------|
| 流式入口与回合生命周期 | `crates/api/src/session.rs`：`send_message_stream`、`run_stream_turn` |
| 非流式入口 | `crates/api/src/session.rs`：`send_message` |
| 回合准备 | `crates/api/src/session.rs`：`prepare_turn`、`prepare_turn_with_inputs`、`resolve_clarification_turn`、`build_plan_preview` |
| 计划确认执行 | `crates/api/src/intent_plan.rs`：`execute_plan`；`crates/api/src/session.rs`：`execute_planned_turn` |
| 流式消费与段结果 | `crates/api/src/session.rs`：`consume_segment_stream`、`merge_stream_end`、`failed_outcome`、`segment_summary` |
| 执行循环 | `crates/api/src/session.rs`：`execute_harness_streaming`、`execute_harness_non_streaming` |
| 决策内核与单测 | `crates/api/src/turn_harness.rs` |
| 工具循环与流事件 | `crates/agent/src/fast_loop.rs` |
| 提示词与模板 | `crates/core/src/prompts/ids.rs`、`crates/core/src/prompts/builtin/session/` |
| 前端流处理 | `crates/desktop/frontend/src/store/index.ts`、`store/streamChunk.ts`、`api/session.ts`、`components/session/phaseLabel.ts` |
| 协议分发 | `crates/server/src/dispatch.rs`、`crates/server/src/methods/session.rs` |
