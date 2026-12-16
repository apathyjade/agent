---
type: task
status: 已归档
req: "[[prd/shell-approval-inline-confirm]]"
change: tool-permission-confirm-fallback
verified: b4c3522
completed: 2026-12-16
---
# 工具权限改为无默认拒绝、未勾选走确认

所有工具权限链路移除默认拒绝/硬过滤：未勾选的工具（会话、意图、角色、MCP 历史 deny）仍保留可用，执行前由用户确认；只有用户明确拒绝或缺少确认通道时才失败。

- `crates/agent/src/tools/registry.rs`：运行时不再按勾选列表移出工具，未勾选进入 `confirm_list`；越界调用请求审批网关，拒绝后才返回 `ApprovalDenied`。
- `crates/features/src/mcp/manager.rs`：删除 `Deny` 跳过注册与直接 `permission_denied`；历史 `deny` 按 `confirm_once` 处理。
- `crates/agent/src/orchestrator/planner.rs`、`crates/api/src/dag_runner.rs`：不再按勾选列表隐藏/改变只读判断范围。
- 前端：MCP 确认模式标签与意图/会话勾选提示改为“未勾选需确认”。
