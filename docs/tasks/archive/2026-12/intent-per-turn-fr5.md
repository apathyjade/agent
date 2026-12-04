---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 按意图展开子计划

对应 FR-5：每个 `task` 意图独立展开子步骤，保留 `intent_id` / `confidence` / `uncertain`。实现见 `crates/api/src/intent_plan.rs`。
