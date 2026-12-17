# 计划执行结束后状态栏收尾 Implementation Plan

**Goal:** 计划执行流结束后，状态栏与计划时间线退出「执行中」，显示后端真实终态与步数。

**Architecture:** 前端单点修复：`confirmPlan` 在 `executePlanStream` resolve 后拉取 `getPlanDetail`，按 `plan.status` 映射 `executionStatus`；状态栏/时间线的已完成步数在 `planProgress` 缺失时由 `activePlan.steps` 推导。后端不动。

**Tech Stack:** React 19 + Zustand + Vitest。

**Spec:** `docs/superpowers/specs/2026-12-17-plan-execution-status-settle-design.md`

## Global Constraints

- 禁止 `as any` / `@ts-ignore`；只用 `cargo make <task>`。
- 禁止 `git push`；本地 commit。
- 不改后端与事件协议。

## Review Focus

1. 成功路径：状态从 running → completed，`activePlan` 为刷新后的详情，步数正确。
2. 失败路径：`executePlanStream` reject → failed（保留错误）；后端计划 failed → failed 也带步骤错误。
3. cancelled 计划清空展示；切换会话后迟到的收尾不得写入新会话。
4. `planProgress` 仍存在时优先使用它。

---

### Task 0: 文档与变更记录

- [x] PRD / 卡片 / OpenSpec change / 本计划已建。

### Task 1: TDD 修复（前端）

**Files:**
- Modify: `crates/desktop/frontend/src/store/sessionSlice.ts`（`confirmPlan`）
- Modify: `crates/desktop/frontend/src/components/management/ExecutionStatusBar.tsx`
- Modify: `crates/desktop/frontend/src/components/session/PlanTimeline.tsx`
- Test: `crates/desktop/frontend/src/store/__tests__/sessionSlice.test.ts`

- [ ] **Step 1: 先写失败测试**：`计划执行流正常结束后退出运行态并同步计划终态`（getPlanDetail 第二次返回 completed 计划，断言 `executionStatus.type === 'completed'` 且 `activePlan.steps[0].status === 'completed'`）。
- [ ] **Step 2: 跑测试确认失败**：`cargo make ui-test-one src/store/__tests__/sessionSlice.test.ts`
- [ ] **Step 3: 实现**：`confirmPlan` try/catch 后加收尾；两组件步数推导。
- [ ] **Step 4: 跑测试确认通过** + `cargo make ui-typecheck`
- [ ] **Step 5: commit**（本地）
