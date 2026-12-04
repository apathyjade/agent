---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 多步失败快速失败与续跑

对应 FR-12：失败步标记 `Failed`、后续保持 `Pending`；新增 `skip_plan_step` / `retry_plan_step`，续跑跳过 `Completed` / `Skipped`。实现见 `crates/api/src/intent_plan.rs`、`crates/agent/src/orchestrator/runtime.rs`。
