---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
id: session-task-modes#1
change: session-task-modes
verified: e3dfc0b
completed: 2026-12-11
---
# 会话任务模式（auto / TodoWrite / DAG）

设计见 `docs/design/2026-12-11-session-task-modes-design.md`，计划见 `docs/plans/2026-12-11-session-task-modes.md`，change 见 `openspec/changes/session-task-modes/`。

## 完成内容

- [x] 会话 `task_mode`（auto/todo/dag）与 `session_task_state` 持久化
- [x] `todo_write` / `plan_dag` 工具与 auto 回合锁定
- [x] 模式门控提示片段与工具白名单
- [x] 前端三档切换与任务面板
