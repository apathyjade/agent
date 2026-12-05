---
type: task

status: 已完成
completed: 2026-12-05
req: "[[prd/intent-per-turn-clarification]]"
change: intent-routing-frontend-adapt
verified: 6d6b535
---
# 意图路由后端 IPC 补齐

P1/P2/P3 后端侧：新增 `intent.get_routing_config` / `intent.set_routing_config`（改 `state.config` 并 `AppConfig::save()`）、注册 `intent_plan.skip_plan_step` / `intent_plan.retry_plan_step`、新增 `intent.get_pending_clarification`。计划见 `docs/plans/2026-12-04-frontend-intent-adaptation.md`。
