---
type: task
status: 已归档
req: "[[prd/task-executor-split]]"
id: task-executor-split#1
change: task-executor-split
verified: bfb1d8a
completed: 2026-12-17
---
# 任务执行器拆分（todo / dag）

统一 `TaskExecutor` 接口：`TodoExecutor` 顺序执行清单项、`DagExecutor` 迁移现有依赖图调度；共享 `TaskNodeExecutor` 隔离节点回合；节点回合屏蔽任务工具；`turn_harness` 删除 todo 续跑判据。

设计：`docs/superpowers/specs/2026-12-17-task-executor-split-design.md`
计划：`docs/superpowers/plans/2026-12-17-task-executor-split.md`
