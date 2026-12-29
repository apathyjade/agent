# 代码说明：sdk

`crates/sdk`（包名 `agent-sdk`）是本机引擎嵌入 SDK，提供 `Engine`、`EngineOptions`、`ModelRef`、`Project`、`Workspace`、`CreateSessionOptions`、`Session` 与 `TurnHandle` 等类型，封装工作区初始化、会话创建、流式发送、事件订阅与审批/澄清回应；不依赖 `api`、`server` 或 `agent`。

## `crates/sdk/src/lib.rs`

### 默认选项

- `EngineOptions::default()` 使用 `agent_core::paths::Paths::defaults()` 填充 `data_dir`、`config_dir`、`resource_dir`，`binary` 与 `endpoint` 为空，`client_name` 为 `agent-sdk`，`client_version` 取 crate 版本。
- `EngineOptions::with_paths` 覆盖三项目录；`with_binary` / `with_endpoint` 指定 daemon 路径或本地端点；`with_client_name` / `with_client_version` 覆盖握手身份。
- 默认数据/配置目录 helper 在 `agent_client::daemon` 与 `agent_core::paths` 各有一份实现（分层取舍：`client` 只依赖 `protocol`），由 `crates/sdk/tests/defaults.rs` 守卫两者一致。

### 连接方式

- `Engine::connect` 经 `agent_client::Client::connect_pipe` 连接已有 daemon；`Engine::connect_or_spawn` 复用 `agent_client::ensure_daemon`，在缺少 daemon 时拉起并完成握手。
- `Engine::from_client` 允许复用外部已建立的 `Arc<Client>`。
- 事件通过后台泵读取并广播；`subscribe_session` 返回会话事件订阅，重连使用 `EventCursor` 与 `last_seq` 续传。

## `crates/sdk/tests/`

- `engine.rs`：引擎连接、会话与回合的集成测试。
- `defaults.rs`：断言 `agent_client::daemon` 与 `agent_core::paths` 的默认数据目录、配置目录一致。
