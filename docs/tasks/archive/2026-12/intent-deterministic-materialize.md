---
type: task
status: 已归档
req: "[[prd/intent-task-binding-refactor]]"
id: intent-deterministic-materialize#1
dep: [intent-single-pass-task-contract#1]
change: intent-task-binding-refactor
progress: 1/1
verified: e355992
completed: 2026-12-16
---
# 确定性物化任务为步骤

`assemble_plan` 改为对每条任务生成恰一个 `PlanStep`（单 `intent_id` + scope 快照），移除默认 deep 二次 `DeepExpander` 调用。见计划 Task 3。
