---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 控制路由延迟与降级

对应 FR-10：新增 `intent.route_timeout_ms`（默认 3000）、`per_turn_routing` 灰度开关与 `clarify_max_rounds`，超时降级为 `Unavailable` 并记 trace。实现见 `crates/api/src/config.rs`、`crates/api/src/session.rs`。
