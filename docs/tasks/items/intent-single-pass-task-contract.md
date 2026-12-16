---
type: task
status: 已完成
req: "[[prd/intent-task-binding-refactor]]"
id: intent-single-pass-task-contract#1
change: intent-task-binding-refactor
progress: 1/1
verified: e355992
completed: 2026-12-16
---
# 单段产出任务清单契约

拆解提示词与解析改为产出有序任务清单（每任务一意图），兼容旧 `intents` 键回落，服务端校验 `intent_id` 属于候选。见计划 Task 2。
