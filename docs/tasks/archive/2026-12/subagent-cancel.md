---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
id: subagent-cancel#1
change: subagent-cancel
verified: f438c7d
completed: 2026-12-10
---
# 支持取消单个子代理任务

子代理后台任务此前只能随进程退出全量取消，用户无法中止跑偏的单个任务。

- 后端：`BackgroundRuns::cancel_session(session_id)` 按子会话 abort 在跑任务，移出句柄表、保留会话登记（可续跑）。
- 协议：`subagent.cancel`（`session_id` → `{ cancelled: bool }`），`false` 表示无在跑任务而非错误。
- 前端：侧栏子代理会话行「停止」按钮（二次确认），取消后刷新会话列表。

验证：`cargo make ci`、`ui-typecheck`、`docs-check`、`flow-check` 全绿；`subagent_runner` 7 passed（含两个取消测试）。
