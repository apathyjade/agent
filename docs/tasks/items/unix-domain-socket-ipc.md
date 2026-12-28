---
type: task
status: 进行中
req: "[[prd/unix-domain-socket-ipc]]"
id: unix-domain-socket-ipc#1
change: unix-domain-socket-ipc
---
# 统一本地 IPC 传输为 interprocess（Unix 域套接字）

需求见 `docs/prd/unix-domain-socket-ipc.md`；change 见 `openspec/changes/unix-domain-socket-ipc/`。

## 范围

- `crates/protocol`：端点命名按平台生成（Windows 命名管道名 / Unix socket 路径）。
- `crates/server`：监听器迁移到 `interprocess::local_socket`，保留单实例与自动 unlink。
- `crates/client`：连接迁移到 `interprocess::local_socket::tokio::Stream`，行帧不变。
- `crates/desktop`：移除 Windows-only 守卫，Unix 用 `SIGTERM` 终止旧 daemon。
- 文档与跨平台集成测试。
