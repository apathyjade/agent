---
type: task
status: 已归档
req: "[[prd/unix-domain-socket-ipc]]"
id: unix-domain-socket-ipc#1
change: unix-domain-socket-ipc
verified: d233f4c
progress: 6/6
completed: 2026-12-28
---
# 统一本地 IPC 传输为 interprocess（Unix 域套接字）

需求见 `docs/prd/unix-domain-socket-ipc.md`；change 见 `openspec/changes/unix-domain-socket-ipc/`。

## 范围

- `crates/protocol`：端点命名按平台生成（Windows 命名管道名 / Unix socket 路径）。
- `crates/server`：监听器迁移到 `interprocess::local_socket`，保留单实例与自动 unlink。
- `crates/client`：连接迁移到 `interprocess::local_socket::tokio::Stream`，行帧不变。
- `crates/desktop`：移除 Windows-only 守卫，Unix 用 `SIGTERM` 终止旧 daemon。
- 文档与跨平台集成测试。

## 验证

- `cargo make ci` exit 0（fmt + clippy `-D warnings` + tsc + eslint + vitest + workspace Rust 测试 + ui build）。
- `crates/server` 集成测试新增 `addr_in_use_counts_as_already_serving`、`duplicate_listener_reports_already_serving`，原有 pipe 往返、单实例、多客户端、断连存活、shutdown 释放全部通过。
- `crates/protocol` 命名契约测试按平台断言通过。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
- 本机仅 Windows：Unix 分支（`#[cfg(unix)]`）待 CI 的 Ubuntu / macOS 任务编译与运行验证。
