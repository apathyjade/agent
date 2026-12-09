# 设计：shell 永不硬拒 + 轻量内联审批

日期：2026-12-09 · 关联 PRD：`docs/prd/shell-approval-inline-confirm.md`

## 1. 意图

用户要求：代码里不得出现“直接拒绝执行 shell”的兜底，一律改为询问；审批交互不要全屏弹窗，改成聊天窗口上方的轻量提示。

## 2. 现状（已核实）

- shell 工具本身没有硬编码拒绝：`ToolRegistry::new()` 默认启用 `shell`，`annotations` 为 `read_only=false / destructive=true`，`decide()` 因此返回 `Confirm`。
- 真正的“不问就拒”有四处：
  1. `crates/llm/src/provider.rs`：`ToolPolicy.deny_list` → `ApprovalDecision::Deny`（当前仅测试使用）。
  2. 白名单越界：`crates/agent/src/tools/registry.rs:380`、`crates/agent/src/orchestrator/runtime.rs:1292-1313`。
  3. MCP 工具 `ConfirmationMode::Deny`（`crates/features/src/mcp/manager.rs:856`）。
  4. 审批 120 秒超时按拒绝处理（`crates/agent/src/tools/approval.rs:103-115`）。
- 审批 UI 是 `crates/desktop/frontend/src/components/session/ToolApprovalDialog.tsx`（antd `Modal`，禁止 ESC / 点遮罩关闭）。

## 3. 方案取舍

| 方案 | 做法 | 取舍 |
|---|---|---|
| A（采纳） | 删除 `deny_list`/`Deny` 变体；越界与超时只在 shell 上转成询问；审批改为输入框上方内联条 | 改动集中、语义清晰；白名单对非 shell 仍是安全边界 |
| B | 所有工具的越界/超时都转询问 | 会架空意图级工具白名单，安全面扩大 |
| C | 只改前端 UI，后端拒绝逻辑不动 | 没解决“直接拒绝”的诉求 |

## 4. 后端改动

1. `crates/llm/src/provider.rs`
   - 删除 `ToolPolicy.deny_list` 与 `ApprovalDecision::Deny`；`decide()` 优先级变成 allow_list → confirm_list → footprint → destructive → allow。
   - 移除 `deny_list_wins_over_allow_list` 等测试。
2. `crates/agent/src/tools/registry.rs`
   - `run_entry` 的 `match` 去掉 `Deny` 分支。
   - `execute_in_workspace`：白名单越界且工具规范名为 `shell` 时，若存在审批闸门 → `gate.request(..., "shell call is outside the current tool scope")`；允许则继续执行（按不限制 scope 执行本次调用），拒绝返回 `AppError::ApprovalDenied`。无闸门时保留原错误（无法询问）。
3. `crates/agent/src/orchestrator/runtime.rs`
   - `validate_tool_call`：`shell` 跳过 `tools_enabled=false` 与白名单两条硬拒绝，交由注册表审批闸门询问（`is_shell` 归一别名）。
4. `crates/agent/src/tools/approval.rs`
   - `shell` 的 `request` 不做 120 秒超时，一直等到用户回复或通道关闭；其它工具保持原超时。
5. MCP `deny` 不变（用户显式配置）。

## 5. 前端改动

1. 新增 `components/session/ToolApprovalBar.tsx`：
   - 复用 `ToolApprovalDialog` 的事件监听与队列逻辑，去掉 `Modal`。
   - 结构：`ShieldAlert` 图标 + 工具名徽标 + 单行命令摘要（`arguments.command` 或工具名）+ 「详情」折叠完整 JSON + 拒绝 / 允许按钮 + 「还有 N 个待确认」。
   - Docker 风格与 `ClarifyPrompt` 一致（`rounded-lg border bg-gray-50`），渲染在输入框上方。
   - 空队列时渲染 `null`。
2. `ChatArea.tsx`：移除 `<ToolApprovalDialog />`，在输入区之上（澄清卡同位置）渲染 `<ToolApprovalBar />`。
3. 删除 `ToolApprovalDialog.tsx`。
4. 新增 `__tests__/ToolApprovalBar.test.tsx`（mock `@tauri-apps/api/event` 与 `api/rpc`）：事件入队 → 渲染摘要；点允许 → `rpc('tool.respond_tool_approval', { approved: true })` 且出队；连续两个事件显示排队数；空队列不渲染。

## 6. 留给实现者

- `is_shell` 归一别名用 `ToolRegistry::canonical_name`，避免 `bash`/`sh`/`run` 绕过。
- 前端文案沿用现有中文（“允许 / 拒绝 / 还有 N 个请求在排队”）。
- 测试先写（TDD）：后端 `decide()` 不再产生 `Deny`、`validate_tool_call` 放过 shell、`execute_in_workspace` 越界 shell 走审批；前端组件行为如 §5.4。
