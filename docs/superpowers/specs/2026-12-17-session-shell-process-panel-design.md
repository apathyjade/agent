# 会话后台进程面板设计

日期：2026-12-17
状态：待批准

## 意图

后台进程的「列表」能力从工具层挪到会话界面：输入框上方一个小入口，展开只显示**本会话运行中**的后台进程，能手动关闭。`shell_output` / `shell_kill` 工具保留、照常注册。

## 目标 / 非目标

- 目标：会话内可见本会话运行中的后台进程，并可一键关闭。
- 非目标：暂停/恢复（Windows 无 SIGSTOP，需逐进程挂起，本期不做）；已退出进程展示（对话流里已有执行信息）；进程输出预览。

## 现状

- 进程表 `ShellProcesses` 已带 `session_id` 归属、kill 进程树（`crates/agent/src/tools/shell_process.rs`）。
- `shell` 工具 `background: true` 启动，`shell_output`（无 id 时列出全部进程）/ `shell_kill` 管理（`shell_control.rs`）。
- 管理页已有全局 `ShellProcessPanel`；RPC `shell.list_processes` / `shell.kill_process` 与事件 `shell_process_changed` 均已存在。

## 方案

- A（选用）：输入区折叠条 + Popover，复用现有 store slice / RPC / 事件，前端按 `session_id` + `status === running` 过滤。
- B：会话侧边抽屉（仿 SessionLogPanel）。比 A 重，入口也不在输入框上方。
- C：保留管理页全局面板，仅加会话过滤。不满足「放到对应会话」。
- 数据侧（选用）：沿用现有全量 RPC，前端过滤；进程量小，不值得为会话过滤加后端参数。

## 改动清单

1. Rust `shell_output`：`id` 改为必填，删除无 id 的列表分支与 `render_list`，描述同步；`shell_kill` 不动。
2. 前端：移除 `ToolManagerPage` 中的 `ShellProcessPanel`；`ChatArea` 输入区（`ToolApprovalBar` 上方）新增折叠条，空列表不显示；展开为小列表（命令、状态、关闭按钮）。
3. 测试：Rust 工具单测（无 id 报参数错误 / 有 id 读输出）；前端面板测试（过滤、关闭、事件刷新）。

## 我的决定（可推翻）

- `shell_output` 的 id 必填——列表归 UI；若仍要模型能列进程，一行回退。
- 已退出/失败进程不出现在列表。
- 「关闭」即现有 `kill`（结束整个进程树）。
