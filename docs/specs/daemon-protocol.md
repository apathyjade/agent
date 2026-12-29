# 本机 daemon 协议规范

> 面向第三方应用/插件（本机引擎嵌入模式）与桌面端的对外契约。实现位于 `crates/protocol`、`crates/server`、`crates/client`；设计见 `docs/design/2026-12-29-local-engine-embedding-design.md`。

## 1. 边界与传输

- 单机、单用户、本机进程间通信；不做远程访问、鉴权、多用户隔离。
- 唯一外部入口是常驻 `agent-server` 的本地 IPC 端点（`--pipe <NAME>`）：
  - Windows：`\\.\pipe\agent-<slug>`；
  - Unix：`$XDG_RUNTIME_DIR/agent-<slug>.sock`（未设置时 `temp_dir()/agent-<slug>.sock`，权限 `0600`）。
  - `<slug>` 由用户名转小写、非字母数字折叠为 `-`，空用户名回落 `default`。
- 同用户可访问该端点的进程即被信任，拥有引擎全部能力（包含工具执行）。
- `--stdio` 仅用于测试与单进程调试，不是外部入口；启动时若默认本地端点已有 daemon 在服务，以退出码 3 退出。stdio 会打开自己的数据库，禁止与常驻 daemon 同时写同一数据目录。
- 帧格式：UTF-8 NDJSON，每行一个 JSON-RPC 2.0 对象，单行内不得含换行。
  - 请求：`{"jsonrpc":"2.0","id":<u64>,"method":"<name>","params":{...}}`
  - 响应：`{"jsonrpc":"2.0","id":<u64>,"result":<value>}`
  - 错误：`{"jsonrpc":"2.0","id":<u64>,"error":{"code":<i64>,"message":"...","data"?:<value>}}`
  - 事件：`{"jsonrpc":"2.0","method":"event","params":{"topic":"<topic>","seq":<u64>,"session_id"?:"...","turn_id"?:"...","payload":<value>}}`

## 2. 握手：`initialize`

请求参数（`agent_protocol::initialize::InitializeParams`）：

| 字段 | 类型 | 说明 |
|---|---|---|
| `client_version` | string | 客户端版本 |
| `since_seq` | u64? | 可选；请求补发 `seq > since_seq` 的事件 |

响应（`InitializeResult`）：

| 字段 | 类型 | 说明 |
|---|---|---|
| `protocol_version` | u32 | 当前为 `1`（`agent_protocol::PROTOCOL_VERSION`） |
| `server_version` | string | daemon 版本 |
| `busy` | bool | 是否有活跃回合 |
| `last_seq` | u64 | daemon 当前最后事件序号 |
| `pid` | u32 | daemon 进程号（用于协议不兼容时重启） |

版本不兼容处理（由 `agent_client::ensure_daemon` 实现）：`protocol_version != 1` 时，`busy == true` 直接报错不杀 daemon；`busy == false` 且 `pid > 0` 时终止旧 pid、等待端点关闭、重新拉起并再次握手，最多 3 轮；`pid == 0` 报错要求手动重启。

## 3. 错误码

| 名称 | 码值 | 含义 |
|---|---|---|
| `PARSE_ERROR` | -32700 | 非法 JSON |
| `INVALID_REQUEST` | -32600 | 帧结构错误 |
| `METHOD_NOT_FOUND` | -32601 | 方法不存在 |
| `INVALID_PARAMS` | -32602 | 参数缺失/类型错误 |
| `INTERNAL` | -32603 | 其他内部错误 |
| `BUSY` | 1001 | 会话已有活跃回合，或 daemon 协议不兼容且忙碌 |
| `UNIMPLEMENTED` | 1002 | 方法未实现 |
| `NOT_FOUND` | 1003 | 项目/会话等对象不存在 |
| `WORKSPACE_NOT_READY` | 1004 | 工作区未初始化 git、无提交或无法解析分支 |
| `MODEL_NOT_CONFIGURED` | 1005 | 未指定且无默认模型/提供商 |

服务端 `AppError` 到错误码映射集中在 `crates/server/src/methods/params.rs::internal`；`AppError::code()` 保持同一组码值。

## 4. 方法目录（引擎核心）

参数结构体在 `agent_protocol::params`，与现有 wire 字段完全一致（不新增/不改名字段）。完整方法名常量见 `crates/protocol/src/methods.rs`；未列出的方法仍可用 `request_value` 逃生口按源码调用。

| 方法 | 参数 | 结果 |
|---|---|---|
| `project.list_projects` | `{}` | `Project[]`（含 `id`、`name`、`path`） |
| `project.create_project` | `{name, path}` | `Project` |
| `project.git_init` | `{project_id}` | `GitStatusInfo`（含初始提交） |
| `session.create_session` | `{title, model_id, provider?, system_prompt?, persona_id?, project_id}` | 会话对象（含 `id`）；要求 project 存在且工作区为有提交的 git 仓库，否则 `WORKSPACE_NOT_READY` |
| `session.list_sessions` | `{include_archived?, project_id?}` | 会话列表 |
| `session.get_session` | `{id}` | 会话对象 |
| `session.delete_session` | `{id, force?}` | `null` |
| `session.send_message_stream` | `{session_id, content, tools_enabled?, active_persona_id?, turn_id?}` | 最终文本（字符串）；过程经事件流式返回 |
| `session.cancel` | `{id}` 或 `{session_id}` | `null`；唤醒并拒绝/取消当前等待中的审批与澄清 |
| `session.get_messages` | `{session_id}` | 消息列表 |
| `model.get_default_model` | `{}` | `ModelRef | null`（含 `provider`、`model_id`） |
| `model.get_models` | `{}` | 模型列表 |
| `tool.list_tools` | `{}` | 工具目录 |
| `tool.respond_tool_approval` | `{id, approved}` | `null` |
| `clarification.list_pending` | `{session_id}` | 当前会话待回应的澄清请求数组 |
| `clarification.get_pending` | `{session_id}` | 待回应请求或 `null` |
| `clarification.respond` | `{id, outcome}` | `null`；`outcome` 为 `{"kind":"answered","answers":[...]}`、`{"kind":"skipped"}` 或 `{"kind":"cancelled"}` |
| `shell.list_processes` | `{}` | 托管 shell 进程列表 |
| `shell.kill_process` | `{id}` | `{killed: bool}` |

## 5. 事件

事件 topic 常量见 `agent_protocol::events`（并含 `SHELL_PROCESS_CHANGED`、`BRANCH_MERGED`）。引擎相关核心事件：

| topic | payload | 说明 |
|---|---|---|
| `stream_chunk` | `{content, done, tool_calls?, phase?, session_id?}` | 流式文本/阶段/工具调用进度；`done` 标记回合流结束 |
| `tool_approval_request` | `{id, tool_name, arguments, reason, session_id?}` | 工具审批请求（`agent_core::approval::ToolApprovalRequest`） |
| `clarification_request` | `{id, session_id?, title?, questions[]}` | 用户澄清/确认请求 |
| `session_log` | 日志条目 | 回合日志增量 |
| `session_log_done` | 日志条目 | 回合日志结束 |
| `subagent_report` | 子代理报告 | 父会话事件 |
| `execution_log` | 执行日志条目 | 任务/harness 执行步骤 |
| `llm_trace` | LLM 追踪 | 调试用 |
| `task_state_updated` / `task_mode_chosen` | 任务状态 | 任务模式 |
| `debug_messages` | 消息数组 | 调试上下文 |
| `prompt_catalog_updated` | `{}` | 提示词目录变化 |

事件语义：

- `seq` 由 daemon 单调递增分配；`session_id`/`turn_id` 存在时随帧携带。
- 事件同时进入有界历史缓存（默认容量见 `crates/server/src/sink.rs::HISTORY_CAPACITY`）；客户端以 `initialize(since_seq)` 重连补发，客户端用 `EventCursor` 丢弃 `seq <= last_seq` 的重复事件，缺口记录告警。
- 慢客户端由有界 outbox 保护，可能丢帧并触发缺口日志/重连补发；广播按 topic 发送给所有连接，不做按连接路由。

## 6. 并发、等待与生命周期

- **同会话单回合**：同一 `session_id` 已有活跃回合时，再次 `send_message_stream` 返回 `BUSY`（1001）；不同会话可并发。
- **无限等待**：所有工具审批与用户澄清/确认不设超时，一直等待直到：
  1. 客户端回应（`tool.respond_tool_approval` / `clarification.respond`）；
  2. 调用 `session.cancel`（审批解析为拒绝，澄清解析为 `cancelled`，pending 清空）；
  3. 发起回合的连接断开（服务端读侧 EOF 中止该连接派生的请求任务，等待 future 被丢弃并清理 pending）；
  4. daemon 退出。
  等待只占用当前会话，不阻塞其他会话或同一连接上的其他 RPC；无人值守调用方必须自行回应、取消或保持连接。
- **取消**：`session.cancel` 设置取消令牌、唤醒审批/澄清，等待回合退出；超过约 500ms 未退出则强制收尾并记录警告。
- **连接断开**：读侧 EOF 时中止该连接派发的全部请求任务；事件流订阅随之关闭。保持连接是回合持续的前提，`agent-client` 不做自动重连保活，调用方可在重连后以 `since_seq` 补发后续事件。
- **单写者**：只有常驻 daemon 打开 SQLite/配置/MCP；所有客户端经本地 IPC 调用。

## 7. Rust SDK 用法

第三方 Rust 应用使用 `agent-sdk`（`crates/sdk`）：

```rust
let engine = agent_sdk::Engine::connect_or_spawn(Default::default()).await?;
let workspace = engine.open_workspace(path, true).await?;
let session = engine.create_session(&workspace, Default::default()).await?;
let turn = engine.send_message_stream(session.id.as_str(), "你好").await?;
let reply = turn.wait().await?;
```

SDK 默认不自动回应审批/澄清、不设超时；调用方通过 `TurnHandle` 或 `Engine` 的 `respond_tool_approval` / `respond_clarification` / `cancel_session` 控制。其他语言可直接按本规范实现 NDJSON 客户端。
