---
type: task
status: 已归档
verified: 4a679cc
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#3
change: db-git-blocking-io
---
# DB 与阻塞 IO 治理

SQLite 开启 WAL/busy_timeout 与事务边界，async 路径的同步 rusqlite/git2 调用移入阻塞线程池，配置保存改原子写，clarification 业务逻辑回流 api。
