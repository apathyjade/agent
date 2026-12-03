# 构建环境与长尾坑

> 承接根 [AGENTS.md](../../AGENTS.md) 第 4 段。只留**环境相关、易复发**的坑；Rig / 工具 / MCP / 记忆的坑见 [architecture.md](architecture.md)，字符串与配置见 [code-style.md](code-style.md)。

## C 依赖 D8050（MSVC 14.44）

cc-rs 在 debug 构建下给 C 源文件加 `-Z7`；本机 MSVC 14.44.35207 在「cl.exe 由 Rust 进程 `CreateProcess` 启动 + `-Z7`」时报：

```
cl : Command line error D8050 : cannot execute '...c1.dll': failed to get command line into debug records
```

`aws-lc-sys` / `stacker` / `libsqlite3-sys` / `bzip2-sys` 从零编译都会失败（同样命令行由 cmd.exe 启动则正常）。

- 规避已写入根 `Cargo.toml`：`[profile.dev.package."*"] debug = false`（`test` 同理），依赖不带 debuginfo，workspace 自身 crate 不受影响。
- **勿删该配置**，除非确认环境已修复（升级/降级 MSVC 后可删掉验证）。

## WebView2 启动失败（Low IL）

受限沙箱构建的产物会继承 `Mandatory Label\Low Mandatory Level`，运行 `target/debug/agent.exe` panic 在 `Failed to setup app: ... failed to create webview`，错误码随状态变化：`0x80070005` / `0x800700AA` / `0x8000FFFF`，WER 可见 `msedgewebview2.exe` 以 `msedge_elf.dll` / `0x80000003` 崩溃——子进程继承 Low IL，无法写 Medium IL 的用户数据目录。

- 判定：`icacls target\debug\agent.exe` 显示 `Mandatory Label\Low Mandatory Level` 即命中；把同一字节复制到新目录能起窗口即可确认。
- 提权改标签不可行（需 `SeRelabelPrivilege`，`icacls /setintegritylevel Medium` 报拒绝访问）。
- 修复：删 `target/` 后在**普通终端**（非沙箱）重建，新产物继承 Medium IL。
- 结论：**构建与 WebView2 冒烟都在普通终端执行**；沙箱产物不作验收依据。

## Rig 版本迁移（历史）

- 当前 `rig = "0.46"`。0.37 → 0.45 是破坏性升级：`ToolDyn` / `CompletionClient` / `StreamingChat` / `ToolError` 移除，provider 改为「客户端 → model → `AgentBuilder`」；0.45 → 0.46 的 breaking change 集中在上游 CLI/TUI、plugin/ECS 与 memory API，本项目用到的 `AgentBuilder` / `DynamicTool` / `Message` / extractor 签名未变。详见 `docs/design/2026-10-29-rig-0.45-migration.md`。
- 当前版本的正确用法见 [architecture.md#版本与陷阱](architecture.md#版本与陷阱)。
