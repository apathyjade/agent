---
status: approved
date: 2026-12-19
---
# 移除意图管理并收敛到 Agent 定义（PRD）

> 取代 `docs/prd/intent-capability-package.md` 的意图模型；意图管理整体下线，能力配置统一收敛到 `AgentDef`。

## 1. 背景

意图管理的「识别/路由」早已被移除（`session.rs` 仅把领域与意图清单渲染成提示词块让模型打标），主会话回合不消费任何意图能力包；意图能力包只服务 DAG / todo 节点与带 `source_intent_id` 的子代理。意图配置与子代理定义（`agents/*.md`）在工具、模型、轮次、提示词上高度重叠，且 `execution.intent_id/name/instruction` 是从未被消费的死字段。

## 2. 范围

### 做
- 整体删除意图管理：领域/意图 CRUD、意图解析器、内置种子与导入导出、`intent.*` RPC、前端意图管理页与会话意图选择器、相关提示词块与测试。
- 意图能力包的全部能力维度收敛到 `AgentDef`，不丢能力：`tools`、`permissions`（三态权限规则）、`model`、`steps`（原 max_turns）、`system`（原 prompt_appendix 并入正文）、role（原 default_subagent，由节点 `role` 选择）、`skills`、`mcp_servers`。
- 执行链去掉 `intent_id` 打标与消费：`plan_dag`/`todo_write` 的 `intent_id`、DAG/todo 的意图参数、子代理 brief 的 `source_intent_id`、`turn_logs.intent_json`。
- `AgentDef` 收敛为唯一角色配置：删除 `execution` 段（`tools` 作唯一工具边界，`steps` 作唯一轮次上限）；新增 `skills`、`mcp_servers` 两个 frontmatter 字段。
- DAG/todo 节点与子代理按 role / `agent_id` 解析 `AgentDef`，统一应用其 `model`、`steps`、`permissions`、`skills`（技能附录渲染进系统提示）。
- `mcp_servers` 仅做解析、存储与 `agents.list_agents` 展示（执行期收窄另行跟进）。
- 子代理澄清 RPC `intent.get_pending_clarification` 迁到 `clarification.get_pending`。
- DB 迁移删除意图相关表与列。

### 不做
- MCP 执行期按声明收窄工具（另行跟进）。
- skills 安装/市场/管理页本身。
- 工作流引擎改动。

## 3. 验收

`cargo make ci`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check` 通过；子代理与节点能用 `agents/*.md` 的 `skills` 注入技能附录；仓库内无 `intent` 管理面残留。
