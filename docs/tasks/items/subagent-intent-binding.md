---
type: task
status: 待办
req: "[[prd/intent-task-binding-refactor]]"
id: subagent-intent-binding#1
---
# 子代理按意图绑定的工具 / skills 下发

任务带 `intent_id` 交给子代理执行（DAG 节点 `HarnessNodeExecutor`、subagent 子会话）时，按该意图从 `resource_scopes(owner=intent)` 读取绑定的工具白名单 / MCP / skills 并注入执行回合。暂缓实现，待意图绑定内容设计优化后再开工。
