---
type: task
status: 已归档
req: "[[prd/pending-todo-continue-session-isolation]]"
id: pending-todo-session-isolation#1
change: pending-todo-session-isolation
progress: 3/3
verified: 2da9640
completed: 2026-12-19
---
# 未完成任务清单自动续跑与新会话状态隔离

TurnHarness 在 closure 后仍有未完成待办/失败工具且预算未耗尽时自动续跑，预算耗尽才诚实收尾；前端 `newChat` / `createSession` 清空 `taskState`，新会话不再残留旧清单。
