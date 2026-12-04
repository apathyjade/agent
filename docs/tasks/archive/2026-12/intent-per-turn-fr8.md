---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 收紧 active_plan_id 语义

对应 FR-8：只在用户确认计划后写入；普通聊天、0 意图、不可用都不写。实现见 `crates/api/src/session.rs`、`crates/api/src/intent_plan.rs`。
