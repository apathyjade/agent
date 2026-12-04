---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 显式表达 chat 与 clarify

对应 FR-2：`chat` / `clarify` 作为系统级兜底意图注入候选，`task` 优先。实现见 `crates/llm/src/intent/` 与 `crates/api/src/turn_intent.rs`。
