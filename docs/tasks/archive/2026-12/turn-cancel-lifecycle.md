---
type: task
status: 已归档
verified: 62717dd
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#2
change: turn-cancel-lifecycle
---
# 回合取消与会话生命周期状态机

修复 fast_loop 后台任务无取消、回合准入非原子、取消跳过 turn_logs.finish、session.cancel 未接入协议派发、错误分类靠字符串前缀。
