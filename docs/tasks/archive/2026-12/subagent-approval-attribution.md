---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
id: subagent-approval-attribution#1
change: subagent-approval-attribution
verified: 833e40d
completed: 2026-12-10
---
# 审批请求带上会话归属

子代理后台触发 `ask` 权限时，审批事件没有会话维度，前端提示条无法区分当前会话与子代理。

- `ToolApprovalRequest.session_id`（无上下文时省略）；`SessionApprovalGate` 只补归属，判定仍委托进程级审批服务。
- `ToolRegistry` 注入具体审批服务，`ToolLoop` 与 `ExecutionRuntime` 运行期按会话 id 包一层，fast/deep 两条路径都覆盖。
- 前端提示条在会话不一致时显示「来自子代理会话」。
- 测试：`session_gate_tags_the_request_with_its_session`、`requests_without_session_omit_the_field`。

验证：`cargo make ci`、`ui-typecheck`、`rust-clippy`、`docs-check`、`flow-check` 全绿。
