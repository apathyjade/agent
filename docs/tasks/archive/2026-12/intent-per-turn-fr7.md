---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 路由不可用时降级

对应 FR-7：`Unavailable` 不落计划、不写 `active_plan_id`，按普通聊天回复，下一条消息重新路由。实现见 `crates/api/src/session.rs`、`crates/api/src/turn_intent.rs`。
