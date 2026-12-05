---
type: task

status: 已归档
completed: 2026-12-05
req: "[[prd/intent-per-turn-clarification]]"
change: intent-turn-binding
verified: 1f5263a
---
# 意图落库与领域锁定

`session_turn_logs.intent_json` 迁移与读写；新会话不自动绑定领域；首条消息前必须选定领域，发出后不可修改。见 `docs/plans/2026-12-05-intent-tool-binding.md`。
