# Phase B3 — 桌面端远程化（迁移路径步骤 6）

> 唯一执行依据。对应设计文档 §8.5–§8.8、§9 步骤 6。
> 目标：`desktop` 从「进程内装配」翻成「瘦客户端」，功能与改造前等价。

---

## 目标与现状

Phase A / B1 / B2 已完成：workspace 拆分、`protocol`/`client`/`server`、
命名管道 + 单例选举 + `initialize` 握手 + `since_seq` 补发。

本阶段把 `desktop` 接到 daemon 上：

- `desktop` 只保留 Tauri 外壳、`rpc` 代理、事件泵、daemon spawner；
- 业务实现统一在 `agent_api`，`agent-server` 与 `desktop(Local)` 共用；
- 前端 `api/*.ts` 从「逐命令 invoke」切到「`invoke('rpc', { method, params })`」；
- 全部就绪后 `AgentMode` 一次性翻成 `Remote`。

命令面（`#[tauri::command]`，共 174 个，按文件）：

| 文件 | 数量 | 文件 | 数量 |
|---|---:|---|---:|
| session | 20 | toolchain | 25 |
| intent | 19 | skills | 13 |
| workflow | 13 | persona | 11 |
| project | 11 | mcp | 10 |
| execution | 6 | memory | 6 |
| model | 6 | provider | 6 |
| intent_plan | 5 | project_env | 5 |
| prompt | 5 | lifecycle | 4 |
| tool | 4 | settings | 2 |
| orchestrate | 1 | window | 1 |

> `session` / `config` / `intent_plan` / `ui` 的逻辑已在 `agent_api`；
> 其余域逻辑仍在 `crates/desktop/src/app/commands/`，需要先下沉再上服务端。
> 具体每个文件是「薄包装」还是「自带逻辑」，由 B3.3 Task 0 盘点确认。

---

## Global Constraints

- 只有 `desktop` 可依赖 tauri；`api` / `server` / `client` 及其依赖不认识 tauri。
- 中文注释；标识符、日志、错误文本英文。
- 协议参数用 **snake_case**（服务端既有 `required_str(params, "model_id")` 不变）。
- 事件 `topic` 与 `payload` 原样透传：`StreamChunk` 的 `is_error` 等字段不得丢失或改名。
- 单一写者：同一时刻只有一个进程构造 `AppState`；Remote 模式桌面端不建 `AppState`。
- 每批迁完：`cargo test -p agent-api -p agent-server` 必绿；前端改动 `npx tsc --noEmit` 必绿。
- 未实现方法统一返回 `-32601`，不得 panic。

---

## 架构决定（本阶段固化）

1. **方法命名**：`<domain>.<command_without_cmd_suffix>`，例如
   `provider.list_providers`、`provider.setup_provider`、`project.list_projects`。
   已上线的 `session.*` 保持原样。
2. **参数约定**：wire 上是 snake_case；前端 `api/*.ts` 负责把 `modelId` 映射成
   `model_id`。不做自动大小写转换（隐式转换会在嵌套结构上出错）。
3. **事件泵**：`Client::subscribe()` → `app.emit(&frame.topic, frame.payload)`。
   事件名与今天完全一致，前端 `listen()` 不改。
4. **UI-only 方法**：`window.set_window_position` 属于窗口本身，`rpc` 在 desktop
   本地拦截（`method.starts_with("window.")`），不转发 daemon。
5. **错误映射**：`client::ClientError::Rpc(RpcError)` 取 `message` 作为字符串错误返回，
   与 `AppError` 的字符串序列化形状一致；`code == 1001`（Busy）在 Rust 侧保留，
   前端拿到的仍是可读消息。
6. **daemon 生命周期**：desktop 只负责「连或拉起」，**从不主动 kill**；关 UI 不中断。
7. **bootstrap 归属**：把 `desktop/src/main.rs` 的 `bootstrap` 下沉为
   `agent_api::bootstrap::run(&AppState)`；daemon 启动时执行，desktop `Local` 也执行，
   `Remote` 跳过，避免双份种子 / 双份 MCP 子进程。
8. **模式开关**：`AgentMode { Local, Remote }`，可用环境变量 `AGENT_MODE` 覆盖，
   默认 `Local`，B3.5 翻成 `Remote`。B4 才删除 `Local`。

---

## 子阶段与任务

### B3.1 daemon 启动契约与 bootstrap 下沉

**Task 1.1** 新建 `crates/api/src/bootstrap.rs`：把
`desktop/src/main.rs:235-294` 的 `bootstrap` 移进来，签名为
`pub async fn run(state: &AppState)`；逻辑与顺序保持（seed 记忆/人设 → 运行时探测 →
MCP 自启 → 生命周期配置 → 归档检查），每步失败只记日志。

**Task 1.2** `agent-server` 启动时调用 bootstrap：
- `--pipe` 模式：`AppState::new` 后 `tokio::spawn(bootstrap::run(&state))`；
- `--stdio` 模式：**默认不跑**（测试/嵌入用），加 `--bootstrap` 显式开启；
- 两种模式都支持 `AGENT_SERVER_NO_BOOTSTRAP=1` 强制关闭。
理由：现有集成测试反复 spawn 真二进制，跑 MCP 连接/工具链探测会拖慢并引入环境依赖。

**Task 1.3** `desktop` 的 `setup` 在 `Local` 分支调用 `agent_api::bootstrap::run`，
删除本地 `bootstrap` 函数与 `agent_features` 直依赖（若因此变为未使用）。

**验证**：`cargo test -p agent-api -p agent-server`；`cargo build -p agent`.
`bootstrap` 幂等性依赖既有 seed「已存在即空操作」语义，不额外加锁。

---

### B3.2 Remote 基础设施：rpc 代理 + 事件泵 + spawner

**Task 2.1** `agent_protocol::initialize::InitializeResult` 增加 `pid: u32`
（`#[serde(default)]`）。用途：协议版本不兼容且 daemon 空闲时，客户端能终止旧进程。
取不到 pid（旧 daemon / 字段缺失）时不杀，提示用户重启（安全回退）。

**Task 2.2** desktop 新增 `RemoteState`：
```rust
struct RemoteState {
    client: agent_client::Client,
    // 后续 B4 可放 daemon pid 等
}
```
在 `setup` 中按 `AgentMode` 分支：`Local` 照旧 `app.manage(AppState)`；
`Remote` 只 `app.manage(RemoteState)`，不构造 `AppState`。

**Task 2.3** spawner（`crates/desktop/src/app/remote.rs`）：
1. 目标管道名：`agent_protocol::initialize::default_pipe_name()`；
2. 先 `Client::connect_pipe(name)`，失败则 spawn `agent-server --pipe <name>
   --data-dir … --config-dir … --resource-dir …`（路径算法与 `setup` 现有 `Paths` 一致）；
3. 轮询重连（100 × 100ms，与测试一致），超时报明确错误；
4. `client.initialize(env!("CARGO_PKG_VERSION"), None)`：
   - `is_compatible()` → 继续；
   - 不兼容且 `busy == false` 且 `pid != 0` → 终止该 pid 后重新 spawn、再握手；
   - 不兼容且 `busy == true` → 返回错误「有会话正在旧版本中运行，请关闭旧窗口后重开」。
5. daemon 不随 UI 退出：spawn 用 `std::process::Command`，不注册到 Tauri 生命周期；
   Windows 上加 `CREATE_NEW_PROCESS_GROUP`，避免与父进程控制台绑定。
6. 二进制定位：dev 取 `current_exe().parent()/agent-server.exe`；打包加
   `tauri.conf.json` 的 `bundle.externalBin`，B3.2 结束前跑一次 `cargo make tauri-build`
   验证产物路径。找不到时明确报错，**不静默回退 Local**。

**Task 2.4** 事件泵：`remote::spawn_event_pump(app, client)`，循环
`client.subscribe().recv()` → `app.emit(&frame.topic, frame.payload)`；
`RecvError::Lagged(n)` 时记日志并按 `frame.seq` 重新 `initialize(client_version, Some(last_seq))`
补发，避免静默丢事件。

**Task 2.5** `#[tauri::command] async fn rpc(state: State<'_, RemoteState>, method: String,
params: serde_json::Value) -> Result<serde_json::Value, String>`（`Remote` 专用）：
- `window.*` → 直接调用本地 `set_window_position` 逻辑；
- 其余 → `state.client.request(&method, params).await`；
- 错误转 `String`（`ClientError::Rpc` 取 `message`，其余取 `to_string`）。

**Task 2.6** `main.rs`：`invoke_handler` 追加 `rpc`；`setup` 中 `Remote` 分支构造
`RemoteState` 并启动事件泵。`Local` 分支保持现状。

**测试**：
- `crates/server/tests/` 已有 roundtrip 覆盖 `Client::request`；
- 新增 `crates/server/tests/remote_smoke.rs`：spawn `--pipe` daemon →
  `initialize` → 连续两个 `session.list_sessions` 复用同一连接。
- rpc 代理依赖 tauri，单元测试不可行，靠 B3.5 冒烟验收；错误映射抽成纯函数
  `map_client_error` 并写单测。

---

### B3.3 域迁移：把实现下沉 `agent_api` 并上服务端

**Task 0（盘点）** 对 20 个命令文件逐个判定：
- **A 类**：已是 `agent_api` 薄包装（如 `session`）→ 只需补 server method；
- **B 类**：逻辑仍在 desktop（如 `provider`）→ 先下沉 `agent_api`，desktop 改薄包装。

**通用recipe（B 类）**：
1. 在 `crates/api/src/<domain>.rs` 建 `pub async fn ...(&AppState, 参数...) -> Result<T>`；
2. 把 `State<'_, AppState>` 换成 `&AppState`；`state.inner()` 调用点去掉；
3. 事件出口：`AppHandle::emit` / `Ui` 相关改用 `crate::ui::Ui::from_state(state)`，
   `Ui::emit(topic, payload)`；
4. Tauri 路径 API（`app_handle.path().resource_dir()` 等）改用 `state.paths.resource_dir`；
5. desktop 的 `#[tauri::command]` 缩成「解引用 + 转发」；
6. 在 `crates/server/src/methods/<domain>.rs` 写服务端包装（参数校验 + 调 api）；
7. `dispatch.rs` 加 `methods::<DOMAIN>_<NAME>` 分支（字符串常量放
   `crates/protocol/src/methods.rs` 或域内 `const`）。

**分批（每批独立提交，批内先 A 后 B）**：

| 批 | 域（数量） | 备注 |
|---|---|---|
| 1 | config/model/provider/settings（6+6+6+2） | 配置是其余域的前置，优先 |
| 2 | memory/persona/prompt（6+11+5） | 种子与提示，依赖 config |
| 3 | project/project_env（11+5） | 文件与 diff，纯读写 |
| 4 | skills/tool/toolchain/mcp（13+4+25+10） | 外部进程多，注意事件流 |
| 5 | intent/intent_plan（19+5） | 意图与计划 |
| 6 | execution/lifecycle/workflow/orchestrate（6+4+13+1） | 回合执行，最后一批 |
| 补 | session（20，A 类） | 只补剩余 server method |

**每批完成判据**：
- `cargo test -p agent-api -p agent-server` 全绿；
- 新增 `crates/server/tests/<batch>.rs`：每个域至少 1 个 happy path + 1 个 `-32602`
  参数错误用例；
- 未迁移方法仍返回 `-32601`，不 panic。

**注意**：`toolchain` / `mcp` 的长任务通过 `EventSink` 发进度事件，服务端必须复用
`ProtocolEventSink`（带 `seq`），不能另起一套事件名。

---

### B3.4 前端 `api/*.ts` 切到代理

只改 5 个文件（`tauri.ts` 是 barrel，不动）：`session.ts`、`config.ts`、
`management.ts`、`intent.ts`、`plan.ts`。

**模式**：
```ts
// 之前
return invoke('create_session', { title, modelId, systemPrompt, personaId, projectId });
// 之后
return rpc('session.create_session', {
  title,
  model_id: modelId,
  system_prompt: systemPrompt,
  persona_id: personaId,
  project_id: projectId,
});
```
- 新增 `src-ui/src/api/rpc.ts`：`export const rpc = <T>(method: string, params: unknown) =>
  invoke<T>('rpc', { method, params });`
- 导出的函数签名与类型**保持不变**，只改实现。
- `window` 相关调用保留 `invoke('set_window_position', ...)`（`rpc` 虽可拦截，
  但窗口控制与协议无关，走原命令更直白）。
- 可选字段：`undefined` 不写入 params，避免服务端 `null` 与缺失语义混淆。

**验证**：`cd src-ui && npx tsc --noEmit`；`npm run build`。

---

### B3.5 翻转 `AgentMode → Remote` 与等价验收

**Task 5.1** `AgentMode` 默认改为 `Remote`（`AGENT_MODE=local` 可临时退回）。
**Task 5.2** `setup` 的 `Remote` 分支成为默认路径；`Local` 保留但仅测试/回退用。
**Task 5.3** 桌面冒烟（普通终端，WebView2 沙箱限制）：
1. 首次启动自动拉起 `agent-server`，首屏数据（会话/模型/provider）正常；
2. 新建会话、发送消息、流式 chunk / 工具事件到达，`is_error` 正确；
3. 关闭窗口后 `agent-server` 仍存活；重开自动连回，事件按 `since_seq` 补齐；
4. 第二个窗口/第二个应用实例附着同一 daemon，双方都能列会话；
5. 一个窗口发送回合时，另一个窗口发送得到 `Busy`（1001）提示而非崩溃。

**Task 5.4** 全量验证：
- `cargo test --workspace --all-targets`
- `cargo make server-build`
- `cargo tree -p agent-server | Select-String tauri` → 无结果
- `cargo tree -p agent-client | Select-String tauri` → 无结果
- `cd src-ui && npx tsc --noEmit`
- `cargo fmt --check`（历史 diff 除外）

**Task 5.5** 文档同步：
- `docs/design/...-split-design.md` §8.8 补「落地形态」（rpc 命令、事件泵、spawner 位置）；
- `docs/agents/overview.md` 更新 `desktop` 职责与 `AgentMode` 说明；
- `docs/agents/traps.md` 追加「Remote 模式不要同时开 Local」「daemon 常驻不要手动清库」；
- 本计划追加执行记录。

---

## Phase B3 完成判据

- `desktop` 默认以 `Remote` 运行，5 个前端 api 域功能与改造前等价；
- 关 UI 不杀 daemon，重开自动重连并按 `since_seq` 补发；
- 两个客户端能同时附着同一 daemon；
- `agent-server` / `agent-client` 的依赖树无 tauri；
- 未实现方法返回 `-32601`，不 panic；
- 全部验证命令通过，并有输出证据。

---

## 不在本阶段范围

- 删除 `AgentMode::Local` 与 `desktop` 对业务层的依赖（步骤 7 / B4）。
- 管道 ACL 收紧到「仅当前用户」、TCP/HTTP 后端、ACP。
- daemon 空闲退出 / 开机自启策略。
- 非 Windows 的 Remote 模式（命名管道仅 Windows；非 Windows 保持 `Local`）。
- 前端 UI 重构；只改 API 调用层。

---

## 风险与对策

1. **测试被 bootstrap 拖慢/污染**：`--stdio` 默认不 bootstrap，仅 `--pipe`/`--bootstrap` 开启。
2. **事件丢失**：`broadcast` 的 `Lagged` 必须触发重新握手 + `since_seq` 补发，不能只记日志。
3. **打包找不到 `agent-server`**：B3.2 先用 `tauri build` 验证 `externalBin` 产物路径；
   找不到时显式报错，不静默回退 `Local`（否则又变成双所有者）。
4. **前端参数漏映射**：tsc 查不出运行时缺字段；每个域冒烟至少覆盖一个带可选参数的调用。
5. **双所有者**：开发期手动起过 daemon 后，再以 `Local` 开 desktop 会双写；
   统一用 `AGENT_MODE` 控制，用完停 daemon。
6. **长任务事件顺序**：迁移 `toolchain`/`mcp` 时确认进度事件走同一个 `ProtocolEventSink`，
   否则客户端补发会漏。

---

## 执行记录

| 子阶段 | 产物 | commit |
|---|---|---|
| — | 本计划 | `f497a6d` |
| B3.1 | `agent_api::bootstrap::run`；`agent-server` 加 `--bootstrap`（pipe 默认开、stdio 默认关、环境变量可关）；`desktop` 复用同一实现 | `fbaed70` |
| B3.2 | `InitializeResult.pid`；`desktop/app/remote.rs`（模式、spawner、握手替换旧 daemon、事件泵、错误映射）；`commands/remote.rs`（`rpc` 代理 + 本地 `window.*`）；`main.rs` 按模式分支 | `6a61e4c` |
| B3.3-1 | `agent_api::{model,provider,settings}` 下沉；desktop 三个命令文件改薄包装；`server/methods/{model,provider,settings}.rs` + 共享 `params.rs`；协议常量 14 个；`tests/domain_config.rs` | `121900d` |
| B3.3-2 | `memory/persona/prompt` 下沉（22 方法）；`tests/domain_content.rs` | `57385b8` |
| B3.3-3 | `project/project_env` 下沉（16 方法）；`tests/domain_project.rs` | `f37e9c3` |
| B3.3-4a | `skills/tool` 下沉（17 方法）；`tests/domain_skills_tool.rs` | `1c99ed8` |
| B3.3-4b | `toolchain/mcp` 下沉（35 方法）；`tests/domain_toolchain_mcp.rs` | `52c8a54` |
| B3.3-5 | `intent` 19 + `intent_plan` 4 方法；`tests/domain_intent.rs` | `f65ede4` |
| B3.3-6 | `execution/lifecycle/workflow/orchestrate` 24 方法；`tests/domain_execution.rs` | `abb93bb` |
| B3.3-6b | 补 `session.*` 剩余 13 方法；`tests/domain_session.rs` | `3cb637c` |
| B3.4 | `src-ui/src/api/rpc.ts`；五个 api 文件切 `rpc`；`set_window_position` 保留本地 | `6d039a4` |
| B3.5 | `AgentMode` 默认 `Remote`；全量验证；文档同步（设计 §8.8、overview IPC） | `149d808`+ |

### 与计划的偏差

- **未新增 `server/tests/remote_smoke.rs`**：现有 `pipe.rs` 已覆盖「多客户端共享同一
  daemon」「客户端断开后重连」「单例选举」，单开一个冒烟文件只是重复。改为在
  `pipe.rs` 的握手断言里补 `pid > 0`，验证新增字段。
- **命名管道 spawner 的失败处理**：握手不兼容时按「杀进程 → 等管道消失 → 重新
  拉起」重试，最多 3 轮；`pid == 0`（旧 daemon 不报告）或 `busy == true` 时直接
  报错，不做猜测性替换。
- **`Local` 模式的定位变化**：`B3.4` 之后前端只走 `rpc`，而 `Local` 不托管
  `RemoteState`，因此 `AGENT_MODE=local` 仅供后端调试，界面不可用。`Local` 的
  删除仍在 B4。
- **打包 `externalBin` 推迟**：开发期按「与 `agent.exe` 同目录」定位
  `agent-server.exe`，找不到时显式报错。`tauri.conf.json` 的
  `bundle.externalBin` 尚未配置，`tauri build` 产物路径未验证，列入 B5 打包任务。
- **批次 1 实际是 14 条命令，不是 20**：`crates/desktop` 没有独立的 `config`
  命令文件，`config` 只是 `AppConfig` 类型模块（无 IPC 命令）；批次 1 实为
  `model` 6 + `provider` 6 + `settings` 2。后续批次数量若有同类偏差，以代码
  盘点为准。
- **`intent_plan` 实为 4 条命令不是 5**：源码只有 `decompose_message` /
  `update_plan_step` / `remove_plan_step` / `cancel_plan`，未虚构第 5 条。
- **`toolchain::get_version_managers` / `install_manager_tool` 无 `&AppState`**：
  原命令本就不接 `State`，与 `skills::list_skill_agents` 一致保留为无状态函数。
- **`session.*` 需单独补 13 条**：协议原先只有 create/list/send/cancel 四个常量，
  用户实际使用的会话 CRUD、消息读取、回合日志方法在批次 6 之后单独补齐（6b）。
  `set_window_position` 仍由 desktop 本地处理，不进入协议。
- **补齐协议测试与格式**：`crates/protocol/tests/initialize.rs` 缺 `pid` 字段（B3.2
  加字段时漏改），已在全量验证时修正；新增的 api/server 文件统一 `rustfmt`。

### 验证记录（B3.5）

| 检查 | 结果 |
|---|---|
| `cargo test --workspace --all-targets` | 全绿（含 api 99 / features 138 / desktop 137 / server 各域测试） |
| `cargo make server-build` | `Finished dev profile` |
| `cargo tree -p agent-server`/`agent-client`/`agent-api` 含 tauri | 均为 0 |
| `cd src-ui && npx tsc --noEmit` | 通过 |
| `cd src-ui && npm run build` | `✓ built` |
| `cargo fmt --check` | 仅剩历史文件 diff（`crates/agent` 等），新增文件已格式化 |

**待用户执行**：桌面冒烟（普通终端，WebView2 沙箱限制）：首次拉起 daemon、流式回合、
关窗后 daemon 存活与 `since_seq` 补齐、双窗口共存、`Busy`（1001）提示。
