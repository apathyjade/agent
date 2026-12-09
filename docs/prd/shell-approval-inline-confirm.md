---
status: approved
date: 2026-12-09
---
# Shell 永不硬拒 + 轻量内联审批 — PRD

## 1. 概述

两件事：

1. **shell 不在代码里被“直接拒绝”**。凡是会拦住 shell 执行的判定（工具策略拒绝名单、调用期白名单越界、运行策略禁用工具、审批等待超时），兜底一律变成「询问用户是否允许」，只有用户自己选拒绝才算拒绝。
2. **审批交互从全屏 Modal 降级为内联提示条**：贴在聊天输入框上方，一行命令摘要 + 允许 / 拒绝，不再有遮罩、焦点陷阱和阻塞感。

设计见 `docs/design/2026-12-09-shell-approval-inline-confirm-design.md`。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `ToolPolicy.deny_list` → `ApprovalDecision::Deny` | 名字级硬拒绝通道存在，一旦被配置就是“不问就拒” |
| `registry.execute_in_workspace` 白名单越界直接报错 | shell 越界时无用户介入机会 |
| `orchestrator::validate_tool_call` 对 `tools_enabled=false` / 白名单外直接判失败 | 同一策略的第二条硬拒绝路径 |
| 审批 120 秒超时按拒绝处理 | 用户只是没看到弹窗，调用就被判死 |
| `ToolApprovalDialog` 用 antd `Modal` + 遮罩 + 禁止 ESC | 打断心流，与已有的澄清卡、状态条风格不一致 |

## 3. 目标 / 非目标

**目标**

- 删除按名字硬拒绝的通道；shell 的任何一次调用最终都要经过用户确认。
- 用户确认界面：输入框上方内联条，非模态，可同时看到排队数量与完整参数（按需展开）。
- 除 shell 外，其它工具的越界仍按原语义硬拒绝（白名单是安全边界，不放宽）。

**非目标**

- 不改变 MCP 工具各自的 `deny` 配置语义（用户显式配置的拒绝保留）。
- 不做“本会话总是允许”持久化白名单。
- 不做审批历史面板。

## 4. 验收标准

1. `crates/llm/src/provider.rs` 中不存在 `deny_list` 与 `ApprovalDecision::Deny`，全仓无名字级硬拒绝路径。
2. shell 命中任一“会拒绝”的判定时，前端收到 `tool_approval_request`；用户允许则执行，拒绝才返回 `ApprovalDenied`。
3. shell 的审批不受 120 秒超时约束（其它工具不变）。
4. 审批提示条渲染在聊天输入框上方，无 Modal/遮罩；`allow`/`reject` 走 `tool.respond_tool_approval`，并发请求排队展示。
5. `cargo make ci`、`cargo make docs-check`、`cargo make flow-check`、`cargo make board-check` 全部通过。
