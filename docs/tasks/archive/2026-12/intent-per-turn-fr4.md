---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 按意图组装能力包

对应 FR-4：计划步骤随 `plan_json` 携带 `scope` / `prompt_appendix` / `workflow`，工具取 `intent.allowed_tools ∩ 会话白名单`。实现见 `crates/api/src/intent_plan.rs`。
