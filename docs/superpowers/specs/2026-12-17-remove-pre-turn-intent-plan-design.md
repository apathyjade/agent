# 移除前置意图拆解与执行计划（保留意图领域打标）

日期：2026-12-17
状态：待评审

## 背景与动机

当前每条消息发送前都会先调用一次意图拆解（`decomposeMessage`），拆出意图后弹出执行计划确认卡，确认后由一个回合执行整份计划。实测中，简单消息只拆出 1-2 步，计划步骤也不会被逐步调度执行：确认后只是把「目标 + 步骤列表」拼进提示词，交给统一回合执行器（`crates/api/src/session.rs:1477-1502`、`:3405-3433`）。

真正承担任务拆解与执行的是模型在回合内调用的 `todo_write` / `plan_dag`，由 Todo/Dag 执行器调度（`TaskPanel`、`todo_runner`、`dag_runner`）。意图在本项目中唯一要保留的用途是：会话绑定的意图领域 → 把该领域已启用的意图列表注入提示词 → 模型给 todo/DAG 条目打 `intent_id`，供后续「按意图标签下发资源」使用（该功能尚未实现，本期不做）。

## 目标

- 删除每回合的前置意图判断（IntentRouter 拆解）及其全部产物：执行计划、确认卡、计划时间线、执行状态栏、计划重试/跳过、计划执行入口。
- 删除由拆解驱动的按意图作用域下发（工具 / MCP / skills / 模型 / `max_iterations`）。
- 保留意图领域绑定与意图列表打标链。

## 非目标

- 不清理旧多 agent 编排器（`TaskGraph` / `Dispatcher` / `CriticAgent` 等），除非某处仅被本次删除链引用。
- 不改 workflow / 模板链，不改 `plan_dag`、`todo_write`、任务执行器与 `TaskMode`。
- 不改意图库、意图领域管理 UI 与数据。
- 不实现「任务下发时读取意图绑定资源」。
- 不改 ChatInput「首条消息前必选意图领域」的闸门。

## 反目标

- 不能删掉 `load_turn_intent_context` / `build_turn_intent_context`（`crates/api/src/session.rs:1309-1374`）及 `turn.intent_ids` → `build_task_tool_entries`（`session.rs:2645`）的打标链。
- 不能让普通聊天依赖意图领域：未绑定领域时照常聊天，只是不注入打标块。

## 约束

- 仓库流程：OpenSpec change + `docs/tasks` 看板卡先行；TDD；完成前跑 `cargo make` 验证。
- 本地操作止于 commit / merge，不 push。

## 方案

- **A. 全删意图层（含领域绑定与打标）**：最彻底，但会丢掉后续意图绑定下发所需的数据源。否决。
- **B. 只删前置判断与执行计划，保留领域绑定 + 意图列表打标（选定）**：符合用户描述的唯一意图用途。采纳。
- **C. 保留每回合意图路由但不展示（静默作用域）**：保留了按意图收窄工具的能力，但用户明确表示该能力不需要，后续改用任务级意图标签实现。否决。

## 已确定的决定

### 保留

- 会话 `intent_domain_id` 绑定、意图库/意图领域管理（`features::intent_management` 及前端管理页）。
- `TurnIntentContext`、`load_turn_intent_context`、`build_turn_intent_context` 及其系统提示词注入；`turn.intent_ids` 继续喂 `build_task_tool_entries`。
- `TaskMode`（auto/todo/dag）、`plan_dag`、`todo_write`、`TaskPanel`、`todo_runner` / `dag_runner` / `task_executor`、`task_state_updated`。
- DAG 节点的 `role` 解析（`dag_runner::resolve_role`），它不依赖意图。

### 删除

**api（`crates/api`）**
- `src/intent_plan.rs` 整个模块；`src/lib.rs:14` 的 `pub mod intent_plan`。
- `src/turn_intent.rs` 整个模块（纯判断层：chat/clarify/task/unavailable）。
- `src/session.rs`：`IntentOrigin`、`ResolvedIntent`（`:1801-1813`）、`resolve_decomposition*`（`:1823`、`:1849`）、`decompose_with_session_traced`（`:1896`）、`zero_decomposition`（`:1991`）、`IntentResolvedEvent` / `emit_intent_resolved` / `build_intent_resolved_event`（`:3480-3520` 附近）、`prepare_planned_turn`（`:1449`）、`planned_turn_content`（`:1477`）、`execute_planned_turn`（`:3405`）、`send_message_stream` / `run_stream_turn` / `prepare_turn*` 中的 `plan_id` 参数与分流（`:1028-1184`、`:1427`、`:1544`、`:1632`）、`active_plan_id` 处理（`:327`）。
- `src/execution.rs`：`ExecutionPlan` 重导出、`get_plan_detail`、`get_execution_status`。
- `src/state.rs`：`intent_router` 字段与构造（`:80`、`:1049-1068`）；`TurnLogBuffer.plan_id`、`bind_plan`、`turn_for_plan`（`:485`、`:709`、`:773`）。
- `src/intent.rs:546`：配方变更时 `clear_all_active_plans` 的调用。
- 测试：`tests/session_send.rs` 中计划相关用例；`tests/turn_intent_flow.rs`（整文件属判断链）。

**server（`crates/server`）**
- `src/methods/intent_plan.rs` 整个文件；`src/methods/mod.rs:9`。
- `src/methods/execution.rs` 的 `execute_plan`、`get_plan_detail`、`get_execution_status`。
- `src/dispatch.rs:19` 及其 `:562-587` 的 10 个分发分支。

**protocol（`crates/protocol`）**
- `INTENT_PLAN_*`（8 个，`methods.rs:357-374`）、`EXECUTION_EXECUTE_PLAN`、`EXECUTION_GET_PLAN_DETAIL`、`EXECUTION_GET_STATUS`。
- `events.rs:47` 的 `PlanProgressEvent`。

**desktop 前端（`crates/desktop/frontend/src`）**
- `api/plan.ts` 整文件；`api/tauri.ts:11` 的再导出；`api/session.ts` 的 `executePlan`、`getPlanDetail`；`api/intent.ts` 中的计划 payload 类型与 `IntentResolvedEvent`。
- store：`executionStatus`、`activePlan`、`planProgress`、`currentTurnIntent`、`planIntents`、`pendingPlan`、`planConfirmOpen` 及 `requestPlan` / `confirmPlan` / `cancelPlanConfirmation` / `retryPlanStep` / `skipPlanStep`（`sessionSlice.ts:37-39,49,59,65-66,103-105,148-149,655-990` 附近）；`store/index.ts:5,136,171-186`。
- 组件：`PlanTimeline.tsx`、`PlanConfirmDialog.tsx`、`ExecutionStatusBar.tsx`、`IntentResolvedBadge.tsx`（含 `IntentUncertaintyNotice`）、`ProjectTodoSection.tsx`（只渲染 ExecutionPlan）及其入口；`ChatArea.tsx` 中对应引用（`:14-17`、`:66`、`:225-240`、`:258`、`:296`、`:404-417`）。
- `App.tsx`：`plan_progress`、`intent_resolved` 监听（`:24`、`:100-102`、`:204-209`）。
- `types/index.ts:889-952` 的计划类型。
- 上述所有相关测试文件与用例。

**core（`crates/core`）**
- `src/db/plan_repo.rs` 整文件；`src/db/mod.rs:13`。
- `src/db/models.rs`：`ExecutionPlanRecord`、`PlanStepRecord`、`execution_status`、`active_plan_id`（`:74`、`:77`、`:280`、`:299`）。
- `src/db/repository.rs`：`execution_plans` / `execution_plan_steps` 建表与索引（`:300-327`）；迁移 v9 中的 `execution_status`、`active_plan_id`（`:629-642`）；SELECT/INSERT 列表（`:465-470`、`:1148-1168`）。保留 `mode` 列。
- `src/db/session_repo.rs` 中计划状态读写（`:22-203`、`:643`、`:657-717`，含 `set_session_active_plan`）。
- `src/db/intent_repo.rs:1094-1095` 测试夹具字段。
- `src/prompts`：`planner/system.md`、`decompose.md` 模板及其 id（`:34-35`、`ids.rs:23-24`），仅当无其他消费者时删除。
- `src/events.rs:106-113` 的 `plan_progress` 断言。

**agent / llm（`crates/agent`、`crates/llm`）**
- `orchestrator/plan_types.rs` 中计划专属类型（`ExecutionPlan`、`PlanStep`、`ExecStep`、`PlanStatus`、`StepStatus`、`PlanSource`、`PlanProgressEvent` 重导出）；`ExecutionLogEntry` 若被任务执行器共用则迁移保留。
- `orchestrator/planner.rs` 的 `LlmPlanner`（拆解 → ExecutionPlan）。
- `IntentRouter`（`crates/llm/src/intent/router.rs`）：删除 api 链路后若无其他消费者则删除，否则保留并在 change 里记录原因。
- `crates/desktop/tests/intent_decomposition_eval.rs`。

### 数据与迁移

- 新增一条迁移：删除 `execution_plans`、`execution_plan_steps` 两张表，删除 `sessions.active_plan_id`、`sessions.execution_status` 两列；保留 `sessions.mode`。
- 迁移前必须确认 bundled rusqlite 的 SQLite 版本支持 `ALTER TABLE ... DROP COLUMN`；不支持则改为重建表。
- 前端与后端不再读写这些表/列。

### 行为变化

- 发消息不再有前置拆解调用，也不再弹计划确认卡；消息直接进入统一回合。
- 每回合的工具集 = 会话配置的工具集，不再按意图收窄；模型与 `max_iterations` 取会话默认。
- 任务面板与 `intent_id` 打标保持不变；打标块仍来自会话意图领域。
- 计划时间线、执行状态栏、项目 TODO 页的计划视图、意图徽标与不确定性提示消失。

## 验证

- `cargo make rust-check`、`cargo make rust-clippy`、`cargo make rust-test`、`cargo make server-test`（如有相关用例）。
- `cargo make ui-typecheck`、`cargo make ui-test`。
- `cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`。
- 保留链回归：`build_turn_intent_context` 打标块测试；未绑定领域时聊天不注入打标块。

## 留给构建者

- `IntentRouter` 在 api 回合链之外的消费者（features、评测、脚本）的最终判定。
- `orchestrator` 中共享类型的最终归属（`ExecutionLogEntry` 等）。
- `pipeline_adapter` / workflow 对 `ExecStep` 的真实依赖范围。
- 迁移实现方式（drop column vs 重建表）。
- 行号以当前仓库为准，实施时以 grep 结果为准。
