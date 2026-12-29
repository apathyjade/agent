---
type: task
status: 已归档
req: "[[prd/local-engine-embedding]]"
id: local-engine-embedding#2
change: daemon-client-lifecycle
verified: f1f3aaf
completed: 2026-12-29
---
# daemon 连接/拉起生命周期下沉 agent-client

关联 PRD：[[prd/local-engine-embedding]]。

## 范围

- `agent-core::paths` 默认路径；`agent-client` daemon 生命周期、二进制定位、`EventCursor`。
- 桌面端 `remote.rs` 改用 client 实现；`--stdio` 探测常驻 daemon 守卫。

## 验证

- client/server/desktop 定向测试与 `cargo make ci` 相关门禁通过。
