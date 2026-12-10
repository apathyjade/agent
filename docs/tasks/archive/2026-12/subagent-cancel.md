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

## 追加：取消回报父会话

原先取消只 abort 任务，父会话完全不知道后台任务被中止了。

- `TaskSlot` 增加 `parent_session_id` / `agent_id`；`cancel_session` 返回 `Option<CancelledTask>`。
- `cancel_task` 改为 async：取消成功后立刻向父会话写一条 `[<agent>] cancelled` 并投 `subagent_report`（不排队等父回合空闲）。
- `deliver_report` 拆出 `deliver_now`，正常完成仍等待父回合空闲。
- 测试：`cancelling_a_task_reports_to_the_parent_session`；`subagent_runner` 8 passed。
