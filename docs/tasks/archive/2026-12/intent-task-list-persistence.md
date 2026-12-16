---
type: task
status: 已归档
req: "[[prd/intent-task-binding-refactor]]"
id: intent-task-list-persistence#1
dep: [intent-single-pass-task-contract#1, intent-deterministic-materialize#1]
change: intent-task-binding-refactor
progress: 1/1
verified: e355992
completed: 2026-12-16
---
# 任务清单落库与评测适配

`session_turn_logs.intent_json` 改存任务清单并容错读旧 `intents` 格式；`intent_decomposition_eval` 夹具与指标适配任务清单（set/ordered）。见计划 Task 6。
