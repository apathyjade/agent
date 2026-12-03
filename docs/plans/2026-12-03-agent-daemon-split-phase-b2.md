# Phase B2 实施计划：命名管道 + 单例 + 重连补发 + 版本握手

> **For agentic workers:** REQUIRED SUB-SKILL: 使用 `executing-plans`（本项目选内联执行）逐任务实现。步骤用 `- [ ]` 跟踪。
> 设计依据：`docs/design/2026-12-03-agent-daemon-split-design.md` §5/§8.5/§9 步骤 5。

**Goal:** 让 `agent-server` 通过 Windows 命名管道常驻，支持多客户端、单例、`since_seq` 重连补发与版本握手。

**Architecture:** 协议不变（NDJSON + JSON-RPC）；新增第二种传输后端（命名管道），服务端由「一个 stdout」升级为「每连接一个 writer + 广播事件 + 环形事件历史」。stdio 保留为测试/嵌入后端。

**Tech Stack:** Rust 2021 / tokio 1（`net::windows::named_pipe`）/ serde / 现有 `agent-protocol`、`agent-client`、`agent-server`。

**Spec:** `docs/design/2026-12-03-agent-daemon-split-design.md`

## Global Constraints

- Windows 专属：管道实现用 `#[cfg(windows)]`；非 Windows 上 `--pipe` 与 `connect_pipe` 返回明确错误，不 panic、不阻止编译。
- 管道名：`\\.\pipe\agent-<user>`，`<user>` 取 `USERNAME`，小写，非 `[a-z0-9]` 折叠为 `-`。
- 事件 `seq` 全局单调递增，从 1 开始；环形缓冲 **2000** 条。
- 除 `desktop` 外任何 crate 不得依赖 tauri（`crates/protocol/tests/boundaries.rs`）。
- 方法名沿用 `agent_protocol::methods` 常量；字段名不得改（尤其 `StreamChunk` 的 `is_error`）。
- 中文注释；标识符/日志/错误文本英文。
- 每个任务：先失败测试 → 最小实现 → 通过 → 提交。

## Review Focus

1. 两个进程同时启动抢同一管道名 → 只有一个存活，另一个以退出码 3 结束，且不删对方的库。
2. 客户端带 `since_seq` 重连，而该序号已被环形缓冲淘汰 → 响应里的 `last_seq` 让客户端能察觉缺口，不静默丢事件。
3. 客户端崩溃/拔掉后继续 emit → 事件泵不 panic、不阻塞，断开的连接被移出广播表。
4. 非 Windows 上构建或运行 `--pipe` → 明确错误信息与非零退出码，编译不失败。
5. 同一连接并发多请求 → 响应按 id 配对，事件与响应不互相串行阻塞。

---

### Task 1: 协议层——initialize 参数/结果与管道名规则

**Files:**
- Create: `crates/protocol/src/initialize.rs`
- Modify: `crates/protocol/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub struct InitializeParams { pub client_version: String, pub since_seq: Option<u64> }`（`serde(default)`，全部字段可缺省）
  - `pub struct InitializeResult { pub protocol_version: u64, pub server_version: String, pub busy: bool, pub last_seq: u64 }`
  - `impl InitializeResult { pub fn is_compatible(&self) -> bool }`
  - `pub fn pipe_name_for(user: &str) -> String`、`pub fn default_pipe_name() -> String`
- Consumes: `agent_protocol::PROTOCOL_VERSION`（已存在）。

- [ ] **Step 1: 写失败测试**（`#[cfg(test)] mod tests` 于同文件）

```rust
#[test]
fn params_default_to_no_replay() {
    let p: InitializeParams = serde_json::from_value(json!({})).unwrap();
    assert_eq!(p.client_version, "");
    assert_eq!(p.since_seq, None);
}

#[test]
fn pipe_name_is_sanitized() {
    assert_eq!(pipe_name_for("Alice Smith"), r"\\.\pipe\agent-alice-smith");
    assert_eq!(pipe_name_for(""), r"\\.\pipe\agent-default");
}

#[test]
fn compatibility_checks_protocol_version() {
    let mut r = InitializeResult { protocol_version: PROTOCOL_VERSION, server_version: "x".into(), busy: false, last_seq: 0 };
    assert!(r.is_compatible());
    r.protocol_version += 1;
    assert!(!r.is_compatible());
}
```

- [ ] **Step 2: 运行确认失败**：`cargo test -p agent-protocol initialize` → 编译失败（类型未定义）。

- [ ] **Step 3: 实现**：`initialize.rs` 用 `serde::{Deserialize, Serialize}`；`pipe_name_for` 过滤 `is_ascii_alphanumeric`，空结果回落 `default`；`default_pipe_name()` 读 `USERNAME`，缺失用 `default`。`lib.rs` 加 `pub mod initialize;`。

- [ ] **Step 4: 验证**：`cargo test -p agent-protocol initialize` → 3 passed；`cargo test -p agent-protocol --test boundaries` → 2 passed。

- [ ] **Step 5: 提交**：`git add crates/protocol && git commit -m "feat(protocol): add initialize params and pipe naming"`

---

### Task 2: 事件历史与多连接扇出

**Files:**
- Modify: `crates/server/src/sink.rs`（新增 `BroadcastWriter`、`ChannelWriter`、`ProtocolEventSink::since/last_seq`；`ProtocolEventSink::new` 增容量参数）
- Modify: `crates/server/src/main.rs`（适配 `ProtocolEventSink::new(out, HISTORY_CAPACITY)`）

**Interfaces:**
- Produces:
  - `pub const HISTORY_CAPACITY: usize = 2000;`
  - `pub struct BroadcastWriter`：`impl BroadcastWriter { pub fn new() -> Arc<Self>; pub fn add(self: &Arc<Self>) -> (u64, Arc<dyn LineWriter>); pub fn add_writer(self: &Arc<Self>, writer: Arc<dyn LineWriter>) -> u64; pub fn remove(&self, id: u64); pub fn len(&self) -> usize }`，自身实现 `LineWriter`（向所有订阅者各写一份）
  - `pub struct ChannelWriter`：`pub fn new() -> (Arc<ChannelWriter>, tokio::sync::mpsc::UnboundedReceiver<String>)`，实现 `LineWriter`（`send` 不阻塞）
  - `impl ProtocolEventSink { pub fn new(out: Arc<dyn LineWriter>, capacity: usize) -> Self; pub fn since(&self, seq: u64) -> Vec<EventFrame>; pub fn last_seq(&self) -> u64 }`
- Consumes: `agent_protocol::jsonrpc::EventFrame`、现有 `LineWriter` trait。

- [ ] **Step 1: 写失败测试**（`sink.rs` 的 `#[cfg(test)]`，用内存 writer 收集行）

```rust
#[test]
fn since_returns_only_newer_frames() {
    let out = MemoryWriter::default();
    let sink = ProtocolEventSink::new(out.clone(), 10);
    for i in 1..=3 { sink.emit("t", None, None, json!({ "i": i })); }
    let frames = sink.since(1);
    assert_eq!(frames.iter().map(|f| f.seq).collect::<Vec<_>>(), vec![2, 3]);
    assert_eq!(sink.last_seq(), 3);
}

#[test]
fn history_evicts_oldest_beyond_capacity() {
    let sink = ProtocolEventSink::new(MemoryWriter::default(), 2);
    for i in 1..=4 { sink.emit("t", None, None, json!({ "i": i })); }
    assert_eq!(sink.since(0).iter().map(|f| f.seq).collect::<Vec<_>>(), vec![3, 4]);
}

#[test]
fn broadcast_reaches_every_subscriber_and_survives_removal() {
    let hub = BroadcastWriter::new();
    let (id_a, a) = hub.add();
    let (_id_b, b) = hub.add();
    hub.write_line("x".into());
    assert_eq!(a.lines(), vec!["x"]);
    assert_eq!(b.lines(), vec!["x"]);
    hub.remove(id_a);
    hub.write_line("y".into());
    assert_eq!(a.lines(), vec!["x"]);
    assert_eq!(b.lines(), vec!["x", "y"]);
    assert_eq!(hub.len(), 1);
}
```

（`MemoryWriter` 是测试内 `Arc<Mutex<Vec<String>>>` 的 `LineWriter` 实现。）

- [ ] **Step 2: 运行确认失败**：`cargo test -p agent-server sink` → 编译失败。

- [ ] **Step 3: 实现**：`ProtocolEventSink` 增加 `history: Mutex<VecDeque<EventFrame>>` 与 `capacity`；`emit` 里 `seq = fetch_add + 1` 后 push 并裁剪；`since` 过滤 `seq > n` 克隆返回；`last_seq` 读原子。`BroadcastWriter` 用 `Mutex<Vec<(u64, Arc<dyn LineWriter>)>>` + `AtomicU64` 发号。

- [ ] **Step 4: 验证**：`cargo test -p agent-server` → 新增 3 个单测 + 既有 4 个集成测试全绿。

- [ ] **Step 5: 提交**：`git add crates/server && git commit -m "feat(server): add event history and multi-connection fanout"`

---

### Task 3: Server 返回 Outcome + initialize 结果 + 补发

**Files:**
- Modify: `crates/server/src/dispatch.rs`
- Create: `crates/server/src/connection.rs`
- Modify: `crates/server/src/main.rs`（stdio 走 `connection::serve_stream`）
- Modify: `crates/server/src/lib.rs`（`pub mod connection;`）
- Modify: `crates/api/src/state.rs`（`TurnLogBook::has_active_turns`）

**Interfaces:**
- Produces:
  - `pub struct Outcome { pub response: Option<Message>, pub replay: Vec<EventFrame> }`
  - `impl Server { pub fn new(state: Arc<AppState>, sink: Arc<ProtocolEventSink>) -> Self; pub async fn handle(&self, msg: Message) -> Outcome }`（移除 `out` 字段与 `out()`）
  - `pub async fn serve_stream<R>(server: Arc<Server>, reader: R, writer: Arc<dyn LineWriter>) -> std::io::Result<()> where R: tokio::io::AsyncBufRead + Unpin`
  - `impl TurnLogBook { pub fn has_active_turns(&self) -> bool }`
- Consumes: Task 1 的 `InitializeParams` / `InitializeResult`；Task 2 的 `ProtocolEventSink::{since,last_seq}`。

- [ ] **Step 1: 写失败测试** `crates/server/tests/initialize.rs`

```rust
// 构造隔离 AppState + ProtocolEventSink（MemoryWriter），手工 emit 两条事件，
// 然后 server.handle(initialize{ since_seq: 1 })。
#[tokio::test]
async fn initialize_reports_state_and_replays_after_since_seq() {
    let (server, sink, _dir) = test_server();
    sink.emit("stream_chunk", None, None, json!({ "i": 1 }));
    sink.emit("stream_chunk", None, None, json!({ "i": 2 }));

    let outcome = server.handle(request("initialize", json!({ "client_version": "t", "since_seq": 1 }))).await;
    let result: InitializeResult = serde_json::from_value(result_of(&outcome)).unwrap();
    assert_eq!(result.protocol_version, agent_protocol::PROTOCOL_VERSION);
    assert!(!result.busy);
    assert_eq!(result.last_seq, 2);
    assert_eq!(outcome.replay.iter().map(|f| f.seq).collect::<Vec<_>>(), vec![2]);
}

#[tokio::test]
async fn initialize_reports_busy_when_a_turn_is_open() {
    let (server, _sink, state) = test_server_with_state();
    state.turn_logs.begin("s1", Some("t1"), "hi", false);
    let outcome = server.handle(request("initialize", json!({}))).await;
    let result: InitializeResult = serde_json::from_value(result_of(&outcome)).unwrap();
    assert!(result.busy);
}
// result_of(&Outcome) -> serde_json::Value：match Message::Response { result, .. } => result。
```

- [ ] **Step 2: 运行确认失败**：`cargo test -p agent-server --test initialize`。

- [ ] **Step 3: 实现**：
  - `has_active_turns`：`!self.buffers.lock().unwrap().is_empty()`。
  - `dispatch` 的 `INITIALIZE` 分支：`serde_json::from_value::<InitializeParams>(request.params.clone())`，失败回 `-32602`；结果用 `InitializeResult`，`busy = state.turn_logs.has_active_turns()`，`last_seq = self.sink.last_seq()`；`replay = params.since_seq.map(|s| self.sink.since(s)).unwrap_or_default()`。
  - `handle`：请求 → `Outcome { response: Some(...), replay }`；非请求 → 全空。
  - `connection::serve_stream`：逐行 `read_line`；`decode` 失败写 `-32700` 到本连接 writer；成功则 `spawn` 一个任务执行 `handle`，任务内先写响应、再写 `Message::Event(frame)`；读取循环本身不 await 回合，因此同一连接上的后续请求不被阻塞；EOF 时 `while tasks.join_next().await.is_some() {}` 后返回。
  - `main.rs` stdio 分支改为调用 `serve_stream`。

- [ ] **Step 4: 验证**：`cargo test -p agent-server`（含 `--test initialize` 2 passed、既有 handshake/session_roundtrip 不回归）。

- [ ] **Step 5: 提交**：`git add crates/server crates/api && git commit -m "feat(server): replay events after since_seq on initialize"`

---

### Task 4: 命名管道传输（服务端 + 客户端）+ 单例

**Files:**
- Create: `crates/server/src/pipe.rs`
- Create: `crates/client/src/pipe.rs`
- Modify: `crates/server/src/lib.rs`、`crates/server/src/main.rs`
- Modify: `crates/client/src/lib.rs`、`crates/client/src/client.rs`
- Test: `crates/server/tests/pipe.rs`（`#![cfg(windows)]`）

**Interfaces:**
- Produces:
  - `agent_client::Client::connect_pipe(name: &str) -> Result<Client, ClientError>`
  - `agent_client::pipe::PipeTransport`
  - `agent_server::pipe::serve(name: String, server: Arc<Server>, sink: Arc<ProtocolEventSink>, hub: Arc<BroadcastWriter>) -> std::io::Result<()>`
- Consumes: Task 2 的 `BroadcastWriter` / `ChannelWriter`；Task 3 的 `serve_stream`。

- [ ] **Step 1: 写失败测试** `crates/server/tests/pipe.rs`

```rust
#[tokio::test]
async fn pipe_roundtrip_and_single_instance() {
    let dir = tempfile::tempdir().unwrap();
    let name = format!(r"\\.\pipe\agent-test-{}", std::process::id());
    let mut first = spawn_pipe_server(&name, dir.path());
    let client = connect_with_retry(&name).await;

    let v = client.request("initialize", json!({ "client_version": "t" })).await.unwrap();
    assert_eq!(v["protocol_version"], 1);

    // 第二个进程抢同一管道名：必须快速退出且码为 3。
    let mut second = spawn_pipe_server(&name, dir.path());
    let status = tokio::time::timeout(Duration::from_secs(30), second.wait()).await.expect("second must exit");
    assert_eq!(status.unwrap().code(), Some(3));

    let _ = first.kill().await;
}

#[tokio::test]
async fn two_clients_share_one_daemon() {
    // 两个 Client 同时 initialize + list_sessions，均成功。
}
```

- [ ] **Step 2: 运行确认失败**：`cargo test -p agent-server --test pipe` → 编译失败。

- [ ] **Step 3: 实现**
  - 服务端 `pipe::serve`：
    ```rust
    let mut opts = ServerOptions::new().first_pipe_instance(true);
    let mut pending = opts.create(&name)?;   // 失败（ERROR_ACCESS_DENIED / PIPE_BUSY）向上抛
    loop {
        pending.connect().await?;
        let conn = pending;
        pending = ServerOptions::new().create(&name)?; // 后续实例不再要求 first
        let (writer, rx) = ChannelWriter::new();
        let id = hub.add_writer(writer.clone());
        let server = server.clone();
        let hub2 = hub.clone();
        tokio::spawn(async move {
            let (r, w) = tokio::io::split(conn);
            tokio::spawn(drain(w, rx));          // 写任务
            let _ = serve_stream(server, BufReader::new(r), writer).await;
            hub2.remove(id);
        });
    }
    ```
  - `main.rs`：模式改为 `--stdio` / `--pipe <NAME>` 二选一（`conflicts_with`）；都没有 → stderr 提示 + `ExitCode::from(2)`；非 Windows 下 `--pipe` → `ExitCode::from(2)`，文案 `pipe transport is only supported on windows`。
  - 首个实例创建失败（`ERROR_ACCESS_DENIED`/`ERROR_PIPE_BUSY`）→ stderr `another agent-server is already serving <name>` + `ExitCode::from(3)`。
  - 客户端 `pipe.rs`：`ClientOptions::new().open(name)` → `PipeTransport`；`Client::connect_pipe` 调 `Client::start(transport)`（与 `spawn_child` 相同的启动路径）。非 Windows 返回 `ClientError::Io(ErrorKind::Unsupported)`。

- [ ] **Step 4: 验证**：`cargo test -p agent-server --test pipe` → 2 passed；`cargo test -p agent-server`、`cargo test -p agent-client` 全绿。

- [ ] **Step 5: 提交**：`git add crates/server crates/client && git commit -m "feat: add named pipe transport with single instance election"`

---

### Task 5: 客户端版本握手助手

**Files:**
- Modify: `crates/client/src/client.rs`
- Test: `crates/client/tests/handshake.rs`

**Interfaces:**
- Produces: `impl Client { pub async fn initialize(&self, client_version: &str, since_seq: Option<u64>) -> Result<InitializeResult, ClientError> }`
- Consumes: Task 1 的 `InitializeParams` / `InitializeResult`；`methods::INITIALIZE`。

- [ ] **Step 1: 写失败测试**（spawn stdio server，调 `initialize`）

```rust
#[tokio::test]
async fn initialize_returns_compatible_result() {
    let dir = tempfile::tempdir().unwrap();
    let client = spawn_stdio(dir.path());
    let r = client.initialize("test", Some(0)).await.unwrap();
    assert!(r.is_compatible());
    assert_eq!(r.protocol_version, agent_protocol::PROTOCOL_VERSION);
    assert!(!r.server_version.is_empty());
    assert!(!r.busy);
    assert_eq!(r.last_seq, 0);
}
```

- [ ] **Step 2: 运行确认失败**：`cargo test -p agent-client --test handshake`。

- [ ] **Step 3: 实现**：`initialize` 用 `serde_json::to_value(InitializeParams { .. })` 发 `methods::INITIALIZE`，再把结果 `from_value::<InitializeResult>`；反序列化失败映射为 `ClientError::Protocol(String)`（新增变体，`#[error("protocol error: {0}")]`，`code()` 返回 `-32603`）。

- [ ] **Step 4: 验证**：`cargo test -p agent-client` → 3 passed（loopback 2 + handshake 1）。

- [ ] **Step 5: 提交**：`git add crates/client && git commit -m "feat(client): add initialize handshake helper"`

---

### Task 6: 收尾——文档、红线、全量验证

**Files:**
- Modify: `docs/design/2026-12-03-agent-daemon-split-design.md`（§8.5 补管道名规则与 2000 条缓冲；§11 移除已决定项）
- Modify: `docs/agents/overview.md`（crate 表补 `client` 的 pipe 说明，如缺）
- Modify: `docs/plans/2026-12-03-agent-daemon-split-phase-b2.md`（执行记录）
- Modify: `Makefile.toml`（仅当 `server-test` 未覆盖 pipe 测试时补注释；已有则不动）

- [ ] **Step 1: 文档同步**：把 Task 1/4 的管道名规则、单例退出码 3、缓冲 2000、`initialize.busy/last_seq` 写进 §8.5；§11 删除「管道名命名规则」「环形缓冲保留条数」两条。
- [ ] **Step 2: 全量验证**：`cargo test --workspace --all-targets` → 0 failed；`cargo make server-build` → `Finished`。
- [ ] **Step 3: 提交**：`git add docs Makefile.toml && git commit -m "docs: record phase b2 pipe transport decisions"`

---

## Phase B2 完成判据

1. `agent-server --pipe <name>` 能独立启动；两个客户端同时 `initialize` + `session.list_sessions` 成功。
2. 第二个 `agent-server --pipe <同一 name>` 以退出码 3 立刻退出。
3. `initialize { since_seq }` 返回 `busy`、`last_seq` 与补发帧；缓冲淘汰后 `last_seq` 仍能暴露缺口。
4. 客户端 `initialize()` 返回可判定的 `InitializeResult`，版本不匹配可被调用方识别。
5. `cargo test --workspace --all-targets` 全绿；非 Windows 不因管道代码编译失败。

## 不在本阶段范围

- `desktop` 的 `rpc` 代理、事件泵、`AgentMode → Remote`（B3）
- 其余 160+ 命令的服务端实现（B3）
- 管道 ACL 收紧到「仅当前用户」（当前用系统默认 DACL，同用户可连；跨用户隔离留待后续）
- 客户端自动 spawn daemon 与「有活跃回合时不杀旧 daemon」策略（B3 的 spawner 职责；本阶段只提供 `busy` 字段）

---

## 执行记录

| 任务 | 产物 | commit |
|---|---|---|
| 1 | `protocol/src/initialize.rs`、`protocol/tests/initialize.rs` | `288d349` |
| 2 | `server/src/sink.rs`（`HISTORY_CAPACITY`、`BroadcastWriter`、`ChannelWriter`）、`server/tests/sink_events.rs` | `ef63a9d` |
| 3 | `server/src/dispatch.rs`（`Outcome`）、`server/src/connection.rs`、`server/tests/initialize.rs`、`api::TurnLogBook::has_active_turns` | `34e2846` |
| 4 | `server/src/pipe.rs`（`listen`/`serve`）、`client/src/pipe.rs`、`main.rs` 双传输、`server/tests/pipe.rs` | `7eb10b9` |
| 5 | `client::Client::initialize`、`ClientError::Protocol`、`server/tests/handshake.rs` 新增用例 | `cad2c11` |
| 6 | 设计文档 §8.5/§11、`docs/agents/overview.md`、本记录 | 见章节提交 |

### 与计划的偏差

1. **`BroadcastWriter` 只保留 `add(writer) -> u64`**，没有计划里的无参 `add()`；订阅者由调用方提供（管道连接用 `ChannelWriter`，测试用内存 writer）。原设计的 `add()` 需要库内自带缓冲 writer，与「订阅者自己决定出口」重复。
2. **单例抢占前移到开库之前**：`pipe::listen()` 先创建首个管道实例，成功后才构造 `AppState`。计划里写在 `serve` 内部，会让第二个实例先打开 SQLite 再退出，违反「两个进程不同时打开同一库」红线。
3. **`serve_stream` 覆盖两种传输**：stdio 与每个管道连接都走 `connection::serve_stream`；管道侧的出口是 `ChannelWriter`，由独立写任务消费，读循环不会被写阻塞。
4. **客户端握手测试放在 `crates/server/tests/handshake.rs`**，而非 `crates/client/tests/handshake.rs`：`CARGO_BIN_EXE_agent-server` 只在定义该二进制的包（`agent-server`）的集成测试里可用。
5. **`--stdio` 需要显式给出**：`--pipe` 与 `--stdio` 互斥，都不给时报参数错误并以 2 退出。B1 的测试本来就把 `--stdio` 写进了命令行，无回归。
