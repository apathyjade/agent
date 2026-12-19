---
type: task
status: 已归档
verified: c64c4ff
completed: 2026-12-19
req: "[[prd/intent-capability-package]]"
id: intent-capability-package#9
---
# 执行期按意图收窄 MCP 服务器

`ResolvedIntent.mcp_servers` 已从 `resource_scopes(owner=intent)` 读取、导出导入并写入任务快照，但 DAG / todo / 子代理执行链尚未据此过滤可用 MCP 工具。需在执行期为 MCP 工具按 `mcp:<server>` 来源应用意图绑定收窄（未配置则维持现状），并补齐悬空 MCP 服务器告警跳过测试。

> WP-13 清理：本任务依赖的意图管理（ResolvedIntent/resource_scopes）已随 remove-intent-management 移除，按已废弃关闭。
