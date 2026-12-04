---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 按轮识别用户意图

对应 FR-1（每轮识别）：发送路径不再读 `active_plan_id` 作为意图缓存，路由结果绑定 `turn_id`。实现见 `crates/api/src/session.rs`、计划 `docs/plans/2026-12-04-intent-per-turn-clarification.md`。
