# Agent 运行时与客户端分离（agent-server 常驻）— 设计

> 日期：2026-12-03
> 类型：架构设计（技术方案）
> 状态：已实现
> 相关：`docs/agents/overview.md`、`docs/agents/traps.md`、`docs/design/2026-11-03-src-tauri-architecture-review.md`

## 1. 意图与为什么

现在 agent 运行时和桌面应用在同一个进程里：

- `main.rs` 把约 160 个 `#[tauri::command]` 注册进 `invoke_handler`，前端 `invoke()` 直接打到 Rust —— **IPC 边界就是业务逻辑边界**
- `app/state.rs` 的 `AppState` 一次构造 16+ 个子系统（providers、tools、MCP 连接池、DB、memory、intent router、orchestrator、lifecycle、toolchain）
- `agent/orchestrator/runtime.rs:24` 有 `use tauri::Emitter;`，结构体字段是 `app_handle: Option<tauri::AppHandle>`；`agent/fast_loop.rs`、`app/state.rs` 的 `TurnLogBook` 同样靠 `AppHandle::emit` 往外推事件

带来三个后果：

1. 关掉窗口，跑着的会话和计划一起没了
2. 同一会话无法被第二个客户端（CLI、脚本、未来的 IDE）附着
3. agent 里任何 panic / OOM 直接拖垮 UI 进程

目标是把 agent 运行时拆成**常驻独立进程**，Tauri 应用降级成客户端之一。

## 2. 目标

- `agent` / `llm` / `features` / `runtime` / `core` 层**零 `tauri` 依赖**，可脱离桌面单独启动与测试
- 协议**双向**：客户端发请求，服务端也能反向触发客户端行为（审批、文件选择）
- 协议与传输解耦：命名管道（常驻）与 stdio（子进程嵌入，供测试与外部客户端）两种后端共用同一套协议
- 前端改造面收敛到 `src-ui/src/api/*.ts` 五个文件，30 个组件不动
- 新旧边界的依赖红线**可自动检查**

## 3. 非目标

- **不做 HTTP + SSE + OpenAPI + 代码生成**（方案 A，理由见 §5）
- **不实现 ACP**。只保留「协议与传输解耦」这个前提，将来加一层 ACP 适配即可
- **不做发布、不做 semver 管理**。所有 crate `publish = false`
- **不改每项目一库**。保留全局单库 `<data_dir>/agent/agent.db`（见 §5.1 说明）
- 不改前端组件、不改 DB schema、不改工具实现、不改 Rig 版本
- 不做远程 / 多机 / Docker 沙箱
- **不保留本地离线模式**。`desktop` 里的进程内 agent 是过渡脚手架，收尾必须删除，不做长期 feature flag

## 4. 反目标（做到这些就算失败）

- **双路径长期共存**：`desktop` 里既留着进程内 agent，又走 daemon
- **两个进程同时打开同一个 SQLite 文件**
- **协议里出现 `tauri::` 类型**
- **`server` crate 依赖 `tauri`**
- **前端需要重写业务组件**，说明协议设计得不够贴近现有 IPC 语义

## 5. 方案比较

| 方案 | 形态 | 评价 |
|---|---|---|
| **A** HTTP + SSE + OpenAPI + 代码生成客户端 | opencode 主协议 | 契约开放、跨语言。但引 OpenAPI 派生 + codegen 构建链 + 端口管理 + 鉴权 + 首次 bind 触发 Windows 防火墙弹窗。这些成本在 Bun/TS 单语言仓库里很低，在 Rust+TS 仓库里很高。收益要等出现**第三个非 TS 客户端**才兑现 |
| **B** stdio JSON-RPC 子进程 | opencode 的 ACP 形态 | **不满足需求**：管道随父进程死，关 UI 就断。它是「嵌进别人的编辑器」用的，不是「常驻」。本项目只把它作为**第二种传输**复用，不作为主形态 |
| **C** 命名管道 + JSON-RPC，daemon 独立常驻 | 本设计 | 拿到 A 的全部**性质**（多客户端、关 UI 不断），不付 HTTP 的账。Windows 命名管道 ACL 天然等于同用户鉴权，不需要令牌。帧协议就是 NDJSON |

**选 C。** 并把传输做成可替换后端，stdio 作为第二种实现 —— 这样将来接 ACP 不用重写协议。

### 5.1 为什么**不**抄 opencode 的每项目一库

opencode 用 `project/<hash>/data.db` 是为 Docker 沙箱工作区服务的。本项目是全局单库 + `sessions.project_id` 可空外键（`core/db/repository.rs:86`）。全局单库**更适合**多客户端：会话全局可寻址，客户端不需要知道「当前是哪个项目」才能找到会话。照抄会把现有的项目视图拆散。

## 6. 仓库与 crate 结构

一个仓库、一个 Cargo workspace、多个 crate。**不做两个仓库** —— 这次要动 143 个文件，跨仓库改动成本远大于收益。

```
agent/                            ← git 仓库根
├── Cargo.toml                    ← [workspace] members = ["crates/*"]
├── Cargo.lock                    ← 只有一份（见 §10 坑 1）
├── crates/
│   ├── protocol/                 # serde 类型、事件负载、method / topic 名常量、错误码
│   ├── core/                     # db · models · error · keychain · util
│   ├── runtime/                  # toolchain · project_env（与 llm 并列）
│   ├── llm/                      # Rig 适配 · provider · intent · prompt
│   ├── agent/                    # fast_loop · tools · orchestrator · workers
│   ├── features/                 # mcp · memory · persona · workspace · session · workflow
│   ├── client/                   # 传输客户端：连接、NDJSON 帧、重连、事件订阅
│   ├── server/                   # [[bin]] agent-server（lib + bin），不依赖 tauri
│   └── desktop/                  # Tauri 适配层（原 src-tauri/），[[bin]] agent
│       ├── src/commands/         # 变成薄代理
│       ├── src/state.rs          # 只剩 client 句柄
│       ├── src/main.rs
│       ├── build.rs
│       ├── tauri.conf.json
│       └── capabilities/ icons/ gen/
└── src-ui/                       # 前端不动（除 api/*.ts）
```

### 6.1 两个二进制，不是一个

| 二进制 | crate | 依赖 tauri | 用途 |
|---|---|---|---|
| `agent` | `crates/desktop` | 是 | 桌面应用 |
| `agent-server` | `crates/server` | **否** | 常驻 daemon |

不做「`agent serve` 子命令」那种单二进制分派：daemon 一旦链接 Tauri，红线就破了，而且启动时会带上 Tauri 的运行时依赖。分成两个二进制，红线才是真的。

**定位方式**：开发期客户端从同一个 `target/{debug,release}/agent-server` 找；打包期走 Tauri sidecar（`bundle.externalBin` + `binaries/agent-server-<target-triple>`）。

### 6.2 为什么把 Tauri 适配层也搬进 `crates/`

留在根目录 `src-tauri/` 是可以的，但会让依赖红线出现一个例外：

- 留在根：规则得写成「除 `src-tauri/` 这个**非 crate 目录**外，任何 crate 不得出现 `tauri`」
- 搬进 `crates/`：规则写成「除 `desktop` 外，任何 crate 不得出现 `tauri`」，一条 glob 就能检查

这次拆分的全部保障就是这条红线。红线里带例外，就等于给自己留了后门。而且全仓 `publish = false`，`crates/` 不承担「可发布」的语义负担，放个应用 crate 没有副作用。

代价是几处路径，都在 `tauri.conf.json` 与构建脚本里：

| 位置 | 现在 | 搬后 |
|---|---|---|
| `tauri.conf.json` `build.frontendDist` | `"../src-ui/dist"` | `"../../src-ui/dist"` |
| `tauri.conf.json` `build.beforeDevCommand` | `"cd src-ui && npm run dev"`（cwd 推断为仓库根） | 改成 `{ "script": "npm run dev", "cwd": "../../src-ui" }` |
| `tauri.conf.json` `build.beforeBuildCommand` | 同上 | 同上 |
| `Makefile.toml` | 任务里写死 `src-tauri` | 改为 `crates/desktop` |
| `.gitignore` | `src-tauri/target` | `target`（workspace 统一在根） |

`bundle.icon` 和 `capabilities/default.json` 是相对 `tauri.conf.json` 的，跟着目录一起走，不用改。`build.rs` 用 `CARGO_MANIFEST_DIR`，也不用改。

**这一步单独作为第 0 步提交，行为零变化。** 先搬目录、再改内容，出问题时才能分清是路径错了还是 crate 拆分错了。

`src-ui/` 暂不搬进 `crates/desktop/`。前端构建工具链（vite / tsconfig / playwright）的路径最容易被搬错，而搬它没有架构收益。

### 6.3 依赖方向

| crate | 可依赖 |
|---|---|
| `protocol` | 仅 `serde` / `serde_json` |
| `core` | 外部 crate |
| `runtime` | `core` |
| `llm` | `core` |
| `agent` | `core`, `llm`, `protocol` |
| `features` | `core`, `runtime`, `llm`, `agent` |
| `api` | `core`, `runtime`, `llm`, `agent`, `features`, `protocol` |
| `client` | `protocol` |
| `server` | `api`, `protocol` |
| `desktop` | `api`, `protocol`, `client`, `tauri`, tauri 插件 |

`api` 是 tauri-free 的装配根与命令实现层：`desktop` 的 `#[tauri::command]` 与
`server` 的方法分派都只是它上面的薄包装，避免同一份命令实现写两遍。

### 6.4 依赖红线（可自动检查）

沿用 `docs/agents/overview.md:98` 已有的硬性约束做法，新增三条：

1. **除 `desktop` 外，任何 crate 不得出现 `tauri`**
2. **`desktop` 不得依赖 `core` / `llm` / `agent` / `features` / `runtime` / `server`**（已生效）
3. **`protocol` 不得依赖任何项目内 crate**

第 2 条在迁移期曾暂时失效（`desktop` 还要直调 `features`），收尾时已打开，由 `crates/desktop/tests/desktop_is_thin_client.rs` 守卫。

## 7. 协议

### 7.1 帧

NDJSON：一行一条消息，消息内不得含裸换行。与 ACP 的传输约束一致。

### 7.2 消息种类（三种，没有第四种）

```jsonc
// 请求（client → server）
{ "jsonrpc": "2.0", "id": 1, "method": "session.send", "params": { } }
// 响应
{ "jsonrpc": "2.0", "id": 1, "result": { } }
{ "jsonrpc": "2.0", "id": 1, "error": { "code": 404, "message": "" } }
// 事件（server → client 单向，可多订阅者）
{ "jsonrpc": "2.0", "method": "event",
  "params": { "topic": "stream_chunk", "seq": 1024, "session_id": "…", "turn_id": "…", "payload": { } } }
```

### 7.3 方法映射原则

现有 ~160 个 `#[tauri::command]` **按命令名直接映射成 method**（`session.create_session`、`plan.execute_plan`…），params 沿用现有字段名。

这是最小改动路径：不重新设计 API 语义，前端 `api/*.ts` 只改传输层。

### 7.4 服务端 → 客户端：用「事件出 + 关联方法回」，不做通用反向请求

服务端有些事只能在客户端做（服务端没有窗口）。**不给它加一套反向请求机制**，而是复用现有形状：

```
server  ──event──►  client     { topic: "tool_approval_request", payload: { request_id, … } }
server  ◄─method──  client     { method: "session.respond_tool_approval", params: { request_id, allow } }
```

这正是今天的形状（`agent/tools/approval.rs:89` emit `tool_approval_request`，前端 `invoke('respond_tool_approval')`），搬到协议层零语义变化。

不引入反向请求的理由：

- 少一类消息、少一套 request-id 路由、少一处客户端侧超时
- 多客户端时天然成立：事件广播给所有订阅者，**谁先回谁生效**，服务端按 `request_id` 去重
- 没有客户端附着时不需要新语义：服务端侧超时即可，**120 秒未响应按拒绝处理**（沿用 `docs/agents/overview.md` 工具系统节已记录的行为）

同一模式覆盖另外两个需求：`client_fs_pick_directory_request` / `client_notify` 事件，配 `fs.pick_directory_result` 方法。

### 7.5 事件目录（全量）

**所有现存 `app.emit` 一律变成协议事件，不做取舍。** 逐个判断哪些该迁、哪些不该迁，是漏事件的根源。受访清单：

| topic | 来源 | 说明 |
|---|---|---|
| `stream_chunk` | `agent/fast_loop.rs` | 流式文本与工具事件 |
| `plan_progress` | `agent/orchestrator/runtime.rs` | 计划进度 |
| `session_log` / `session_log_done` | `app/state.rs` `TurnLogBook` | 回合时间线 |
| `tool_approval_request` | `agent/tools/approval.rs:89` | 审批（配 §7.4 的回应方法） |
| `execution_log` | `agent/orchestrator/runtime.rs:158`、`app/commands/session.rs:2607` | 执行明细 |
| `intent_resolved` | `app/commands/session.rs:2638` | 意图徽标 |
| `install_progress` | `app/commands/toolchain.rs:71` | 运行时安装进度 |
| `orchestrator_phase` / `task_*` / `critique` / `done` | `agent/orchestrator/event_bridge.rs:35-75` | 分层编排事件 |

`tui 推送` 与 `window` 相关的（`app/commands/window.rs`）**不进协议** —— 那是纯客户端本地行为。

### 7.6 订阅与补发

- 客户端连上后 `subscribe`（可按 topic / session 过滤）
- 每条事件带单调递增 `seq`
- 服务端保留环形缓冲（每 topic 约 1000 条），重连时客户端带 `since_seq` 补发
- **事件必须带 `turn_id`**（有回合归属的事件）

`turn_id` 这条是硬要求。现有 `docs/agents/traps.md:27` 记过：`stream_chunk` 必须在 `send_message_stream` 之前监听完。跨进程后这个时序坑会原样重现。靠 `turn_id` 可以让客户端在订阅稍晚时按 `turn_id` 主动拉补发，而不是漏一条流式片段。现有后端已经在 `TurnLogBook` 里用 `turn_id`（`app/state.rs`），前端也已经在 `decompose_message` 与 `send_message_stream` 之间复用同一个 id，语义已经存在。

### 7.7 并发不变量

**同一会话同一时刻只允许一个回合**（`TurnLogBook::turn_for_session` 的既有约定）。第二个客户端对同一会话 `session.send` 时返回 `busy` 错误，不排队、不打断。这条在单进程时是隐式的，跨进程后必须显式校验一次。

## 8. 已定的关键改动点

### 8.1 `EventSink` trait 替换 `AppHandle::emit`

在 `agent` / `features` 层引入：

```rust
pub trait EventSink: Send + Sync {
    fn emit(&self, topic: &str, session_id: Option<&str>, turn_id: Option<&str>, payload: serde_json::Value);
}
```

- `agent/orchestrator/runtime.rs` 的 `app_handle: Option<AppHandle>` → `sink: Option<Arc<dyn EventSink>>`
- `app/state.rs` 的 `TurnLogBook` 同理
- Tauri 侧先实现一个 `TauriEventSink`（emit 到 `app.emit`），**此时仍是单进程，行为不变**

这一步必须最早做（目录搬迁之后）。它是后面所有步骤的前提，且单独完成不会有任何行为变化。

### 8.2 事件负载类型下沉到 `protocol`

`IntentResolvedEvent`（`app/commands/session.rs:2620`）、`ExecutionLogEntry`、`PlanProgressEvent`（`agent/orchestrator/plan_types.rs`）、`OrchestrationEvent` 现在分别住在 `app` 与 `agent`。`protocol` 又不能依赖任何项目内 crate，所以：

**这些类型先搬进 `protocol`，`agent` / `features` / `server` 从 `protocol` 导入。**

方向是合法的：`agent` 已经允许依赖 `protocol`（§6.3）。`desktop` 只依赖 `protocol` + `client`，也拿得到。搬迁顺序因此是：`protocol` 收类型 → 再拆其他 crate。

### 8.3 审批通道改造

`ToolApprovalService` 不再持 `AppHandle`，改成持一个 `dyn ApprovalChannel`。两个实现：
- `EventApprovalChannel`（迁移期，走 `EventSink` + 进程内等待表）
- `RpcApprovalChannel`（收尾后，走 §7.4 的事件 + 方法）

### 8.4 执行句柄跨进程

现在 `AppState::active_executions: HashMap<String, ExecutionHandle>`，句柄里是 `AtomicBool` 的 cancel / pause 标志。跨进程后：

- 这些标志留在 `server` 进程内部，变成 `ExecutionRegistry`
- 协议层 `execution.pause` / `resume` / `cancel` 只是薄包装

这个改动实际上是**简化** —— 句柄不再需要跨进程共享，只在 server 内部可见。

### 8.5 启动、单例与版本握手

- 客户端连管道；连不上就 spawn `agent-server`，然后用**单例锁**抢注（race 里输的一方丢弃自己的进程）
- 单例载体：管道命名本身（`\\.\pipe\agent-<user>` 已存在即连）
- 服务端崩溃后，客户端重连并按 `since_seq` 补事件

**管道名规则**：`\\.\pipe\agent-<user>`，`<user>` 取 `USERNAME`（缺失时取 `USER`），
全部转小写，非 `[a-z0-9]` 的连续字符折叠成一个 `-`，空结果回落成 `default`。
实现见 `agent_protocol::initialize::{pipe_name_for, default_pipe_name}`。

**单例选举**：服务端首个管道实例用 `FILE_FLAG_FIRST_PIPE_INSTANCE` 创建。同名管道已被
占用时 `CreateNamedPipe` 返回 `ERROR_ACCESS_DENIED`，进程打印
`another agent-server is already serving <name>` 并以退出码 **3** 退出。抢占发生在
打开数据库之前，因此第二个实例不会碰同一个 SQLite 文件。参数错误或传输不可用
（例如非 Windows 上 `--pipe`）以退出码 **2** 退出。

**事件补发**：服务端为事件保留 **2000** 条环形历史（`server::sink::HISTORY_CAPACITY`），
序号 `seq` 全局单调递增、从 1 开始。客户端重连时在 `initialize` 里带上 `since_seq`，
服务端返回该序号之后的全部帧；若该序号已被淘汰，`last_seq` 会暴露缺口，客户端据此
判断丢帧而不是静默接续。

**必须有 `initialize` 握手。** 否则用户升级应用后，新客户端会连上**旧版本残留的 daemon**，然后以不兼容的协议交互 —— 这是个必现的、只在升级后出现的故障。

`initialize` 返回 `{ protocol_version, server_version, busy, last_seq }`。`busy` 表示
是否有进行中的回合（`TurnLogBook::has_active_turns`），决定升级时能否安全终止旧
daemon；`last_seq` 是当前事件流末尾序号。不匹配时的策略：

| 情况 | 处理 |
|---|---|
| 版本不匹配，且 daemon **没有进行中的回合** | 客户端终止它、重新 spawn 新版本、再握手。用户无感 |
| 版本不匹配，且**有进行中的回合** | 不杀。客户端拒绝接管，提示「有会话正在旧版本中运行，请关闭旧窗口后重开」 |

判定「有进行中的回合」沿用 `TurnLogBook::turn_for_session` 的既有语义 —— 任一 session 有活跃 turn 即视为不空闲。

### 8.6 单一写入者：模式开关，不是双跑

`Database::new()` 与 `AppConfig::load()` 现在由 `AppState::new()` 调用（`app/state.rs:107-111`）。如果 `desktop` 和 `agent-server` 同时构造它们，会出现：两个进程同时写 SQLite、种子数据被播两次、MCP 子进程被拉起两份。

**规则：同一时刻只有一个进程是所有者。**

`desktop` 曾有一个 `AgentMode` 开关：

| 模式 | 含义 | 什么时候用 |
|---|---|---|
| `Local` | 进程内构造 `AppState`，行为与拆分前一致 | 步骤 1–4 |
| `Remote` | 只构造 `Client`，全部走协议 | 步骤 6 起 |

B3 把默认翻成 `Remote`，B4 已删除 `Local`：`crates/desktop` 不再构造或引用
`AppState`，也不再注册业务 `#[tauri::command]`（只留 `rpc` 与
`set_window_position`），CLI 子命令也已移除，桌面端收窄为纯客户端。非 Windows
平台没有命名管道实现，启动时直接报错，不再静默退回进程内运行——回退会变成
双所有者。

这样 group-by-group 的迁移是**纯服务端增量**（在 `agent-server` 里把方法一个个实现出来），`desktop` 侧不需要按组改代码 —— 因为代理是通用的 `rpc(method, params)`。切换是一次性的。

### 8.7 启动参数注入

`server` 没有 Tauri 的路径解析器。现在 `app/commands/session.rs:1396-1401` 的人设解析会用 `state.app_handle.path().resource_dir()`。改由启动参数注入：

```
agent-server --data-dir <…> --config-dir <…> --resource-dir <…> --pipe \\.\pipe\agent-<user>
```

三者收敛成 `agent_api::state::Paths { data_dir, config_dir, resource_dir }` 注入
`AppState`：`data-dir` 决定 `agent.db` 位置，`config-dir` 决定 `config.json` 与兜底
工作区，`resource-dir` 替代 `resource_dir()`。spawner（`desktop` 或测试）负责算出来传进去。

### 8.8 前端改造面

- `desktop` 新增一个 `rpc` 代理命令：前端 `invoke('rpc', { method, params })` → Rust 转发给 daemon
- 事件由 Rust 侧订阅后转 `app.emit`，前端 `listen()` 的用法完全不变
- 真正要改的只有 `src-ui/src/api/` 下五个文件：`session.ts`、`config.ts`、`management.ts`、`intent.ts`、`plan.ts`

**落地形态（B3 已实现）**：

- `src-ui/src/api/rpc.ts` 统一封装：`rpc(method, params) = invoke('rpc', { method, params })`。
- 五个 api 文件导出的函数签名与类型不变，仅实现改为 `rpc('<domain>.<method>', { snake_case params })`；
  `undefined` 参数由 JSON 序列化自动丢弃。
- `window.*` 方法（如 `set_window_position`）由 `desktop` 的 `rpc` 命令本地拦截处理，不转发 daemon。
- Rust 侧实现集中在 `crates/desktop/src/app/remote.rs`：模式判断、daemon 拉起、握手替换旧进程、
  事件泵（`Client::subscribe()` → `app.emit(topic, payload)`）、错误映射（`Busy` → 1001）。
- 命令实现在 `crates/api`（tauri-free），协议包装在 `crates/server`；`desktop` 不再直接调用业务层（B4 已删除全部业务命令薄包装）。

## 9. 迁移路径

| 步 | 内容 | 完成判据 |
|---|---|---|
| 0 | 目录搬迁：`src-tauri/` → `crates/desktop/`，改 `tauri.conf.json` / `Makefile.toml` / `.gitignore` | 桌面端 `dev` 与 `build` 与搬迁前完全一致 |
| 1 | 抽 `EventSink` trait，替换全部 `AppHandle::emit`；加 `TauriEventSink` | 行为与改动前完全一致，单进程仍可跑 |
| 2 | 建 workspace；建 `crates/protocol`，把 §8.2 的事件负载类型搬进去 | `cargo check` 全绿，桌面端行为不变 |
| 3 | 拆 `core` / `runtime` / `llm` / `agent` / `features`；`desktop` 暂时仍直接依赖它们 | `cargo test -p <crate>` 逐个通过；红线第 2 条注释掉 |
| 4 | 建 `crates/client` + `crates/server`，先只做 stdio 传输，跑通 `initialize` + 一次 `session.send` 往返 | `agent-server` 能独立启动完成一次会话；集成测试用 stdio 驱动 |
| 5 | 加命名管道传输 + 单例选举 + 事件订阅 / 重连 / 补发 + 版本握手 | 两个客户端能同时附着同一会话 |
| 6 | `desktop` 加 `rpc` 代理 + 事件泵；前端 `api/*.ts` 切到代理；`AgentMode` 翻成 `Remote` | 桌面端功能与改造前等价（B3 已完成） |
| 7 | 删除 `AgentMode::Local` 与 `desktop` 对业务层的依赖；打开红线第 2 条 | 红线全绿，`AppState` 从 `desktop` 消失（B4 已完成：命令层、`AppState` 与 `agent toolchain` CLI 均已删除，集成测试已迁回各能力 crate，`desktop` 仅依赖 `agent-client` 与 `agent-protocol`） |

步骤 4 先做 stdio 是有意的：管道和 stdio 共用协议层，先用最简单的传输验证协议形状，避免同时在协议和传输上调试。stdio 也是集成测试唯一不需要起守护进程的驱动方式。

步骤 6 的 group-by-group **在服务端**发生，不是客户端。`agent-server` 的方法可以分批实现，未实现的方法返回 `unimplemented`；但 `AgentMode` 只在全部就绪后翻一次。

## 10. 风险与已知坑

**坑 1：双 Cargo.lock。** `docs/agents/traps.md:23` 已记录：根目录 `.gitignore` 有 `Cargo.lock`，而 `src-tauri/Cargo.lock` 已提交。加 workspace 根 `Cargo.toml` 会把这个坑原样复活。处理：统一用根 `Cargo.lock`，删除 `crates/desktop/Cargo.lock`（搬迁后即原 `src-tauri/Cargo.lock`），去掉 `.gitignore` 里的 `Cargo.lock` 条目。

**坑 2：事件时序。** 见 §7.6。靠 `turn_id` + `since_seq` 双保险。

**坑 3：`StreamChunk` 字段语义必须原样透传。** 前端已依赖 `content` / `done` / `tool_calls` / `phase` / `is_error`（`core/ipc.rs`）。协议层不得改字段名或丢弃 `is_error` —— `docs/agents/traps.md:12` 记过丢失该字段导致工具失败被上报为成功。

**坑 4：双所有者。** 见 §8.6。步骤 4–5 期间 `agent-server` 可能已经被手动启动调试，此时再开桌面端就是两个写者。开发期用完就把 daemon 停掉，不要留着。

**坑 5：大文件搬运容易漏东西。** 拆 crate 时 `#[cfg(test)]` 块、`mod` 声明、`pub use` 重导出是主要遗漏点。每个 crate 拆完立刻跑一次 `cargo test -p <crate>`。

**坑 6：`runtime` 与 `llm` 的并列关系。** 这两个 crate 互不依赖，搬迁时不要顺手合并。

**坑 7：目录搬迁和 crate 拆分不能同一次提交。** 两者都会造成大面积路径改动，混在一起后编译错误无法归因。

**坑 8：Tauri 路径 API 散落在业务层。** 除了 §8.7 的 `resource_dir()`，拆 crate 时要全仓搜 `app_handle` / `Manager` / `path()`，任何一处漏掉都会让 `server` 编译不过 —— 这反而是好事，编译期就能发现。

**坑 9：命名管道是 Windows 专有。** `agent-client` / `agent-server` 的 `--pipe` 底层是
`\\.\pipe\agent-<user>`。非 Windows 平台当前直接报错退出，不做静默回退（回退等于双所有者）。
Unix domain socket 传输需要改传输层，本机无法验证，留独立 change（见 `docs/plans/2026-12-03-daemon-cleanup.md` 的「不做」）。

## 11. 留给实现者的决定

- 每个命令归到哪个 method 的分派表
- `agent-server` 各方法分批实现的顺序
- 是否现在就预留 `agent serve --tcp` 的传输后端（当前判断：不做，等真有需求）
- `src-ui/` 是否也收进 `crates/desktop/`（当前判断：不收）
