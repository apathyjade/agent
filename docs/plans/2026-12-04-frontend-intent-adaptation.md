# 前端意图适配补齐 Implementation Plan

> **状态：进行中**
> **Spec:** `docs/prd/intent-per-turn-clarification.md`

**背景：** 每轮意图识别已在后端落地（`turn_intent` + `execute_plan`），前端也已完成 outcome 分发。本次补齐剩余四处不可达/过时点。

## 范围

| 项 | 问题 | 方案 |
|----|------|------|
| P1 | `intent.per_turn_routing` 只从配置文件读，无 IPC，前端无法开关 | 新增 `intent.get_routing_config` / `intent.set_routing_config`，改 `state.config` 后 `AppConfig::save()`；前端在意图管理页顶部加「路由模式」卡片 |
| P2 | `skip_plan_step` / `retry_plan_step` 未注册到 server dispatch，前端无按钮 | 注册 `intent_plan.skip_plan_step` / `intent_plan.retry_plan_step`；`PlanTimeline` 失败步显示 retry/skip |
| P3 | 澄清提示只在内存，刷新后丢失 | 新增 `intent.get_pending_clarification`；切换/加载会话时回填 `clarifyPrompt` |
| P4 | 意图编辑页「后续接入字段（当前只保存，不参与路由）」文案可能过时 | 核对能力包实际消费字段后修正文案 |

## 契约

- `intent.get_routing_config` → `{ per_turn_routing: bool, clarify_max_rounds: u8, route_timeout_ms: u64 }`
- `intent.set_routing_config` ← 同形部分字段；校验 `1 <= clarify_max_rounds <= 10`、`100 <= route_timeout_ms <= 60000`；返回更新后配置
- `intent_plan.skip_plan_step` / `intent_plan.retry_plan_step` ← `{ session_id, plan_id, step_id }` → 更新后的 `PlanDetail`（与 `intent_plan.get_plan_detail` 同形）
- `intent.get_pending_clarification` ← `{ session_id }` → `{ question, round, max_rounds } | null`

## 约束

- 命令一律 `cargo make <task>`；注释中文、IPC 名英文；禁止 `unwrap`/`expect`（测试除外）、`as any`。
- TDD：先失败测试再实现。
- 后端 lane 与前端 lane 写作用域不重叠，可并行。

## 任务

### T1 后端：路由配置 IPC（P1）
Files: `crates/api/src/intent.rs`、`crates/server/src/methods/intent.rs`、`crates/server/src/dispatch.rs`
Test: `crates/api/src/intent.rs` 单测 + `cargo make rust-test-one routing_config`

### T2 后端：失败步 retry/skip IPC（P2）
Files: `crates/server/src/methods/intent_plan.rs`、`crates/server/src/dispatch.rs`
Test: `cargo make rust-test-one skip_plan_step` / `retry_plan_step`

### T3 后端：待答澄清读取 IPC（P3）
Files: `crates/api/src/intent.rs`、`crates/server/src/methods/intent.rs`、`crates/server/src/dispatch.rs`
Test: `cargo make rust-test-one pending_clarification`

### T4 前端：路由模式卡片（P1）
Files: `crates/desktop/frontend/src/api/intent.ts`、`crates/desktop/frontend/src/components/management/IntentManagerPage.tsx`
Test: `crates/desktop/frontend/src/components/management/__tests__/IntentManagerPage.test.tsx`

### T5 前端：失败步 retry/skip（P2）
Files: `crates/desktop/frontend/src/api/plan.ts`、`crates/desktop/frontend/src/components/session/PlanTimeline.tsx`、`crates/desktop/frontend/src/store/sessionSlice.ts`
Test: `crates/desktop/frontend/src/components/session/__tests__/PlanTimeline.test.tsx`

### T6 前端：澄清提示回填（P3）
Files: `crates/desktop/frontend/src/api/intent.ts`、`crates/desktop/frontend/src/store/index.ts`（或 sessionSlice 的会话切换处）
Test: `cargo make ui-test-one sessionSlice`

### T7 前端：意图编辑页文案（P4）
Files: `crates/desktop/frontend/src/components/management/IntentManagerPage.tsx`
