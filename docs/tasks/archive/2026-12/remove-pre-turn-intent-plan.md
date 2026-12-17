---
type: task
status: 已归档
req: "[[prd/remove-pre-turn-intent-plan]]"
id: remove-pre-turn-intent-plan#1
change: remove-pre-turn-intent-plan
verified: c3a630c
completed: 2026-12-17
---
# 移除前置意图拆解与执行计划

删除每回合前置意图拆解、执行计划确认卡/时间线/状态栏与按意图作用域下发；保留意图领域绑定与 `intent_id` 打标链。设计：`docs/superpowers/specs/2026-12-17-remove-pre-turn-intent-plan-design.md`；计划：`docs/superpowers/plans/2026-12-17-remove-pre-turn-intent-plan.md`。

验证证据：`cargo make ci` 通过（fmt/clippy/tsc/rust test/ui build）；`agent-core`、`agent-api` 包测试全绿；`board-check`/`flow-check` 通过。用户已验收。
