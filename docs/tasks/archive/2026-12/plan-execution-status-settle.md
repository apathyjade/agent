---
type: task
status: 已归档
req: "[[prd/plan-execution-status-settle]]"
id: plan-execution-status-settle#1
change: plan-execution-status-settle
verified: 31b7418
completed: 2026-12-19
---
# 计划执行结束后状态栏收尾

执行流正常结束后按后端计划终态收尾 `executionStatus` 并刷新计划详情；步数在无 `plan_progress` 事件时由 `activePlan.steps` 推导。

设计：`docs/superpowers/specs/2026-12-17-plan-execution-status-settle-design.md`
计划：`docs/superpowers/plans/2026-12-17-plan-execution-status-settle.md`
