# Agent 运行时与客户端分离 · Phase B1（协议 + stdio 往返） Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让 `agent-server` 作为独立进程通过 stdio 跑通 `initialize` + 一次 `session.send_message_stream` 往返，事件以协议帧下发。

**Architecture:** 新增 `crates/api`（`agent-api`）作为 tauri 无关的装配根与命令实现层：`AppState` 从 `desktop` 搬进来，`AppHandle` 换成注入的 `Arc<dyn EventSink>` + `Paths`。`crates/client` 提供传输无关的 `Client`（stdin/stdout 为第一种传输），`crates/server` 提供 `agent-server` 二进制、方法分派与 `EventSink` 实现。`desktop` 在本阶段仍走进程内路径，只是改为调用 `agent-api`。

**Tech Stack:** Rust 2021、tokio、serde/serde_json、clap、`agent-protocol`。

**Spec:** `docs/design/2026-12-03-agent-daemon-split-design.md`（§7 协议、§8.1/8.3/8.6/8.7、§9 步骤 4）

## 对设计文档的两处修订（本计划的前提）

1. **新增 `crates/api`（`agent-api`）。** 设计 §6 的 crate 表没有这一层，但 §8.6 的「在 agent-server 里把方法一个个实现出来」会让 172 个命令（约 330KB）在 `desktop` 与 `server` 之间各存一份，直到步骤 7 才删。改为：装配根 + 命令实现只存在于 `agent-api`，`desktop` 的 `#[tauri::command]` 与 `server` 的 method 分派都是薄包装。依赖方向变为 `api ← {desktop, server}`，红线「除 `desktop` 外不得依赖 tauri」不变。
2. **`AppState` 的路径注入用 `Paths` 结构体**（`data_dir` / `config_dir` / `resource_dir`），而不是只注入 `resource_dir`。否则 `agent-server --data-dir` 只能改库位置，测试仍会读写用户真实 `config.toml`，集成测试无法隔离。

## Global Constraints

- 除 `desktop` 外任何 crate 不得依赖 `tauri` / `tauri-*`；`protocol` 不得依赖任何项目内 crate。
- 所有 crate `publish = false`。
- 协议帧为 NDJSON：一条消息一行，消息内不得含裸换行。
- 方法名 = 现有命令名，`.` 分隔模块（`session.create_session`），params 字段名沿用现有命令参数。
- `StreamChunk` 字段（`content` / `done` / `tool_calls` / `phase` / `is_error`）原样透传，不改名、不丢字段。
- 有回合归属的事件必须带 `turn_id`。
- 同一会话同一时刻只允许一个回合；第二个 `session.send` 返回 `busy` 错误，不排队、不打断。
- 代码注释用简体中文；标识符、日志、错误 Display 文本用英文。
- 每个任务结束时工作树干净，`cargo test --workspace` 全绿。

## Review Focus

- **`desktop` 行为回归**：本阶段 desktop 仍走进程内路径，`AppState` 搬家后任何一处漏改的 `app_handle` 都会让 UI 静默少事件。
- **事件字段完整性**：协议透传 `StreamChunk` 时丢掉 `is_error` 会把工具失败上报成成功（`docs/agents/traps.md` 已记录过同类事故）。
- **测试隔离**：`agent-server` 集成测试若没有独立的 `data_dir` / `config_dir`，会污染用户真实库与配置。
- **stdout 洁净**：`agent-server` 的 stdout 只能有协议帧；任何 `println!` / 依赖的日志输出都会破坏帧流（日志必须走 stderr）。
- **并发**：同一会话第二个 `send` 必须得到 `busy` 而不是并发执行。

---

### Task 1: `crates/api` —— 把装配根搬出 `desktop`

**Files:**
- Create: `crates/api/Cargo.toml`
- Create: `crates/api/src/lib.rs`
- Create: `crates/api/src/state.rs`（由 `crates/desktop/src/app/state.rs` 迁入并改造）
- Create: `crates/api/src/config.rs`（由 `crates/desktop/src/app/config.rs` 迁入）
- Modify: `crates/desktop/src/app/state.rs`（改成 re-export 壳）
- Modify: `crates/desktop/src/app/config.rs`（改成 re-export 壳）
- Modify: `crates/desktop/src/main.rs:211-222`（构造 `Paths` + `EventSink`）
- Modify: `crates/protocol/tests/boundaries.rs:31`（红线 crate 清单加 `api`）
- Test: `crates/protocol/tests/boundaries.rs`

**Interfaces:**
- Produces:
  ```rust
  // agent_api
  pub struct Paths { pub data_dir: PathBuf, pub config_dir: PathBuf, pub resource_dir: PathBuf }
  impl AppState { pub fn new(events: Arc<dyn agent_core::events::EventSink>, paths: Paths) -> agent_core::error::Result<Self> }
  pub struct AppState { pub events: ..., pub paths: Paths, /* 其余字段不变，`app_handle` 删除 */ }
  impl AppConfig { pub fn load_from(config_dir: &Path) -> agent_core::error::Result<Self> }  // `load()` 保留，内部调用 load_from(默认目录)
  ```
- Consumes: `agent_core` / `agent_runtime` / `agent_llm` / `agent_engine` / `agent_features` / `agent_protocol`。

> **执行偏差（已发生）**：删除 `AppState::app_handle` 后，`desktop` 的
> `session.rs` / `execution.rs` / `orchestrate.rs` / `toolchain.rs` 立刻无法编译，
> 而原计划把这些改动放在 Task 5。为保证 Task 1 本身可验证，已把「命令层去
> `AppHandle`」并入 Task 1：新增 `crates/desktop/src/app/ui.rs` 的 `Ui`
> （`events` + `resource_dir` 视图，提供两参数 `emit`），替换上述四个文件里的
> `AppHandle` 参数与 `state.app_handle` 引用。Task 5 剩余内容只剩把这些实现
> 体搬进 `agent-api`。

- [ ] **Step 1: 写失败的结构红线测试**

在 `crates/protocol/tests/boundaries.rs:31` 的数组加入 `"api"`：

```rust
for name in ["protocol", "core", "runtime", "llm", "agent", "features", "api"] {
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo test -p agent-protocol --test boundaries`
Expected: FAIL —— `read_to_string("crates/api/Cargo.toml")` panic（文件不存在）。

- [ ] **Step 3: 建 crate 并把两个文件搬进去**

`crates/api/Cargo.toml`：`name = "agent-api"`，`publish.workspace = true`，依赖 `agent-protocol`、`agent-core`、`agent-runtime`、`agent-llm`、`agent-engine`、`agent-features`，外加 `serde`、`serde_json`、`tokio`（`features = ["full"]`）、`chrono`、`uuid`、`dirs`、`log`、`async-trait`、`thiserror`。**不得出现 `tauri`。**

`crates/api/src/lib.rs`：
```rust
//! tauri 无关的应用装配根与命令实现层。
pub mod config;
pub mod state;
```

迁移时用 `git mv` 保留历史，然后：
- 把 `state.rs` 里所有 `crate::app::config::` 改成 `crate::config::`。
- 删除 `use tauri::AppHandle;`，删除 `AppState::app_handle` 字段。
- `AppState::new(events, paths)`：`Database::new()` → `Database::open_at(paths.data_dir.join("agent.db"))`；`AppConfig::load()` → `AppConfig::load_from(&paths.config_dir)`；`fallback_workspace_dir()` 改为接收 `&Paths`。

- [ ] **Step 4: 给 `core` / `config` 加路径注入**

`crates/core/src/db/repository.rs`：新增 `pub fn open_at(path: PathBuf) -> Result<Self>`（把 `new()` 的建目录 + `init_tables` + `migrate_tables` 抽出来），`new()` 保留为 `Self::open_at(Self::db_path())`；把 `db_path()` 提为 `pub fn default_db_path() -> PathBuf`。
`crates/api/src/config.rs`：`load_from(config_dir: &Path)` 读 `config_dir.join("config.toml")`；`load()` 变成 `load_from(&default_config_dir())`。

- [ ] **Step 5: `desktop` 改成壳**

`crates/desktop/src/app/state.rs` 全文替换为：
```rust
//! 兼容壳：实现已迁至 `agent-api`。
pub use agent_api::state::*;
```
`config.rs` 同理 `pub use agent_api::config::*;`。

`crates/desktop/src/main.rs` `setup()` 内改为：
```rust
let events = crate::app::events::TauriEventSink::shared(app.handle().clone());
let db_file = agent_core::db::repository::default_db_path();   // <data_dir>/agent/agent.db
let paths = agent_api::Paths {
    data_dir: db_file.parent().unwrap().to_path_buf(),          // <data_dir>/agent
    config_dir: agent_api::config::default_config_dir(),
    resource_dir: app.path().resource_dir()?,
};
let state = agent_api::AppState::new(events, paths)?;
```
（`app_handle` 只保留给 `bootstrap`。）

- [ ] **Step 6: 运行验证**

Run: `cargo check --workspace --all-targets`
Expected: 0 error。
Run: `cargo test -p agent-protocol --test boundaries`
Expected: PASS。
Run: `cargo test --workspace --all-targets`
Expected: 全部 `test result: ok`。

- [ ] **Step 7: Commit**

```bash
git add crates/api crates/core crates/desktop crates/protocol Cargo.toml Cargo.lock
git commit -m "refactor: extract tauri-free composition root into agent-api"
```

---

### Task 2: `agent-protocol` —— JSON-RPC 信封与 NDJSON 帧

**Files:**
- Create: `crates/protocol/src/jsonrpc.rs`
- Create: `crates/protocol/src/methods.rs`
- Modify: `crates/protocol/src/lib.rs`
- Test: `crates/protocol/tests/framing.rs`

**Interfaces:**
- Produces:
  ```rust
  pub struct Request { pub id: u64, pub method: String, pub params: Value }
  pub struct RpcError { pub code: i64, pub message: String, pub data: Option<Value> }
  pub enum Message { Request(Request), Response { id: u64, result: Value }, Error { id: u64, error: RpcError }, Event(EventFrame) }
  pub struct EventFrame { pub topic: String, pub seq: u64, pub session_id: Option<String>, pub turn_id: Option<String>, pub payload: Value }
  pub fn encode(msg: &Message) -> String        // 单行，无裸换行
  pub fn decode(line: &str) -> Result<Message, RpcError>
  pub mod codes { PARSE_ERROR: i64 = -32700; INVALID_REQUEST = -32600; METHOD_NOT_FOUND = -32601; INVALID_PARAMS = -32602; INTERNAL = -32603; BUSY = 1001; UNIMPLEMENTED = 1002 }
  pub mod methods { INITIALIZE = "initialize"; SESSION_CREATE = "session.create_session"; SESSION_LIST = "session.list_sessions"; SESSION_SEND = "session.send_message_stream"; SESSION_CANCEL = "session.cancel"; }
  ```

- [ ] **Step 1: 写失败测试 `crates/protocol/tests/framing.rs`**

```rust
use agent_protocol::jsonrpc::{decode, encode, Message, Request};

#[test]
fn request_roundtrips_through_one_line() {
    let msg = Message::Request(Request { id: 7, method: "initialize".into(), params: serde_json::json!({}) });
    let line = encode(&msg);
    assert!(!line.contains('\n'));
    assert_eq!(decode(&line).unwrap(), msg);
}

#[test]
fn event_frame_carries_turn_id() {
    let line = r#"{"jsonrpc":"2.0","method":"event","params":{"topic":"stream_chunk","seq":3,"session_id":"s1","turn_id":"t1","payload":{"content":"hi"}}}"#;
    match decode(line).unwrap() {
        Message::Event(e) => { assert_eq!(e.seq, 3); assert_eq!(e.turn_id.as_deref(), Some("t1")); }
        other => panic!("expected event, got {other:?}"),
    }
}

#[test]
fn unknown_method_on_response_shape_is_rejected() {
    assert_eq!(decode(r#"{"jsonrpc":"2.0","id":1}"#).unwrap_err().code, -32600);
}

#[test]
fn bad_json_is_parse_error() {
    assert_eq!(decode("{not json").unwrap_err().code, -32700);
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo test -p agent-protocol --test framing`
Expected: 编译失败（`jsonrpc` 模块不存在）。

- [ ] **Step 3: 实现**

`Request` / `Response` / `RpcError` / `Message` 用 `#[serde(untagged)]` + 自定义 `Deserialize`（先按有无 `method`/`result`/`error` 判别），`Message` 需实现 `PartialEq`。`encode` 用 `serde_json::to_string`，再断言不含 `\n`（含则替换为 `\\n` 并 `debug_assert!`）。`decode` 把 serde 错误映射成 `RpcError { code: -32700 }`，形状不合法映射成 `-32600`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo test -p agent-protocol --test framing`
Expected: 4 passed。

- [ ] **Step 5: Commit**

```bash
git add crates/protocol
git commit -m "feat(protocol): add jsonrpc envelopes and ndjson framing"
```

---

### Task 3: `crates/client` —— 传输无关的客户端

**Files:**
- Create: `crates/client/Cargo.toml`
- Create: `crates/client/src/lib.rs`
- Create: `crates/client/src/transport.rs`
- Create: `crates/client/src/stdio.rs`
- Create: `crates/client/src/client.rs`
- Test: `crates/client/tests/loopback.rs`

**Interfaces:**
- Produces:
  ```rust
  #[async_trait::async_trait]
  pub trait Transport: Send + 'static {
      async fn send_line(&mut self, line: String) -> std::io::Result<()>;
      async fn recv_line(&mut self) -> std::io::Result<Option<String>>;  // None = EOF
  }

  pub enum ClientError { Rpc(agent_protocol::jsonrpc::RpcError), Io(std::io::Error), Closed }

  pub struct Client { /* 内部：写端 Mutex + 待决请求表 + 事件广播 */ }
  impl Client {
      pub fn spawn<T: Transport>(transport: T) -> Self;
      pub fn spawn_child(mut cmd: tokio::process::Command) -> std::io::Result<Self>;  // stdin/stdout 管道，stderr 继承
      pub async fn request(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, ClientError>;
      pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<agent_protocol::jsonrpc::EventFrame>;
  }
  impl ClientError { pub fn code(&self) -> i64 }
  ```
- Consumes: `agent-protocol`。

> **执行偏差（已发生）**：原计划的单个 `Transport` trait 同时提供
> `send_line` / `recv_line`，但客户端要让读写并发，同一对象无法同时被两个
> 任务可变借用。实际拆成 `TransportRead` / `TransportWrite` 两个 trait，
> `Transport` 只保留 `fn split(self) -> (Read, Write)`；`Client` 内部写任务
> 独占写半边、读任务独占读半边。

- [ ] **Step 1: 写失败测试 `crates/client/tests/loopback.rs`**

用 `tokio::io::duplex` 包一个内存 `Transport`，模拟服务端：收到 `initialize` 回 result，收到 `session.send_message_stream` 先回 result、再推两条 `event`。

```rust
#[tokio::test]
async fn request_response_and_events_are_demultiplexed() {
    let (client_t, server_t) = duplex_transport();
    let client = Client::spawn(client_t);
    let mut events = client.subscribe();
    let v = client.request("initialize", serde_json::json!({})).await.unwrap();
    assert_eq!(v["protocol_version"], 1);
    let v = client.request("session.send_message_stream", serde_json::json!({"session_id":"s1","turn_id":"t1"})).await.unwrap();
    assert_eq!(v["accepted"], true);
    let e1 = events.recv().await.unwrap();
    assert_eq!(e1.turn_id.as_deref(), Some("t1"));
}

#[tokio::test]
async fn error_response_maps_to_rpc_error() {
    // 服务端回 {"error":{"code":1001,"message":"busy"}}
    assert_eq!(client.request("session.send_message_stream", json!({})).await.unwrap_err().code(), 1001);
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo test -p agent-client --test loopback`
Expected: 编译失败（crate 不存在）。

- [ ] **Step 3: 实现**

`Client::spawn` 起一个 reader task：读一行 → `decode` → `Response`/`Error` 按 `id` 唤醒 `oneshot`；`Event` 广播。写端用 `tokio::sync::Mutex<Box<dyn Transport>>`，每条请求分配自增 `id`。reader task 结束（EOF）时所有待决请求回 `ClientError::Closed`。`spawn_child` 用 `tokio::process::Command` 的 `stdin(Stdio::piped())` / `stdout(Stdio::piped())` / `stderr(Stdio::inherit())` 构造一个 `ChildStdioTransport`（`crates/client/src/stdio.rs`），并保留 `Child` 句柄以便 `kill`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo test -p agent-client --test loopback`
Expected: 2 passed。

- [ ] **Step 5: Commit**

```bash
git add crates/client Cargo.toml Cargo.lock
git commit -m "feat(client): add transport-agnostic rpc client"
```

---

### Task 4: `agent-server` 骨架 + `initialize`

**Files:**
- Create: `crates/server/Cargo.toml`
- Create: `crates/server/src/main.rs`
- Create: `crates/server/src/lib.rs`
- Create: `crates/server/src/dispatch.rs`
- Create: `crates/server/src/sink.rs`
- Test: `crates/server/tests/handshake.rs`
- Modify: `crates/protocol/tests/boundaries.rs:31`（数组加 `"client"`, `"server"`）

**Interfaces:**
- Produces:
  ```rust
  // agent_server::dispatch
  pub struct Server { state: Arc<agent_api::AppState>, out: Arc<dyn LineWriter> }
  impl Server { pub async fn handle(&self, msg: Message) -> Option<Message>; }
  // agent_server::sink
  pub struct ProtocolEventSink { /* 每 topic 自增 seq，写 EventFrame 到 LineWriter */ }
  impl agent_core::events::EventSink for ProtocolEventSink { ... }
  ```
- Consumes: `agent-api::AppState::new`、`agent-protocol`。

- [ ] **Step 1: 写失败测试 `crates/server/tests/handshake.rs`**

```rust
#[tokio::test]
async fn initialize_reports_protocol_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = spawn_server(dir.path());          // --stdio --data-dir <dir> --config-dir <dir> --resource-dir <dir>
    let mut client = Client::spawn(child.stdio_transport());
    let v = client.request("initialize", json!({"client_version":"test"})).await.unwrap();
    assert_eq!(v["protocol_version"], 1);
    assert!(v["server_version"].as_str().unwrap().len() > 0);
}

#[tokio::test]
async fn unknown_method_is_method_not_found() {
    // 期望 error.code == -32601
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo test -p agent-server --test handshake`
Expected: 编译失败（crate / 二进制不存在）。

- [ ] **Step 3: 实现 main + 分派**

`main.rs`：clap 参数 `--stdio`（默认）、`--data-dir`、`--config-dir`、`--resource-dir`、`--pipe`（本阶段未实现，出现则 `exit(2)`）。启动顺序：`env_logger::Builder::from_env(..).target(env_logger::Target::Stderr)`（**禁止 stdout**）→ 构造 `ProtocolEventSink`（写 stdout）→ `AppState::new` → 逐行读 stdin → `Server::handle` → 写回 stdout。

`dispatch.rs`：`match method { methods::INITIALIZE => ..., _ => Err(RpcError { code: -32601, .. }) }`；`initialize` 返回 `{"protocol_version": agent_protocol::PROTOCOL_VERSION, "server_version": env!("CARGO_PKG_VERSION")}`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo test -p agent-server --test handshake`
Expected: 2 passed。
Run: `cargo test -p agent-protocol --test boundaries`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/server crates/protocol Cargo.toml Cargo.lock
git commit -m "feat(server): add agent-server binary with stdio transport and initialize"
```

---

### Task 5: `session` 模块去 Tauri 化（仍在 `desktop` 内）

**Files:**
- Modify: `crates/desktop/src/app/commands/session.rs`（全文）
- Modify: `crates/desktop/src/app/commands/execution.rs:67,108`
- Modify: `crates/desktop/src/app/commands/orchestrate.rs:21-37`
- Modify: `crates/desktop/src/app/commands/toolchain.rs:61-71,427-436`

**Interfaces:**
- Produces: `session.rs` 内部函数签名由 `&tauri::AppHandle` 改为 `&AppState`；emit 一律走 `state.events.emit(topic, session_id, turn_id, json)`。
- Consumes: `AppState::events`、`AppState::paths.resource_dir`。

- [ ] **Step 1: 写失败测试**

新增 `crates/desktop/tests/session_tauri_free.rs`：

```rust
#[test]
fn session_module_has_no_tauri_imports() {
    let src = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"), "/src/app/commands/session.rs"
    )).unwrap();
    assert!(!src.contains("tauri::AppHandle"), "session.rs 仍引用 AppHandle");
    assert!(!src.contains(".emit("), "session.rs 仍直接 emit");
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo test -p agent session_module_has_no_tauri_imports`
Expected: FAIL —— 含 `tauri::AppHandle`。
- [ ] **Step 3: 机械替换**

- `use tauri::{Emitter, Manager, State};` → `use tauri::State;`
- 所有 `app_handle: &tauri::AppHandle` 参数删除，函数体内改用已有的 `state`；确实没有 `state` 的函数改成 `state: &AppState` 并在调用点传 `state`。
- `emit_phase` / `emit_content` / `emit_tool` / `emit_done` 改成 `fn emit_*(events: &dyn EventSink, ...)`。
- `app_handle.emit(topic, payload)` → `state.events.emit(topic, session_id, turn_id, serde_json::to_value(payload).unwrap_or_default())`。
- `state.app_handle.path().resource_dir()` → `state.paths.resource_dir.clone()`。
- `execution.rs` / `orchestrate.rs` / `toolchain.rs` 同规则。

- [ ] **Step 4: 运行验证**

Run: `cargo test -p agent session_module_has_no_tauri_imports`
Expected: PASS。
Run: `cargo check --workspace --all-targets`
Expected: 0 error。

- [ ] **Step 5: Commit**

```bash
git add crates/desktop
git commit -m "refactor(desktop): make session commands tauri-free via EventSink"
```

---

### Task 6: `session` 命令迁入 `agent-api`，`desktop` 变薄包装

**Files:**
- Create: `crates/api/src/session.rs`（由 `crates/desktop/src/app/commands/session.rs` 迁入）
- Create: `crates/api/src/commands.rs`（`pub use session::*`，后续按域增长）
- Modify: `crates/desktop/src/app/commands/session.rs`（改为 `#[tauri::command]` 包装）
- Modify: `crates/api/src/lib.rs`、`crates/desktop/src/app/commands/mod.rs`
- Test: `crates/api/tests/session_send.rs`

**Interfaces:**
- Produces:
  ```rust
  // agent_api::session —— 参数顺序与现有 #[tauri::command] 完全一致，只把 State 换成 &AppState
  pub async fn create_session(state: &AppState, title: String, model_id: String,
      system_prompt: Option<String>, persona_id: Option<String>, project_id: Option<String>) -> Result<DbSession>;
  pub async fn list_sessions(state: &AppState) -> Result<Vec<DbSession>>;
  pub async fn send_message_stream(state: &AppState, session_id: String, content: String,
      tools_enabled: Option<bool>, active_persona_id: Option<String>, plan_id: Option<String>,
      turn_id: Option<String>) -> Result<String>;   // 与今天一致：回合结束才返回
  ```
- Consumes: Task 5 的 tauri-free 函数体。

- [ ] **Step 1: 写失败测试 `crates/api/tests/session_send.rs`**

用 `tempfile::tempdir()` 构造 `Paths`，`AppState::new(Arc::new(RecordingSink::default()), paths)`，创建会话后对同一会话并发发两次 `send_message_stream`：

```rust
async fn test_state() -> agent_api::AppState { /* tempdir + Paths + RecordingSink */ }

#[tokio::test]
async fn second_send_on_same_session_is_busy() {
    let state = std::sync::Arc::new(test_state().await);
    let s = agent_api::session::create_session(&state, "t".into(), "test-model".into(), None, None, None)
        .await.unwrap();
    let a = state.clone();
    let first = tokio::spawn(async move {
        agent_api::session::send_message_stream(&a, s.id.clone(), "hi".into(), Some(false), None, None, Some("t1".into())).await
    });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let second = agent_api::session::send_message_stream(&state, s.id.clone(), "again".into(), Some(false), None, None, Some("t2".into())).await;
    assert_eq!(second.unwrap_err().code(), 1001);   // busy
    let _ = first.await;
}
```
（`RecordingSink` 见 `crates/core/src/events.rs:34`。回合在没有可用 provider 时会失败，这不影响 busy 判定：第二个调用必须在回合**开始前**就被拒绝。`AppConfig::load_from` 在 `config.toml` 不存在时返回默认配置，测试目录留空即可。）

- [ ] **Step 2: 运行确认失败**

Run: `cargo test -p agent-api --test session_send`
Expected: 编译失败（`agent_api::session` 不存在）。

- [ ] **Step 3: 搬迁并加 busy 校验**

`git mv` 后把 `pub async fn` 的 `state: State<'_, AppState>` 改成 `state: &AppState`，`app_handle` 参数直接删除。`send_message_stream` 保持今天的语义（阻塞到回合结束再返回文本），在 `turn_logs.begin(...)` **之前**先查 `state.turn_logs.turn_for_session(&session_id)`：已有活跃 turn 则返回 `AppError::busy`（`code = 1001`），不排队、不打断。非流式 `send_message` 同理。

`desktop/src/app/commands/session.rs` 只保留 `#[tauri::command]` 包装：

```rust
#[tauri::command]
pub async fn create_session(state: State<'_, AppState>, title: String, model_id: String,
    system_prompt: Option<String>, persona_id: Option<String>, project_id: Option<String>) -> Result<DbSession> {
    agent_api::session::create_session(&state, title, model_id, system_prompt, persona_id, project_id).await
}
```

- [ ] **Step 4: 运行验证**

Run: `cargo test -p agent-api --test session_send`
Expected: PASS（第二个 send 返回 busy）。
Run: `cargo test --workspace --all-targets`
Expected: 全绿。

- [ ] **Step 5: Commit**

```bash
git add crates/api crates/desktop
git commit -m "refactor: move session commands into agent-api with busy guard"
```

---

### Task 7: 服务端实现 `session.*` 方法 + 事件下发

**Files:**
- Create: `crates/server/src/methods/mod.rs`
- Create: `crates/server/src/methods/session.rs`
- Modify: `crates/server/src/dispatch.rs`
- Test: `crates/server/tests/session_roundtrip.rs`

**Interfaces:**
- Consumes: `agent_api::session::{create_session, list_sessions, send_message_stream}`、`agent_protocol::methods::{SESSION_CREATE, SESSION_LIST, SESSION_SEND}`。
- Produces: `dispatch` 对三个方法的映射；`ProtocolEventSink` 把 `stream_chunk` 写成 `EventFrame { topic, seq, session_id, turn_id, payload }`。

- [ ] **Step 1: 写失败测试 `crates/server/tests/session_roundtrip.rs`**

```rust
#[tokio::test]
async fn send_streams_events_back_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let mut client = spawn_client(dir.path()).await;
    client.request("initialize", json!({})).await.unwrap();
    let s = client.request("session.create_session", json!({
        "title":"t", "model_id":"test-model", "system_prompt":null, "persona_id":null, "project_id":null
    })).await.unwrap();
    let sid = s["id"].as_str().unwrap().to_string();
    let mut events = client.subscribe();
    client.request("session.send_message_stream", json!({
        "session_id": sid, "turn_id": "turn-1", "content": "hello"
    })).await.unwrap();
    let mut got = Vec::new();
    while let Ok(Ok(e)) = tokio::time::timeout(Duration::from_secs(30), events.recv()).await {
        assert_eq!(e.turn_id.as_deref(), Some("turn-1"));
        got.push(e);
        if got.iter().any(|e: &EventFrame| e.payload["done"] == true) { break; }
    }
    assert!(!got.is_empty(), "no events received");
    assert!(got.iter().all(|e| e.seq > 0));
}
```
（该测试需要真实 LLM key；无 key 时用 `#[ignore]` 标注并在有 key 的环境跑，见 Step 4。）

- [ ] **Step 2: 运行确认失败**

Run: `cargo test -p agent-server --test session_roundtrip`
Expected: FAIL —— `session.create_session` 返回 -32601。

- [ ] **Step 3: 实现三个方法**

`methods/session.rs`：`SESSION_CREATE` / `SESSION_LIST` 直接调 `agent_api::session`（`SESSION_CREATE` 的 params 与 `create_session` 参数同名同序）；`SESSION_SEND` 校验 `session_id` / `turn_id` / `content` 必填（缺失返回 `-32602`），`await` 回合并把最终文本作为 result 返回 —— 与今天前端 `invoke('send_message_stream')` 的语义一致。`dispatch` 为每条请求 `tokio::spawn` 一个任务，所以一个阻塞中的回合不会挡住同连接上的其他请求。`AppError` → `RpcError` 映射：busy → 1001，其余 → -32603。

- [ ] **Step 4: 运行验证**

Run: `cargo test -p agent-server --test session_roundtrip -- --ignored`（需 `OPENAI_API_KEY` 或已配置 keychain）
Expected: PASS，收到 `done=true` 事件。
Run: `cargo test -p agent-server`
Expected: 非 ignored 全绿。

- [ ] **Step 5: Commit**

```bash
git add crates/server
git commit -m "feat(server): implement session methods and event streaming"
```

---

### Task 8: 收尾 —— Makefile 任务、红线、文档

**Files:**
- Modify: `Makefile.toml`（新增 `server-build` / `server-test`）
- Modify: `crates/protocol/tests/boundaries.rs`（确认 `api` / `client` / `server` 已在清单）
- Modify: `docs/agents/overview.md`（crate 结构加 `api` / `client` / `server`）
- Modify: `docs/design/2026-12-03-agent-daemon-split-design.md` §6（补 `api` crate 与依赖方向）

- [ ] **Step 1: 加 Makefile 任务**

```toml
[tasks.server-build]
description = "构建 agent-server"
command = "cargo"
args = ["build", "-p", "agent-server"]

[tasks.server-test]
description = "跑 agent-server 集成测试"
command = "cargo"
args = ["test", "-p", "agent-server"]
```

- [ ] **Step 2: 文档同步**

`docs/design/...` §6 crate 表插入 `api` 行（`可依赖 core, runtime, llm, agent, features, protocol`），§6.3 加 `server | api, protocol, client` 与 `desktop | api（迁移期）, protocol, client, tauri`。

- [ ] **Step 3: 全量验证**

Run: `cargo test --workspace --all-targets`
Expected: 全绿。
Run: `cargo make server-build`
Expected: `Finished`。

- [ ] **Step 4: Commit**

```bash
git add Makefile.toml crates docs
git commit -m "chore: wire agent-server into build tasks and update docs"
```

---

## Phase B1 完成判据

1. `agent-server --stdio --data-dir <tmp> --config-dir <tmp> --resource-dir <tmp>` 能独立启动，`initialize` 返回 `protocol_version = 1`。
2. 一次 `session.send_message_stream` 在 stdio 上产生带 `turn_id` 与单调 `seq` 的 `stream_chunk` 事件流，直到 `done = true`。
3. 同一会话第二个 `send` 返回 `busy`（1001）。
4. `desktop` 行为与 Phase A 结束时完全一致（仍走进程内路径），`cargo make tauri-dev` 正常。
5. 红线测试覆盖 `api` / `client` / `server`：除 `desktop` 外无 `tauri` 依赖。

## 不在本阶段范围

- 命名管道传输、单例选举、`since_seq` 补发、`initialize` 版本不匹配处理（B2）
- `desktop` 的 `rpc` 代理、事件泵、前端 `api/*.ts` 切换、`AgentMode` 翻成 `Remote`（B3）
- 其余 160+ 命令的服务端实现（B3，按域增量）

---

## 执行记录（2026-12-03）

| 任务 | 状态 | commit |
|---|---|---|
| 1 `agent-api` 装配根 | 完成（并入原 Task 5 的命令层去 Tauri 化） | `4f9f735` |
| 2 protocol JSON-RPC + NDJSON | 完成 | `966fbd9` |
| 3 client 传输抽象 | 完成（`Transport` 拆为 `TransportRead` / `TransportWrite`） | `228ab06` |
| 4 server 骨架 + `initialize` | 完成 | `a3765c9` |
| 5 命令层去 Tauri 化 | 已并入 Task 1 | — |
| 6 session 命令迁入 `api` + busy 守卫 | 完成 | `89fff21` |
| 7 server `session.*` + 事件下发 | 完成（流式用例 `#[ignore]`，需模型凭据） | `a47ca81` |
| 8 Makefile / 红线 / 文档 | 完成 | 见本次提交 |

验证：`cargo test --workspace --all-targets` 全绿（0 failed）；新增
`agent-api` busy 测试与 `agent-server` 握手/会话往返测试均通过。
