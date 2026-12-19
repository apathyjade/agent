---
type: task
status: 已归档
verified: f792c84
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#1
change: workflow-lock-scope
---
# 工作流引擎锁与阻塞治理

修复 workflow engine 跨 await 持有 ProviderRegistry / ToolRegistry 全局锁，以及 skills env_status 持锁跨外部 CLI 探测。
