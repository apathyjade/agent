# 子代理会话隐藏与父会话内查看设计

> 日期：2026-12-16
> 状态：待评审
> 关联：[子代理模式设计](2026-12-09-subagent-mode-design.md)、[子代理取消](../tasks/archive/2026-12/subagent-cancel.md)

## 1. 背景与目标

`subagent` 工具会在 `sessions` 表创建 `kind = "subagent"`、带 `parent_session_id` 的子会话。
当前 `session.list_sessions` 与项目会话查询都会把子会话原样返回，左侧栏以 `[子代理]` 行平铺展示，
子代理一多主列表就被刷屏，且子会话与主会话混在一起。

目标：**子代理子会话完全不出现在主列表，只在父会话内可查看与管理。**

## 2. 方案选择

- **方案一（选定）**：后端列表查询过滤 subagent + 新增 `session.list_children` + 父会话顶栏「子代理」抽屉查看子会话与只读消息记录。
- 方案二（放弃）：只做列表过滤，父会话内无子会话入口；子代理过程不可追溯，不满足"只在父会话内看到"。

## 3. 设计

### 3.1 后端过滤与查询

- `api::session::list_sessions`：在拼接 `include_archived` / `project_id` 过滤之前先剔除 `kind == "subagent"`，所有调用路径（含归档视图）都不返回子会话。
- `api::project::get_project_sessions`：同样剔除 `kind == "subagent"`，项目详情会话列表不出现子会话。
- 新增 RPC `session.list_children`（`protocol::methods::SESSION_LIST_CHILDREN`）：
  - 参数 `{ session_id: string }`，返回该会话的全部子会话（`db.child_sessions`，`created_at ASC`）。
  - 父会话不存在或无子会话时返回 `[]`，不报错。
  - 不改 `session.get_session`：按 id 读单个会话仍能读到子会话（抽屉需要用）。
- 取消子代理复用已有 `subagent.cancel`。

### 3.2 前端

- 侧栏 `Sidebar` 删除 `[子代理]` 行渲染与行内停止按钮（列表已不含子会话）。
- 会话 store 新增：`childSessions`、`subagentPanelOpen`、`selectedChildSessionId`、`childMessages`；
  动作：`fetchChildSessions(parentId)`、`openSubagentPanel` / `closeSubagentPanel`、
  `selectChildSession(childId)`（调 `getMessages` 只读拉取）、`cancelChildSession(childId)`（调 `subagent.cancel` 后刷新）。
- 父会话 `ChatArea` 顶栏在存在子会话时显示「子代理 N」按钮，打开右侧抽屉 `SubagentPanel`：
  - 左侧子会话列表：标题、状态标签、创建时间、运行中可「停止」（二次确认）。
  - 右侧只读消息记录（复用 `MessageList`），不提供输入框；不切换 `currentSession`。
  - 打开抽屉、切换当前会话、收到当前父会话的 `subagent_report` 时刷新子会话列表。

### 3.3 非目标

- 不改子会话创建、执行、落库与报告机制。
- 不做侧栏嵌套树或跨父会话的子代理中心。
- 不处理父会话删除后遗留子会话的级联清理（沿用现状）。

### 3.4 约束

- 只读查看不改变当前会话的 Busy 锁、流式状态与事件路由。
- 复用现有 `MessageList`、`Tag`、`Popconfirm` 与右侧面板样式，避免新交互体系。

## 4. 验证

- Rust：`list_sessions` 过滤 subagent（含归档/项目过滤）；`session.list_children` 只返回指定父会话子会话。
- 前端：store 拉取/切换/取消子会话；`SubagentPanel` 空态、列表、点开消息、停止按钮。
- 命令：`cargo make rust-test`（相关用例）、`cargo make ui-typecheck`、`cargo make ui-test`、`cargo make docs-check`、`cargo make flow-check`。
