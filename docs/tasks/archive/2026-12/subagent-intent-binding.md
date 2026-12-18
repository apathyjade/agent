---
type: task
status: 已归档
verified: 5eca755
completed: 2026-12-19
req: "[[prd/intent-task-binding-refactor]]"
id: subagent-intent-binding#1
---
# 子代理按意图绑定的工具 / skills 下发

任务带 `intent_id` 交给子代理执行（DAG 节点 `HarnessNodeExecutor`、subagent 子会话）时，按该意图从 `resource_scopes(owner=intent)` 解析并下发能力（工具权限 / skills / 模型 / 提示 / 预算），已由 `intent-capability-package` 统一 resolver 落地。MCP 服务器执行期收窄拆分至 `intent-mcp-narrowing.md` 跟踪。
