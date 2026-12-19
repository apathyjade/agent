---
type: task
status: 已归档
verified: 2a5dfb9
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#9
change: session-service-decomposition
---
# api/session 拆分与 server 业务回流

把 api/session.rs 按回合编排/持久化/流式适配拆分，收敛两条近似 harness 循环与硬编码 fast 路径，移除或实现 unarchive 协议死路径，server 传输层不再锁 DB 解析业务 JSON。
