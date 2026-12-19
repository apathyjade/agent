---
type: task
status: 已归档
verified: 976d95c
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#5
change: frontend-stream-session-routing
---
# 前端流式路由与会话切换竞态

流式分片按会话路由，切会话后旧流不污染新会话；selectSession 增加请求版本/当前 id 守卫消除乱序覆盖。
