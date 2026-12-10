---
type: task
status: 已归档
req: "[[prd/shell-approval-inline-confirm]]"
change: shell-approval-inline-confirm
verified: 1911a5c
completed: 2026-12-10
---
# 让 shell 永不被硬拒并把审批改成内联确认条

需求见 `docs/prd/shell-approval-inline-confirm.md`，设计见 `docs/design/2026-12-09-shell-approval-inline-confirm-design.md`，change 见 `openspec/changes/shell-approval-inline-confirm/`。

## 结论

- 代码中已无“按名字直接拒绝”的通道：`ToolPolicy.deny_list` 与 `ApprovalDecision::Deny` 删除。
- shell 的白名单越界、`tools_enabled=false`、审批等待超时都转成用户确认；拒绝才失败。
- 审批 UI 从 antd Modal 改为输入框上方内联条（`ToolApprovalBar`）。

## 验证

- `cargo make ci` exit 0（fmt / clippy -D warnings / tsc / rust test / ui build）。
- `cargo make ui-test` 147 passed；`cargo make ui-typecheck` 通过。
- `docs-check` / `flow-check` / `board-check` 均 0 错误。
