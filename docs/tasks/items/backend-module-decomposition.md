---
type: task
status: 待办
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#10
---
# 后端上帝模块拆分

拆分 ToolRegistry、skills/mod.rs、workspace/git.rs，合并重复 watcher 并支持关闭，MCP 健康 worker 支持取消。
