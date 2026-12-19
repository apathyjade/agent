---
type: task
status: 已归档
req: "[[prd/project-overview]]"
id: project-overview#1
change: project-overview
progress: 9/9
verified: 0b903d5
completed: 2026-12-19
---
# 项目概况（内置工具 + 指纹懒刷新）

实现内置工具 `project_overview`：L1 事实实时扫描 + L2 AI 语义分节 + sha256 指纹判脏懒刷新（审批、单飞、失败冷却、按分支存储、合并事件提升 / 标 stale），不写用户仓库。

实施计划见 `docs/plans/2026-12-17-project-overview.md`。
