---
type: task
status: 已归档
verified: 50a70c6
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#10
change: backend-module-decomposition
---
# 后端上帝模块拆分

拆分 ToolRegistry、skills/mod.rs、workspace/git.rs，合并重复 watcher 并支持关闭，MCP 健康 worker 支持取消。
