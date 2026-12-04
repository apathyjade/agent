---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 计划先预览后执行

对应 FR-6：`task` 结局只落 `pending` 预览，确认后由 `intent_plan::execute_plan` 执行；预览前不产生工具调用。实现见 `crates/api/src/session.rs`、`crates/api/src/intent_plan.rs`。
