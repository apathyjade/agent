---
status: approved
date: 2026-12-28
---
# Unix 域套接字本地 IPC 传输统一

## 问题

桌面端远程模式依赖常驻 `agent-server`，本地 IPC 传输目前只有 Windows 命名管道实现：非 Windows 下服务端 `--pipe` 直接报错退出、客户端 `connect_pipe` 返回不支持、桌面端启动即拒绝连接。项目宣称跨平台，但桌面端在 macOS / Linux 无法连接 daemon。

## 期望

用 `interprocess` 2.x `local_socket`（`tokio` feature）统一 Windows 命名管道与 Unix 域套接字：

- Windows 保持 `\\.\pipe\agent-<user>` 与 `first_pipe_instance` 单实例语义（第二个 daemon 退出码 3）。
- Unix 使用当前用户私有路径的域套接字（`$XDG_RUNTIME_DIR` 优先，缺省 `temp_dir()`），权限 `0600`，正常退出自动 unlink，崩溃残留的陈旧 socket 启动时可识别并回收。
- 桌面端在 macOS / Linux 可正常连接/拉起 daemon，协议不兼容且空闲时可用 `SIGTERM` 替换旧 daemon。
- JSON-RPC 协议、NDJSON 帧、事件补发、慢客户端保护与读侧断开取消语义不变。

## 非目标

- 不改 JSON-RPC 协议与事件语义；不改 stdio 传输。
- 不引入系统级服务管理（launchd / systemd unit）。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| unix-domain-socket-ipc#1 | 统一本地 IPC 传输为 interprocess（端点命名、服务端/客户端迁移、桌面端跨平台） | 1d | — |
