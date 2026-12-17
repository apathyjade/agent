# 移除前置意图拆解与执行计划 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 删除每回合前置意图拆解与执行计划整条链，保留意图领域 → 意图列表 → `intent_id` 打标链。

**Architecture:** 从外到内按编译单元删除：前端（TS 独立）→ protocol/server 入口 → api（拆解、计划、回合分流）→ agent/llm 残留 → core 数据库迁移。每个任务结束时仓库可编译、保留链的回归测试为绿。

**Tech Stack:** Tauri 2 + Rust（api/server/core/agent/llm）+ React 19/TS 前端。

**Spec:** `docs/superpowers/specs/2026-12-17-remove-pre-turn-intent-plan-design.md`

## Global Constraints

- 一律用 `cargo make <task>`，不写裸 `cargo` / `pnpm` / `npx`。
- 注释/文档用简体中文；标识符、日志、错误 Display 用英文。
- 不用 `unwrap` / `expect`（`crates/desktop/clippy.toml`），CI 以 `-D warnings` 跑 clippy。
- 只做本地 `commit` / `merge`，禁止 `git push`。
- 保留链不可动：`TurnIntentContext`、`load_turn_intent_context`、`build_turn_intent_context`、`turn.intent_ids` → `build_task_tool_entries`、`TaskMode`、`plan_dag`、`todo_write`、`TaskPanel`、`todo_runner` / `dag_runner` / `task_executor`。
- 不清理旧 orchestrator（`TaskGraph` / `Dispatcher` / `CriticAgent`），除非某处仅被本次删除链引用。
- 行号以当前仓库为准，实施时以 grep 结果为准。

## Review Focus

- 未绑定意图领域的会话发消息：不得因删除计划链而报错、阻塞或弹出任何计划 UI。
- 已绑定领域的会话：系统提示词里仍有 `[可用意图]` 打标块，todo/DAG 条目可带合法 `intent_id`。
- 旧数据库升级：含 `execution_plans` 数据与 `active_plan_id` 的库迁移后，会话、消息、任务状态不丢。
- 任务模式 auto/todo/dag：任务工具仍按模式注入，DAG 并发与跳过下游行为不变。
- 前端残留事件（`plan_progress` / `intent_resolved`）不再被监听后，不得造成 store 报错或白屏。

---

### Task 1: 前端删除计划与意图判断 UI

**Files:**
- Delete: `crates/desktop/frontend/src/api/plan.ts`
- Delete: `crates/desktop/frontend/src/components/session/PlanTimeline.tsx`
- Delete: `crates/desktop/frontend/src/components/session/PlanConfirmDialog.tsx`
- Delete: `crates/desktop/frontend/src/components/session/IntentResolvedBadge.tsx`
- Delete: `crates/desktop/frontend/src/components/management/ExecutionStatusBar.tsx`
- Delete: `crates/desktop/frontend/src/components/management/ProjectTodoSection.tsx`
- Modify: `crates/desktop/frontend/src/api/tauri.ts`（去掉 plan 再导出）
- Modify: `crates/desktop/frontend/src/api/session.ts`（删 `executePlan`、`getPlanDetail`）
- Modify: `crates/desktop/frontend/src/api/intent.ts`（删 `IntentResolvedEvent` 与计划 payload 类型）
- Modify: `crates/desktop/frontend/src/store/sessionSlice.ts`（删 `executionStatus` / `activePlan` / `planProgress` / `currentTurnIntent` / `planIntents` / `pendingPlan` / `planConfirmOpen` 及 `requestPlan` / `confirmPlan` / `cancelPlanConfirmation` / `retryPlanStep` / `skipPlanStep`）
- Modify: `crates/desktop/frontend/src/store/index.ts`（初始化与事件处理）
- Modify: `crates/desktop/frontend/src/App.tsx`（删 `plan_progress` / `intent_resolved` 监听）
- Modify: `crates/desktop/frontend/src/components/session/ChatArea.tsx`（删四个组件引用与计划分支）
- Modify: `crates/desktop/frontend/src/components/management/ProjectDetailPanel.tsx`（删 ProjectTodoSection 入口）
- Modify: `crates/desktop/frontend/src/types/index.ts`（删计划类型）
- Delete/Modify: 上述组件的测试文件与用例

**Interfaces:**
- Consumes: 无。
- Produces: 前端不再引用 `execution.*` / `intent_plan.*` RPC，也不再持有计划状态。

- [ ] **Step 1: 记录基线**

Run: `cargo make ui-typecheck` && `cargo make ui-test`
Expected: 全部通过（当前基线）。

- [ ] **Step 2: 保留链回归测试先在场**

确认 `TaskPanel.test.tsx` 覆盖 todo 与 dag 两种渲染；若缺 dag 用例，补一个 `taskState.kind === 'dag'` 渲染断言。

- [ ] **Step 3: 删除组件、api、store 字段与引用**

按 Files 清单删除；`ChatArea` 只保留 `IntentUncertaintyNotice` 之外的聊天结构（该提示一并删除），`handleChatSend` 直接调用发送，不再走 `requestPlan`。

- [ ] **Step 4: 跑类型检查看失败并修复**

Run: `cargo make ui-typecheck`
Expected: 先出现残留引用的失败，逐个修掉直到通过。

- [ ] **Step 5: 跑前端测试**

Run: `cargo make ui-test`
Expected: 删除对应测试后全部通过；`TaskPanel` 用例仍绿。

- [ ] **Step 6: Commit**

```bash
git add crates/desktop/frontend
git commit -m "refactor(ui): 移除前置意图计划与状态栏界面"
```

---

### Task 2: protocol 常量与 server 入口删除

**Files:**
- Modify: `crates/protocol/src/methods.rs`（删 `INTENT_PLAN_*` 8 个、`EXECUTION_EXECUTE_PLAN`、`EXECUTION_GET_PLAN_DETAIL`、`EXECUTION_GET_STATUS`）
- Modify: `crates/protocol/src/events.rs`（删 `PlanProgressEvent`）
- Delete: `crates/server/src/methods/intent_plan.rs`
- Modify: `crates/server/src/methods/mod.rs`（删模块声明）
- Modify: `crates/server/src/methods/execution.rs`（删 `execute_plan`、`get_plan_detail`、`get_execution_status`）
- Modify: `crates/server/src/dispatch.rs`（删导入与 10 个分发分支）
- Modify: `crates/server/tests/domain_intent.rs`（删 `intent_plan.cancel_plan` 用例）

**Interfaces:**
- Consumes: Task 1 已不再调用这些 RPC。
- Produces: `intent_plan.*` / `execution.execute_plan` / `execution.get_plan_detail` / `execution.get_status` 不再存在。

- [ ] **Step 1: 记录基线**

Run: `cargo make rust-check`
Expected: 通过。

- [ ] **Step 2: 删除 protocol 常量与 server 方法**

按 Files 清单删除。

- [ ] **Step 3: 修编译**

Run: `cargo make rust-check`
Expected: 报告残留引用（含 `crates/client` 若引用常量）；逐个修掉直到通过。

- [ ] **Step 4: 跑 server 测试**

Run: `cargo make server-test`
Expected: 删除相应用例后通过。

- [ ] **Step 5: Commit**

```bash
git add crates/protocol crates/server
git commit -m "refactor(server): 删除意图计划与执行计划 RPC"
```

---

### Task 3: api 删除拆解与计划链

**Files:**
- Delete: `crates/api/src/intent_plan.rs`、`crates/api/src/turn_intent.rs`
- Modify: `crates/api/src/lib.rs`（删 `pub mod intent_plan;`、`turn_intent`）
- Modify: `crates/api/src/execution.rs`（删 `ExecutionPlan` 重导出与 `get_plan_detail`）
- Modify: `crates/api/src/session.rs`（删 `ResolvedIntent` / `IntentOrigin` / `resolve_decomposition*` / `decompose_with_session_traced` / `zero_decomposition` / `IntentResolvedEvent` / `emit_intent_resolved` / `build_intent_resolved_event` / `prepare_planned_turn` / `planned_turn_content` / `execute_planned_turn` / `plan_id` 参数与分流 / `active_plan_id`）
- Modify: `crates/api/src/state.rs`（删 `intent_router` 字段与构造、`TurnLogBuffer.plan_id`、`bind_plan`、`turn_for_plan`）
- Modify: `crates/api/src/intent.rs`（删 `clear_all_active_plans` 调用）
- Delete/Modify: `crates/api/tests/turn_intent_flow.rs`、`crates/api/tests/session_send.rs` 中计划相关用例

**Interfaces:**
- Consumes: Task 2 已删 server 入口。
- Produces: 回合只走「打标上下文 + 统一执行器」；`build_turn_intent_context` / `load_turn_intent_context` 保留原签名。

- [ ] **Step 1: 保留链回归测试先在场**

在 `crates/api/src/session.rs` 的测试模块补两条：
- 绑定领域且有启用意图 → `build_turn_intent_context(...).block` 含 `[可用意图]` 且 `intent_ids` 非空；
- 未绑定领域且无意图 → `block` 为 `None`。

- [ ] **Step 2: 跑测试确认现状**

Run: `cargo make rust-test`
Expected: 新用例通过（现状已满足）。

- [ ] **Step 3: 删除计划链代码并修编译**

按 Files 清单删除；`send_message_stream` / `run_stream_turn` / `prepare_turn*` 去掉 `plan_id` 参数。

- [ ] **Step 4: 跑 Rust 测试**

Run: `cargo make rust-test`
Expected: 通过；保留链两条回归用例仍绿。

- [ ] **Step 5: Commit**

```bash
git add crates/api
git commit -m "refactor(api): 移除前置意图拆解与执行计划回合"
```

---

### Task 4: agent / llm 残留清理

**Files:**
- Modify: `crates/agent/src/orchestrator/plan_types.rs`（删计划专属类型；被任务执行器共用的类型迁移保留）
- Modify: `crates/agent/src/orchestrator/planner.rs`（删 `LlmPlanner`）
- Modify: `crates/agent/src/orchestrator/mod.rs`（同步导出）
- Modify: `crates/llm/src/intent/router.rs`、`crates/llm/src/intent/mod.rs`（若无其他消费者则删 `IntentRouter` 与相关测试）
- Delete: `crates/desktop/tests/intent_decomposition_eval.rs`

**Interfaces:**
- Consumes: Task 3 已无 api 调用方。
- Produces: 无计划相关类型残留；`plan_dag` 的 `DagNode` / `DagEdge` 不受影响（在 `agent/src/tools/plan_dag.rs`）。

- [ ] **Step 1: 确认残留消费者**

Run: `rg -n "IntentRouter|LlmPlanner|ExecutionPlan|PlanProgressEvent" crates`
Expected: 只剩本任务要删的定义与测试。

- [ ] **Step 2: 删除并修编译**

Run: `cargo make rust-check`

- [ ] **Step 3: 跑测试**

Run: `cargo make rust-test`

- [ ] **Step 4: Commit**

```bash
git add crates/agent crates/llm crates/desktop/tests
git commit -m "refactor(engine): 清理计划类型与意图路由器残留"
```

---

### Task 5: core 数据库迁移与仓库清理

**Files:**
- Delete: `crates/core/src/db/plan_repo.rs`
- Modify: `crates/core/src/db/mod.rs`（删模块）
- Modify: `crates/core/src/db/models.rs`（删 `ExecutionPlanRecord`、`PlanStepRecord` 与 `execution_status`、`active_plan_id` 字段）
- Modify: `crates/core/src/db/repository.rs`（删建表/索引、迁移 v9 中两列、SELECT/INSERT 列表；新增迁移删两表两列，保留 `mode`）
- Modify: `crates/core/src/db/session_repo.rs`（删计划状态读写与 `set_session_active_plan`）
- Modify: `crates/core/src/db/intent_repo.rs`（删测试夹具字段）
- Modify: `crates/core/src/prompts/mod.rs`、`ids.rs`（删计划/拆解模板，若确认无其他消费者）
- Modify: `crates/core/src/events.rs`（删 `plan_progress` 断言）

**Interfaces:**
- Consumes: Task 3/4 已无 `active_plan_id` / `ExecutionPlan` 读写方。
- Produces: `sessions` 表不含 `active_plan_id`、`execution_status`；`execution_plans`、`execution_plan_steps` 表不存在。

- [ ] **Step 1: 写迁移测试（失败）**

在 `crates/core/src/db/repository.rs` 测试模块：用旧结构建库并插入一条 `execution_plans` 行、一条带 `active_plan_id` 的会话与消息；跑迁移后断言两表不存在、两列不存在、会话与消息仍在。

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test`
Expected: FAIL（迁移尚未实现）。

- [ ] **Step 3: 实现迁移**

先确认 bundled SQLite 支持 `ALTER TABLE ... DROP COLUMN`；不支持则重建表。新增版本号按 `repository.rs` 既有迁移方式递增。

- [ ] **Step 4: 删除 plan_repo 与相关字段/方法**

- [ ] **Step 5: 跑测试**

Run: `cargo make rust-test`
Expected: 通过。

- [ ] **Step 6: Commit**

```bash
git add crates/core
git commit -m "refactor(core): 删除执行计划存储并迁移旧库"
```

---

### Task 6: 全量验证与文档收尾

**Files:**
- Modify: `docs/tasks/items/<本项目任务卡>.md`（状态与 `verified`）
- Modify: 受影响的项目文档（如 `docs/agents/business.md` 中描述前置拆解的段落）

- [ ] **Step 1: 全量 CI**

Run: `cargo make ci`
Expected: fmt + clippy + tsc + rust test + ui build 全通过。

- [ ] **Step 2: 流程校验**

Run: `cargo make docs-check` && `cargo make board-check` && `cargo make flow-check`
Expected: 全通过；看板卡 `tasks.md` 全勾后归档（`cargo make change-archive <name>` → `cargo make board-archive`）。

- [ ] **Step 3: Commit**

```bash
git add docs
git commit -m "docs: 更新移除前置意图计划后的流程说明"
```
