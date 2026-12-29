# 项目结构与架构

> 承接根 [AGENTS.md](../../AGENTS.md) 第 1 段。本文是架构细则，按需加载；代码风格见 [code-style.md](code-style.md)，业务域见 [business.md](business.md)。
>
> **完整架构文档见 [docs/architecture.md](../architecture.md)**（先是主架构与一次对话的完整旅程，再按环节详解：进程拓扑、回合 harness、任务模式、澄清、子代理、Prompt/Persona/Agents、工具审批、记忆、Git/MCP/技能、前端与可观测性，最后附速查表）。本文保留技术栈、crate 表、Rig、工具/MCP/记忆/数据库速查与连接语义。

## 技术栈

| 层 | 技术 |
|----|------|
| 框架 | Tauri 2.x |
| 后端 | Rust（Tokio、reqwest、rusqlite） |
| AI 框架 | **Rig v0.46**（LLM provider、agent、embeddings、extraction） |
| 前端 | React 19 + TypeScript + Vite 5 |
| 状态管理 | Zustand |
| 样式 | TailwindCSS 3 + antd 6 + 自定义紫色主题 |
| 数据库 | SQLite |

## 目录结构

### Workspace crates

| crate | 包名 | 职责 |
|-------|------|------|
| `crates/protocol` | `agent-protocol` | JSON-RPC 信封、NDJSON 帧、方法名常量 |
| `crates/core` | `agent-core` | `AppError`、`EventSink`、IPC 类型、SQLite 存储 |
| `crates/runtime` | `agent-runtime` | 本地工具链与项目环境 |
| `crates/llm` | `agent-llm` | 模型接入、provider 注册、结构化抽取 |
| `crates/agent` | `agent-engine` | Agent 引擎、工具系统、orchestrator |
| `crates/features` | `agent-features` | 业务能力（记忆、工作流、Persona、Skill、Agents/Prompts 目录、MCP、工作区/Git、概览、生命周期等） |
| `crates/api` | `agent-api` | tauri-free 装配根（`AppState`/`Paths`）与命令实现 |
| `crates/client` | `agent-client` | 传输无关的 JSON-RPC 客户端（stdio / 本地 IPC）、共享 daemon 生命周期（ensure/拉起/握手/二进制定位）与 `EventCursor` |
| `crates/server` | `agent-server` | 常驻 daemon 二进制（`--pipe <NAME>`；`--stdio` 仅测试/单进程调试，已有 daemon 时退出码 3） |
| `crates/sdk` | `agent-sdk` | 本机引擎嵌入 SDK：`Engine`/`EngineOptions`/`TurnHandle`，封装工作区初始化、会话创建、流式发送、事件订阅与审批/澄清回应；不依赖 api/server/agent |
| `crates/desktop` | `agent` | Tauri 瘦客户端：连接 daemon、`rpc` 转发、窗口控制；带子命令时走 CLI（`agent toolchain …`） |

依赖方向以根 [AGENTS.md](../../AGENTS.md) 的 crate 分层为唯一权威。

> 拆分前是单 crate 六层布局（`core → runtime/llm → agent → features → app`），现由 Cargo crate 边界强制。历史目录树与分层规则见 `docs/design/2026-11-04-src-tauri-restructure.md`，拆分过程见 `docs/plans/2026-12-03-agent-daemon-split-phase-a.md`。

## IPC 通信

界面默认运行在 **Remote** 模式（`crates/desktop/src/app/remote.rs`）：`desktop` 启动时连接（必要时拉起）常驻 `agent-server`，前端通过 `invoke('rpc', { method, params })` 调一个通用代理，由 `desktop` 转发为 JSON-RPC 2.0 请求；`window.*` 由 `desktop` 本地处理。

- 方法命名 `<domain>.<command>`（如 `session.create_session`），参数 `snake_case`；前端 `api/*.ts` 负责驼峰 → snake_case 映射。
- 命令实现在 tauri-free 的 `crates/api`，协议包装在 `crates/server`；`desktop` 只注册 `rpc` 与 `set_window_position` 两个命令。
- 前端 `listen()` 用法不变：daemon 事件经 `ProtocolEventSink` 广播，`desktop` 订阅后原样 `app.emit(topic, payload)`；流式仍走 `stream_chunk`。**监听必须在 `send_message_stream` 之前完成**（前端 `api/tauri.ts`）。
- 同一二进制兼任 CLI：`agent <子命令>`（如 `agent toolchain status`）只跑命令行、不开窗口；CLI 与 daemon 共享本地数据库属已知限制。
- 本地 IPC 经 `interprocess` 统一：Windows 用命名管道（`\\.\pipe\agent-<user>`），Linux / macOS 用 Unix 域套接字（`$XDG_RUNTIME_DIR` 优先，缺省临时目录，权限 `0600`，正常退出自动 unlink，崩溃残留的陈旧 socket 启动时探测回收）。

## Rig 框架

项目以 **[Rig](https://rig.rs/) v0.46** 作为统一 AI 基础设施层，涵盖 LLM 通信、embeddings、结构化提取。Rig 抽象 20+ provider：客户端（如 `openai::OpenAI`）构造 model，model 擦除为 `DynModel<Completion>`，再由 `rig::agent::AgentBuilder` 组装成 agent。

### 核心依赖

```toml
rig = "0.46"        # 完整 Rig 框架（core + agent 运行时 + 所有 provider）
schemars = "1.2"    # JSON Schema derive（匹配 Rig 内部版本）
```

### 分层

```
消费者（ToolLoop / Lifecycle / Overview / Workflow）
  → ProviderBox（prompt / chat / stream_* / extract_structured）  ← 统一适配层
  → RigProvider { DynModel<Completion> }                          ← 类型擦除适配器
  → rig::providers::*（client → model → erase）
  + rig::agent / rig::tool / rig::extractor
```

### Provider 映射

Provider 规格由 `crates/llm/src/catalog.rs` 的 `PROVIDER_SPECS` 数据驱动（共 12 个：`openai` / `anthropic` / `google` / `groq` / `deepseek` / `zhipu` / `moonshot` / `siliconflow` / `ollama` / `lmstudio` / `llamacpp` / `opencode-go`）：

- `openai` / `anthropic` / `groq` / `deepseek` / `ollama` / `moonshot` 使用同名 Rig 客户端；`google` 走 `rig::providers::gemini`。
- `opencode-go` 走 `rig::providers::opencode::go_new`（请求自带会话头）。
- `zhipu` / `siliconflow` / `lmstudio` / `llamacpp` 走 `OpenAiCompatible` 客户端并切换 base_url（后两者本地、无需 key）。
- `ClientKind` 记录在 `ProviderConfig.client`，可在配置中覆盖默认路由；新增 provider 时同步 `PROVIDER_SPECS`、`ClientKind`、`rig.rs` 构造分支与 `tauri.conf.json` CSP `connect-src`。

### 核心能力

| 能力 | Rust API | 实现位置 |
|------|----------|----------|
| **LLM 对话** | `ProviderBox::prompt()` / `chat()` → `rig::agent::Agent` | `llm/rig.rs` — `RigProvider` |
| **工具调用** | `AgentBuilder::dynamic_tools()` + `rig::tool::DynamicTool`，agent 内部驱动工具循环 | `llm/rig.rs` / `agent/tools/registry.rs` |
| **人工确认** | `AgentHook::on_dispatch` + `ToolPolicyHook`；拒绝时 `DispatchAction::skip(reason)` | `agent/tools/policy.rs` / `approval.rs` |
| **流式传输** | `stream_prompt()` → `BoxStream<Result<String>>`；`stream_with_tools()` → `StreamingResult`（匹配 `StreamEvent::Text` / `FinalResponse` / ToolCall / ToolResult） | `llm/rig.rs` |
| **结构化提取** | `rig::extractor::ExtractorBuilder::<T>::new(model)` — 编译期类型安全 | `llm/rig.rs` — `extract_structured::<T>()` |
| **工具执行** | `ToolLoop` 执行 tool_calls | `agent/fast_loop.rs` — `run()` / `run_stream()` |

### 关键设计决策

- **类型擦除一次**：配置加载时把各 provider 的 `Model<W>` 擦为 `DynModel<Completion>`，所有后端共享一个 `RigProvider`，放进 `Arc<dyn ProviderBox>`；`ProviderBox` 隔离 Rig 类型，Rig 的 `Message`/`DynamicTool` 只出现在适配层与工具层。
- **agent 按请求构建**：`AgentBuilder::new(model.clone()).preamble(..).build()`，preamble 由调用方传入。
- **工具用官方 rig-tools**：内置工具来自 `rig-tools`，自带 annotations 与 footprint；项目只保留注册表、审批与 MCP 包装，`agent/tools/convert.rs` 负责转成 `DynamicTool`。
- **策略在注册表，执行在 Rig**：`ToolRegistry` 管启用状态、别名、来源与审批通道；参数校验、错误语义、工具循环由 Rig 负责。
- **降级**：extraction 失败 → 回退 chat JSON 解析。

### 进程启动（`AppState::new()` 与 `bootstrap::run`）

意图管理已移除（见 `docs/design/2026-12-19-remove-intent-management-design.md`），当前没有 `IntentRouter`；回合统一走会话回合引擎（`crates/api/src/session/`）。

`AppState::new()` 同步装配（`crates/api/src/state.rs`）：

1. 打开 `data_dir/agent.db`，加载 `config.json`，创建审批服务与 `ClarificationBroker`。
2. 按 `resolved_model_configs()` 建 `ProviderRegistry`（懒构建 `RigProvider`，模型选择见 `resolve_turn_model`）。
3. 确定默认工作区，加载 Agents 目录（全局 `config_dir/agents`、项目 `workspace_root/agents`）与 PromptStore（全局 `config_dir`、项目 `workspace_root`）。
4. 创建 `MemoryService`（按 `AppConfig.memory` 选 `file`/`mcp`）并注入 `StateMemoryWriter`；创建 `PersonaManager`、`LifecycleManager`、`RuntimeServices`、`McpServerManager`、`OverviewService`，注入 `ToolRegistry`。
5. 创建 `TurnLogBook` / `TurnTraceBook`。

`agent-server` 启动后（`crates/server/src/main.rs`）：创建传输与 `ProtocolEventSink`，`AppState::new_shared`，启动 Agents/Prompts watcher，异步 `bootstrap::run`：

1. 旧 SQLite `memories` 表一次性幂等导出到全局 `memory/MEMORY.md`。
2. 写入全局搜索守卫标记文件。
3. `persona.seed_defaults()`：仅在 `personas` 表为空时注入默认设定。
4. `toolchain.detect_all()`、`mcp.connect_all(configs)`（失败只记日志）、`lifecycle.load_config()`、归档检查。

完整启动/握手/关停流程见 [docs/architecture.md 的 daemon 总装与启动](../architecture.md#daemon-startup)。

### 版本与陷阱

- **Provider 非 feature-gated**：所有 provider 内置在 rig-core，**没有** `features = ["openai"]` 这类开关，写了会构建失败；正确写法是裸 `rig = "0.46"`。
- **schemars 必须 1.2.x**：`extract_structured<T>()` 要求 T 实现 `schemars::JsonSchema`，版本不符报 `trait ... is not satisfied`。
- **客户端构造不再返回 Result**：`OpenAI::new(key)` / `Anthropic::new(key)` 直接返回客户端，只有 `from_env()` 返回 `Result`；错误边界在 `AgentRunner` 执行时。
- **工具失败看 `ToolResult.is_error`**：转 `ToolResultInfo` 时必须透传该字段，否则失败被当成功上报；不要用字符串前缀判断（全仓无该前缀，是死代码）。
- 0.37 → 0.45 → 0.46 的破坏性升级史见 [traps.md](traps.md#rig-版本迁移历史)。

## Agent 循环（`agent/fast_loop.rs`）

- `ToolLoop` 默认最多 10 次模型调用（`max_turns`），主流程由回合 harness 传入分段预算（默认每段 40 回合、最多 5 段、总 200 回合、`wall_time_limit_secs=0`，可在 `config.json` 的 `harness` 覆盖）；每段 `max_iterations` 收敛到 `1..=100`，子代理受 Agent 定义 `steps` 上限约束。
- 参数畸形允许重试，连续失败达阈值终止；工具并发上限 4；同一轮 footprint 冲突的调用跳过并回灌原因。
- 流式事件：`Content` / `ToolCall` / `ToolResult` / `Error` / `TurnLimitReached` / `Done`（`Done` 恰好一次）；`FinalResponse` 文本不重复追加。
- 记忆注入：system prompt 之后插入 `<remembered_context>`（每次召回 10 秒超时，失败降级）。
- **上下文窗口裁剪**：按模型 `context_window` 裁剪历史（保留 system + 最近消息，结合 `session_summaries` 压缩）。
- **回合 harness**（`api/src/session/harness.rs` + `api/src/turn_harness.rs`）：按段运行 `ToolLoop`；根据 `SegmentEnd`（Completed/HitTurnLimit/Failed）、未完成 todo、失败工具与预算给出 `Continue/Closure/Retry/Finish/Abort`，用 `session.continuation/closure/retry` Prompt 生成下一段简报；详见 [docs/architecture.md 的回合 Harness](../architecture.md#harness)。
- **任务模式**：会话 `task_mode`（`auto`/`todo`/`dag`）通过任务协议与 `todo_write`/`plan_dag`/`ask_user` 工具接入，状态存 `session_task_state`，执行器为 `TodoExecutor`/`HarnessDagRunner`；子代理与 `tools_enabled=false` 不注入任务工具。

## 工具系统

| 工具 | 默认启用 | 来源 | 说明 |
|------|----------|------|------|
| `read` | ✅ | `rig-tools` | 读文本 / 图片，支持 offset/limit 分页 |
| `write` | ✅ | `rig-tools` | 整文件写入，自动创建父目录 |
| `edit` | ✅ | `rig-tools` | 多处精确替换，返回 diff |
| `search` | ✅ | `rig-tools` | 正则搜索，遵循 `.gitignore` |
| `list` | ✅ | `rig-tools` | 列目录，支持深度与 glob |
| `delete` | ✅ | `rig-tools` | 删除文件（拒绝目录） |
| `move` | ✅ | `rig-tools` | 移动/重命名文件 |
| `shell` | ✅ | 自研 | 跨平台：Windows 优先 PowerShell（pwsh → powershell → cmd），Unix `sh -c`；每次需确认；支持后台运行 |
| `shell_output` / `shell_kill` | ❌（旧版迁移配置会自动加入） | 自研 | 后台 shell 输出轮询与终止 |
| `fetch` | ✅ | 自研 | HTTP GET（仅 http/https，30s 超时，5MB 上限）；HTML 转文本；只读自动放行 |
| `now` | ✅ | 自研 | 当前时间（UTC / 本地 / 偏移 / unix 毫秒）；只读 |
| `toolchain_status` | ❌（未列入默认 enabled_tools） | 自研 | 读取项目工具链状态/建议 |
| `project_overview` | ✅ | 自研 | 读取/触发项目概览 |
| `remember` | ✅ | 自研 | 通过 `StateMemoryWriter` 写入当前记忆 provider |
| `subagent` | 运行时注入 | 自研 | 仅主会话暴露可见子代理，派发后台子会话 |
| `todo_write` / `plan_dag` / `ask_user` | 运行时按任务模式注入 | 自研 | 任务工具，见任务模式与澄清；`ask_user` 绕过审批 |

- 内置启用状态来自 `AppConfig.enabled_tools`（`list_tools` 返回注册表状态）；`reset_tools` 只重置内置工具，不动 MCP。
- 其余工具注册在 `ToolRegistry::new()`，均有 `ToolInfo`（含 category、read_only/destructive/open_world 注解、source、default_enabled）；`crates/core/src/tool_names.rs` 集中名称常量。
- MCP 工具以 `server__tool` 注册，启用状态由各自服务器配置决定。
- **审批优先级**：policy 拒绝名单 → 放行名单 → 确认名单 → 调用级 footprint（写需确认、只读直执行）→ 工具级 `destructive` 注解 → 放行；所有工具审批与澄清一律无限等待、不设超时，退出路径仅回应 / `session.cancel` 唤醒 / 发起连接断开 / daemon 退出；等待只占用当前会话；Agent 定义可声明权限规则，合并时 `deny` 优先。
- **技能不在表中**：技能是 SKILL.md 指令包，由外部 `skills` CLI 装到各代理目录，**不**注册为本应用工具；技能管理页只调 `skills.*` RPC。
- **测试**：各 crate 的 `tests/` 目录（`api`、`server`、`protocol`、`client`、`features`、`core`、`desktop`）与模块内单元测试，由 `cargo make rust-test` 统一跑整个 workspace。

## MCP

- 启动时自动连接；连接失败只打日志，不阻塞启动。
- 每个 MCP 工具可配 `auto_allow` / `confirm_once` / `deny`。
- 排查连接问题用 `get_mcp_server_logs` 取 stderr 日志。

## 记忆系统

薄文件记忆 + 通用 MCP 桥，统一接口 `MemoryProvider`（`recall` / `remember`，`features/memory/provider.rs`）。

| provider | 存储/检索 | 配置 |
|----------|-----------|------|
| **`file`**（默认） | 全局 `<config_dir>/memory/MEMORY.md` + 项目 `<workspace>/memory/MEMORY.md`，每轮整篇注入（保尾 4000 字符） | 无 |
| **`mcp`** | 调用已连接 MCP 记忆服务器的召回/写入工具（`{server}__{tool}`），参数名与 `content_shape` 可映射 | `AppConfig.memory.mcp` |

- **配置**：`AppConfig.memory`（`config.json`），每次调用即时读取；`memory.get_memory_config` / `memory.update_memory_config` 读写。
- **上下文注入**：`load_memory_prompt` 每轮调用一次 provider，10s 超时；失败/超时记 warn 并降级无记忆；成功包进 `<remembered_context>`。
- **写入**：`remember` 工具经 `StateMemoryWriter` 转发到当前 provider（无工作区写全局文件）。
- **文件编辑**：`memory.read_memory_file` / `memory.write_memory_file` 读写全局/项目 `MEMORY.md`。
- **旧数据**：不再读写 SQLite `memories` 表（表保留不 DROP）；首启按 setting `legacy_memory_exported` 幂等导出到全局文件。
- **无 embedding**：已移除 `EmbeddingService` 与向量索引；外部系统的 embedding/图谱由 MCP 服务器自行负责。

## 运行时管理

- `RuntimeManager::detect_all()` 首跑较慢（遍历 PATH 与常见安装目录）。
- 版本切换走 alias，不改系统 PATH；`detect_path_conflicts` 检测多版本冲突。

## 数据库

- **位置**：`dirs::data_dir()/agent/agent.db`
- **迁移**：`migrate_tables()` 增量执行（重建 `sessions` 加列/删列、删除旧表/旧索引、旧会话恢复）
- **当前表**：`projects`、`sessions`、`messages`、`settings`、`system_prompts`、`workflow_runs`、`runtime_version_cache`、`bound_projects`、`personas`、`persona_projects`、`session_summaries`、`clarification_sessions`、`session_turn_logs`、`session_task_state`、`session_llm_traces`
- **旧数据**：`memories` / `memories_fts` 旧库若存在保留不 DROP，不再读写（仅首启幂等导出到 `memory/MEMORY.md`）；`execution_plans` / `execution_plan_steps`、`intents` / `intent_domains` / `resource_scopes` 等旧意图与执行计划表及 `sessions` 相关列在迁移时删除。
- 各表字段与职责见 [docs/architecture.md](../architecture.md#database)。

## 服务端连接与取消语义

- **握手补发**：事件泵先 `subscribe()`，再带 `since_seq` 补发握手窗口内事件，客户端按 `EventCursor` 去重。
- **慢客户端保护**：outbox 有界（1024），溢出即断开慢客户端，避免阻塞其他连接；`close()` 幂等并唤醒全部 pending 请求。
- **读侧 EOF**：服务端读侧断开时直接中止已派发的请求任务（不等待其自然完成），用于尽快回收慢/已断开客户端的后台工作；连接关闭采用短超时回收。若未来需要“排空运行中任务再退出”，应在此处增加可配置宽限超时。
- **优雅退出**：daemon 收到 Ctrl-C 后取消后台任务并终止托管 shell 进程；`serve_with_shutdown` 负责回收连接与 pipe 状态。
- **回合生命周期**：`TurnLogBook::reserve` 在首个 `await` 前原子占位（同 `turn_id` 复用），`TurnGuard` 在未显式收尾时 Drop 兜底 `finish`；`session.cancel` 通过取消令牌停止 `fast_loop::run_stream` 与 harness 轮次；活动回合期间归档/删除被拒绝。
- **传输拓扑**：`agent-server --pipe <NAME>`（本地 IPC，pipe 默认启用 bootstrap）是唯一外部入口；`--stdio` 保留给测试与单进程调试（需 `--bootstrap`），启动前探测默认本地端点，已有 daemon 时以退出码 3 退出；`AGENT_SERVER_NO_BOOTSTRAP` 可禁用 bootstrap。桌面端与引擎 SDK 共用 `agent_client::ensure_daemon`（连接/拉起/握手/协议不兼容且非 busy 时重启）；二进制定位顺序为显式路径 > `AGENT_SERVER_BIN` > 同目录 > `PATH`。默认数据/配置目录解析集中在 `agent_core::paths`。详见 [docs/architecture.md](../architecture.md#main-architecture)。
