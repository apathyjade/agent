# 计划执行结束后状态栏收尾设计

日期：2026-12-17
状态：已确认（缺陷修复）

## 现象

计划确认执行后，即使回合已经结束，会话里仍显示「执行中」状态栏与 `0/N 步` 的执行计划时间线，且没有关闭按钮。

## 根因

- `confirmPlan`（`sessionSlice.ts:752`）置 `executionStatus: running` 后，成功路径没有任何收尾。
- 唯一的收尾来源是 `App.tsx` 监听的 `plan_progress` 事件；统一回合入口重构（`40a6f3a`）移除旧执行器后，后端不再发出该事件。
- `ExecutionStatusBar` 的「关闭」按钮只在非运行态渲染，运行态卡住后无法手动清理。
- 计划步数依赖 `planProgress`（来自同一事件），恒为 null，时间线永远显示 0/N。

## 方案

- `confirmPlan` 在 `executePlanStream` 正常 resolve 后调用 `getPlanDetail(planId)`，按 `plan.status` 收尾：
  - `cancelled` → 清空 `activePlan`，`executionStatus: idle`；
  - `failed` → `executionStatus: failed`，步骤索引与错误来自失败步骤；
  - 其余（completed / pending / running 残留）→ `executionStatus: completed`，保留计划供查看。
- 收尾前校验当前会话仍是发起执行的会话，避免切换会话后串台。
- `ExecutionStatusBar` / `PlanTimeline` 的 `completedSteps`：`planProgress?.completed_steps ?? activePlan.steps.filter(completed).length`。

## 备选（未采用）

- 后端恢复发送 `plan_progress`：改动面大，且实时进度是独立需求，另立任务。
- 仅在 `done` 分片里清状态：拿不到计划终态与真实步数。

## 我的决定

- 执行结束后保留计划展示（可折叠、可关闭），而不是直接清空：失败/跳步时用户仍需看到计划内容。
- 不新增「关闭」按钮的语义变化：收尾后处于非运行态，现有「关闭」自然可用。
