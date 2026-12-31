---
type: task
status: 已归档
req: "[[prd/session-structure-refactor]]"
id: session-structure-refactor#1
change: session-structure-refactor
verified: e6ea88e
completed: 2026-12-31
---
# 建立会话 schema 版本化迁移与新存储结构

引入 `user_version` 版本化迁移与外键约束，重建 `sessions` 表并新增 Git/MCP/请求上下文会话附属表，完成旧库数据迁移、生命周期级联与 core 仓储测试。
