---
type: task
status: 已归档
req: "[[prd/shell-approval-inline-confirm]]"
id: shell-background-process#1
change: shell-background-process
progress: 5/5
verified: e56584b
completed: 2026-12-19
---
# shell 后台运行与进程管理

`shell` 支持 `background` 参数非阻塞启动长期进程；新增 `shell_output`（增量读输出）与 `shell_kill`（结束进程树）；进程表落盘日志、10 MB 封顶；RPC `shell.list_processes` / `shell.kill_process` + 事件 `shell_process_changed`；工具管理页新增后台进程面板可手动结束；老配置 v3→v4 迁移自动启用新工具；daemon 优雅退出清理全部进程，关窗口不杀。

设计与计划：`docs/superpowers/specs/2026-12-16-shell-background-process-design.md`、`docs/superpowers/plans/2026-12-16-shell-background-process.md`
