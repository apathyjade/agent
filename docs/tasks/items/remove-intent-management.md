---
type: task
status: 已完成
completed: 2026-12-19
req: "[[prd/remove-intent-management]]"
id: remove-intent-management#1
change: remove-intent-management
progress: 13/13
verified: 12248e5
---
# 移除意图管理并收敛到 Agent 定义

彻底删除意图管理（领域/意图/能力包/解析/种子/RPC/UI/表列），把意图能力包的全部能力维度收敛到 `AgentDef`：删 `execution` 段，新增 `skills` 与 `mcp_servers` frontmatter 字段；`tools`/`permissions`/`model`/`steps`/`system` 与 `skills` 由角色解析统一应用到子代理回合与 DAG/todo 节点，`mcp_servers` 先只解析/存储/展示。

设计见 `docs/design/2026-12-19-remove-intent-management-design.md`，任务清单见 `openspec/changes/remove-intent-management/tasks.md`。
