# 本机引擎嵌入模式设计

> 日期：2026-12-29
> 状态：草案
> 关联 PRD：`docs/prd/local-engine-embedding.md`，执行计划：`docs/plans/2026-12-29-local-engine-embedding.md`

## 1. 边界与结论

- 场景：单机、单用户、本机第三方应用/插件把 `agent-server` 当引擎调用，可以没有 UI。
- 传输：继续使用现有本地 IPC（Windows 命名管道 / Unix 域套接字）+ NDJSON JSON-RPC 2.0；**不引入 HTTP / WebSocket**。
- 服务模型：常驻 daemon 是 SQLite / 配置 / MCP 的唯一所有者；所有客户端（桌面端、引擎 SDK、CLI）都只能通过本地 IPC 调它。
- 总体分层：

```
第三方应用 / 插件 / 桌面端
        │
        ▼
agent-sdk（新）          工作区与会话便捷 API、事件订阅过滤、审批/澄清处理
        │
        ▼
agent-client             传输（pipe/stdio）、JSON-RPC 连接、ensure-daemon 生命周期、EventCursor
        │
        ▼
agent-protocol           帧、方法名、事件 topic、错误码、核心参数类型、initialize
        │
        ▼
agent-server（常驻 daemon）→ agent-api 业务实现
```

依赖方向新增：`sdk → client / protocol / core`。`client` 仍只依赖 `protocol`（加外部 crate 如 `libc` 用于 Unix 终止旧 daemon），不引入与 `api` 的反向依赖。

## 2. 决策一：审批与用户确认无限等待

### 2.1 语义

- 所有工具审批（含 `shell` 与非 shell）与所有澄清/用户确认（`clarification` / `ask_user`）**不设超时**，一直等待。
- 等待只占用当前会话（`TurnLogBook` 保持活跃回合，同会话二次发送得到 `BUSY`），不阻塞其他会话与同一连接上的其他 RPC。
- 退出路径仅四种：
  1. 客户端回应：`tool.respond_tool_approval` / `clarification.respond`；
  2. `session.cancel`：立即以拒绝 / `cancelled` 结束对应等待；
  3. 发起连接断开：server 读侧 EOF abort 该连接派发的请求任务，等待 future 被丢弃，pending 清理；
  4. daemon 退出。
- 不提供任何自动超时兜底；无人值守调用方必须自行回应、取消或保持连接。

### 2.2 实现要点

- `crates/agent/src/tools/approval.rs`：删除 `APPROVAL_TIMEOUT_SECS` 与 `tokio::time::timeout` 分支，所有工具统一 `rx.await`；`pending` 值从 `oneshot::Sender<bool>` 升级为 `{ sender, session_id }`；新增 `cancel_session(session_id) -> usize` 解析所有匹配等待为 `false`；注册 `PendingGuard`，在 future 被 drop 时移除条目（对齐 `ClarificationBroker` 的 `PendingGuard`）。
- `crates/agent/src/clarify.rs`：保持无超时等待；已有的 `cancel_turn(session_id)` 继续使用。
- `crates/api/src/session/turn.rs::cancel_session`：在设置取消令牌后调用 `state.approval.cancel_session(session_id)` 与 `state.clarification.cancel_turn(session_id)`，再等待回合退出；已有的 500ms 强制收尾兜底保留但正常情况下不再触发。
- 事件形状不变：`tool_approval_request`、`clarification_request` 等继续经 `EventSink` 广播，`session_id` 字段用于客户端过滤。
- 协议文档明确写下「无限等待 + 四种退出路径」，避免调用方误以为有默认超时。

### 2.3 测试

- 单元测试（不真等 120 秒）：`ToolApprovalService` 在 `tokio::time::pause/advance` 超过原 120 秒后仍 pending；`cancel_session` 立即返回拒绝并清空 pending；丢弃 future 后 `pending` 为空。
- 集成/生命周期测试：`clarification.get_pending` 在取消后为空；`session.cancel` 同时唤醒审批与澄清；两个会话并存时一个等待审批不影响另一个完成回合。

## 3. 决策二：daemon 生命周期下沉与单写者保护

### 3.1 下沉内容

从 `crates/desktop/src/app/remote.rs` 迁移到 `crates/client`（新模块，例如 `daemon.rs`）：

- `ensure_daemon(options, client_version)`：连接本地端点 → `initialize` 握手 → 版本兼容则返回连接；连接失败则定位并拉起 daemon 后按固定间隔重试；协议不兼容时 `busy` 报错不杀、空闲则终止旧 pid 并重新拉起（最多 3 轮）。
- `EventCursor`（seq 去重、缺口告警）同步下沉，供 SDK 与桌面端共用。
- 二进制定位（`server_binary`）与进程拉起：日志追加到 `<data_dir>/agent-server.log`，Windows 使用 `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`，stdin 置空。
- 终止旧 daemon：Windows `taskkill /PID <pid> /F`，Unix `libc::kill(pid, SIGTERM)`（沿用桌面端现有实现）。

### 3.2 参数与路径

- `crates/client` 不依赖 `api`/`core`。定义显式启动参数：
  - `DaemonLaunch { binary: PathBuf, data_root: PathBuf, config_root: PathBuf, resource_dir: PathBuf }`
  - 变量名为 root 语义：传给 `agent-server --data-dir/--config-dir/--resource-dir`，server 仍按现有规则在 root 下拼 `agent`（与 `resolve_paths` 保持一致）。
- 桌面端把现有 `Paths` 换算为 `DaemonLaunch` 后调用 `ensure_daemon`，`remote.rs` 只保留 Tauri 相关的 `RemoteState` 包装与事件泵。
- 默认路径解析（`data_dir = dirs::data_dir()/agent`、`config_dir` 等同现有规则）迁到 `agent-sdk` 内部实现或提取到 `agent-core::paths`，避免 client 依赖 api；实现时选定后者（core 为叶层，可被 sdk 使用，api 复用同一函数）。
- 二进制定位顺序：显式 `binary` 选项 > 环境变量 `AGENT_SERVER_BIN` > 当前可执行文件同目录的 `agent-server(.exe)` > `PATH` 查找；全部失败返回带可执行路径提示的错误。

### 3.3 stdio 与单写者

- `--stdio` 保留给测试与单进程调试；启动时先探测默认本地端点是否已有 daemon 在服务，若有则直接以退出码 3 退出并提示改用本地 IPC。文档注明 stdio 会打开自己的数据库，禁止作为第三方引擎入口。
- 引擎 SDK 只提供本地 IPC 的 `connect_or_spawn`，不暴露 stdio 入口。
- 桌面端原有行为（启动时连接/拉起、版本握手）保持不变，只是实现位置变化。

### 3.4 测试

- `client` 测试：在临时数据目录用真实 `agent-server --pipe` 验证连接、自动拉起、重试、握手、版本不兼容时 `busy` 不杀/空闲重启（可注入假的 `initialize` 结果或测试二进制参数）。
- 二进制定位顺序单测（显式选项 / 环境变量 / 同目录 / 失败提示）。
- `server` 测试：已有 daemon 占端点时 `--stdio` 启动被拒绝；无 daemon 时既有 stdio 测试全部通过。
- `desktop` 现有行为测试与 `cargo make ci`。

## 4. 决策三：工作区/会话便捷调用与稳定错误

### 4.1 SDK 便捷流程

`session.create_session` 保持现有协议签名不变（仍要求 `project_id` 且工作区为有提交的 git 仓库），便捷流程在 SDK 层组合：

- `open_workspace(path, { init_git })`：
  1. `project.list_projects` 中按路径匹配（规范化路径）复用已有 project；
  2. 不存在则 `project.create_project(name = 目录名, path)`；
  3. 未初始化 git 且 `init_git = true` 时调用 `project.git_init`（该 RPC 已有初始提交 `chore: initial commit`）；未开启则返回 `WorkspaceNotReady` 提示；
  4. 返回 project id 与 path。
- `create_session(project, { title, model_id?, provider?, ... })`：
  - `model_id` 省略时先取 `model.get_default_model`，仍为空返回 `ModelNotConfigured`；
  - 调用 `session.create_session` 并保留返回的会话结构。
- `send_message_stream` 返回流式句柄：订阅当前 `session_id` 的 `stream_chunk` 等事件，最终 `turn` 完成时解析 RPC 结果；提供 `cancel()`、`respond_approval(id, allow)`、`respond_clarification(id, outcome)` 便捷方法。
- 工作区/会话绑定失败不自动重试创建，错误透传稳定错误码。

### 4.2 错误码

在 `agent-protocol` 新增并写入文档：

- `BUSY = 1001`（已有）：会话正在运行回合；
- `UNIMPLEMENTED = 1002`（已有）；
- `NOT_FOUND = 1003`（新）：项目/会话等不存在；
- `WORKSPACE_NOT_READY = 1004`（新）：工作区未初始化 git 或无提交等；
- `MODEL_NOT_CONFIGURED = 1005`（新）：未指定且无默认模型/提供商。
- 参数缺失/类型错误继续使用 JSON-RPC `INVALID_PARAMS (-32602)`。

`crates/server/src/methods/params.rs` 的错误映射按 `AppError` 变体映射到上述码，而不是一律 `INTERNAL`；现有其他错误仍走 `INTERNAL`。桌面端现有错误信息展示不受影响（仍显示 message）。

## 5. 决策四：协议契约与类型化

- 新增长期文档 `docs/specs/daemon-protocol.md`（并链接到 `docs/architecture.md`）：
  - 传输端点命名与同用户信任边界；帧格式（NDJSON、三种消息）；
  - `initialize`（`client_version`、`since_seq`、返回 `protocol_version` / `server_version` / `busy` / `last_seq` / `pid`）与版本不兼容处理；
  - 错误码表；
  - 核心方法目录（param / result 字段）覆盖引擎所需：`project.*`、`session.*`、`model.get_default_model`、`tool.list_tools`、`tool.respond_tool_approval`、`clarification.*`、`shell.*`；其余方法链接到 `crates/server/src/methods/` 或附录列全；
  - 事件目录与字段（`stream_chunk`、`tool_approval_request`、`clarification_request`、`session_log`、`session_log_done`、`subagent_report`、`shell_process_changed`、`branch_merged` 等），`seq` 单调递增、`turn_id`、`session_id`、`since_seq` 补发与淘汰缺口；
  - 并发与生命周期：同会话单回合 `busy`、审批/澄清无限等待的四种退出路径、取消语义、读侧 EOF 中止任务、慢客户端 outbox。
- `agent-protocol` 补充：
  - 全部事件 topic 常量（至少覆盖引擎相关）；
  - 引擎核心 RPC 的参数结构体（`serde` 可序列化/反序列化，字段名与现有 wire 一致）与错误码常量；
  - 核心参数在 `crates/server` 对应方法中改用结构体解析（逐步替换 `required_str` 手解，不改 wire 形态）；
  - `ToolApprovalRequest` 事件负载类型从 `agent` crate 移到 `core`（`agent` 与 SDK 共用），`ClarificationRequestEvent` 已在 `core`；`StreamChunk` 保持在 `core`，由 SDK 反序列化事件 payload。
- 不在本阶段强行替换全部 ~180 个方法的参数解析，只覆盖引擎路径；其余以后增量迁移。

## 6. 决策五：本机引擎 SDK

- 新增 `crates/sdk`，包名 `agent-sdk`，仅依赖 `agent-client`、`agent-protocol`、`agent-core` 与常规外部 crate（`serde_json`、`tokio`、`thiserror`、`log`）。
- 公开 API（Rust）：
  - `Engine::connect(EngineOptions)` / `Engine::connect_or_spawn()`：默认路径 + 默认端点 + `ensure_daemon`；`EngineOptions` 支持显式 data/config/resource 路径、二进制路径、客户端名称/版本。
  - 类型化调用：`open_workspace`、`create_session`、`send_message_stream`（返回 `TurnHandle`）、`cancel_session`、`respond_tool_approval`、`respond_clarification`、`get_pending_clarifications`、`default_model`、`list_models` 等核心能力；其余方法走 `request_value(method, params)` 逃生口。
  - 事件：`Engine::subscribe_session(session_id) -> EventStream`，在 client 广播上按 `session_id` 过滤；引擎内部维护 `EventCursor`，重连/重新 `initialize(since_seq)` 时补发并去重。
  - `TurnHandle`：提供最终文本结果、取消、回应审批/澄清；默认不自动回应，符合「无限等待、由调用方决定」。
- 不实现跨进程的自动重连保活（连接断开即回合结束是现有协议语义）；SDK 提供显式 `reconnect()` 用 `since_seq` 恢复后续事件。
- 其他语言：以 `docs/specs/daemon-protocol.md` 为准，按需自实现 NDJSON 客户端，不生成代码。

## 7. 后续可选（本次不做）

- `initialize` 增加 `client_name`，事件/审批按发起方连接路由（单用户下只是行为可预期性增强）。
- 桌面端遗留 CLI 子命令改为走 RPC，回收最后一个直连数据库的路径。
- 其他语言 SDK、Web UI 打包与 HTTP/WS 传输（如有浏览器直连需求另行设计）。

## 8. 风险

- `session.cancel` 唤醒后，工具循环/harness 对拒绝结果的路径需回归（尤其 shell 与非 shell 统一后）。
- 连接断开 abort 任务会丢弃正在等待的回合——需在协议文档中写明；调用方保持连接即可无限等待。
- 新 crate 与 `core::paths` 搬迁会影响 `desktop`/`api` 路径引用，需用编译与现有测试兜底。
- 协议文档与实现可能漂移：核心参数类型化 + server 单测尽可能让编译期约束 wire 形态。
