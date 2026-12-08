---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: intent-config-convergence
verified: 4785f65
completed: 2026-12-08
---
# 意图配置收敛：tool_ceiling 显式化与空交集告警

需求见 PRD 的 FR-7.2、FR-7.3（先兼容读）；change 见 `openspec/changes/intent-config-convergence/`。

## 完成内容

- `IntentJson` 新增 `tool_ceiling`：非空时优先于 `allowed_tools`，否则回落；导入落库仍写 `allowed_tools`（写路径未变），导出保持旧键。
- `IntentInfo` 新增只读 `tool_ceiling`，与 `allowed_tools` 同值，供前端按新名展示。
- `RoleConfig::resolved_preferred_roles(default_agent)`：新字段非空直接用；否则把 `code_explorer`/`code_editor`/`shell`（及 explorer/editor/runner）映射为角色名；`thinker` 等歧义值返回空。
- `effective_tools`：任一层上限存在但交集为空时 `log::warn!` 并按空集返回；`effective_tools_for_role` 的重复告警已移除。

## 验证

- `cargo make ci` exit 0。
- `cargo test -p agent-core -p agent-features -p agent-engine`：68 / 140 / 171 passed，0 failed（新增 4 个：tool_ceiling 优先级与回落、角色映射与歧义）。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
