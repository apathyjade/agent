# 项目结构与架构

> 承接根 [AGENTS.md](../../AGENTS.md) 第 1 段。本文是架构细则，按需加载；代码风格见 [code-style.md](code-style.md)，业务域见 [business.md](business.md)。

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
| `crates/features` | `agent-features` | 业务能力（记忆、工作流、Persona、Skill 等）
| `crates/api` | `agent-api` | tauri-free 装配根（`AppState`/`Paths`）与命令实现 |
| `crates/client` | `agent-client` | 传输无关的 JSON-RPC 客户端（stdio / 本地 IPC） |
| `crates/server` | `agent-server` | 常驻 daemon 二进制（`--stdio` / `--pipe <NAME>`） |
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
消费者（ToolLoop / Lifecycle / Intent / Execution）
  → ProviderBox（prompt / chat / stream_*）        ← 统一适配层
  → RigProvider { DynModel<Completion> }           ← 类型擦除适配器
  → rig::providers::*（client → model → erase）
  + rig::agent / rig::tool / rig::extractor
```

### Provider 映射

12 个 provider 全部经 Rig 驱动：`openai` / `anthropic` / `groq` / `deepseek` / `ollama` / `moonshot` 用同名客户端；`google` → `rig::providers::gemini`；`opencode-go` → `rig::providers::opencode`（`go_new`，请求自带 `x-opencode-session` 会话头）；`zhipu` / `siliconflow` / `lmstudio` / `custom` 复用 `openai` 客户端并切换 base_url（后两者本地、无需 key）。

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

### 进程启动（`AppState::new()`）

1. `config.json` → `ProviderRegistry::new()`，为每个启用的 model 建 `RigProvider`。
2. `MemoryService::new()`：持共享 `ToolRegistry`、配置目录与按需解析钩子，按 `AppConfig.memory` 选 `file` 或 `mcp` provider；并把 `StateMemoryWriter` 注入注册表供 `remember` 工具使用。
3. `IntentRouter::new()`：`LlmClassifier` 从注册表取 `ProviderBox`，走 `prompt` 后解析 JSON。
4. `seed_defaults()`：注入内置人格设定（已填充则跳过）；同时把旧 SQLite `memories` 表一次性导出到全局 `memory/MEMORY.md`（幂等）。

### 版本与陷阱

- **Provider 非 feature-gated**：所有 provider 内置在 rig-core，**没有** `features = ["openai"]` 这类开关，写了会构建失败；正确写法是裸 `rig = "0.46"`。
- **schemars 必须 1.2.x**：`extract_structured<T>()` 要求 T 实现 `schemars::JsonSchema`，版本不符报 `trait ... is not satisfied`。
- **客户端构造不再返回 Result**：`OpenAI::new(key)` / `Anthropic::new(key)` 直接返回客户端，只有 `from_env()` 返回 `Result`；错误边界在 `AgentRunner` 执行时。
- **工具失败看 `ToolResult.is_error`**：转 `ToolResultInfo` 时必须透传该字段，否则失败被当成功上报；不要用字符串前缀判断（全仓无该前缀，是死代码）。
- 0.37 → 0.45 → 0.46 的破坏性升级史见 [traps.md](traps.md#rig-版本迁移历史)。

## Agent 循环（`agent/fast_loop.rs`）

- 每轮最多 10 次模型调用（`max_turns`）；参数畸形允许重试 2 次，连续 3 次终止。
- 工具并发上限 4；同一轮 footprint 冲突的调用跳过并回灌原因。
- 流式事件：`Content` / `ToolCall` / `ToolResult` / `Error` / `Done`（`Done` 恰好一次）；`FinalResponse` 文本不重复追加。
- 记忆注入：system prompt 后插入 `<remembered_context>`。
- **上下文窗口裁剪**：按模型 `context_window` 裁剪历史（保留 system + 最近消息）。

## 工具系统

| 工具 | 默认启用 | 说明 |
|------|----------|------|
| `read` | ✅ | 读文本 / 图片，支持 offset/limit 分页 |
| `write` | ✅ | 整文件写入，自动创建父目录 |
| `edit` | ✅ | 多处精确替换，返回 diff |
| `search` | ✅ | 正则搜索，遵循 `.gitignore` |
| `list` | ✅ | 列目录，支持深度与 glob |
| `shell` | ✅ | 跨平台：Windows 优先 PowerShell（pwsh → powershell → cmd），Unix `sh -c`；每次需确认 |
| `delete` | ✅ | 删除文件（拒绝目录） |
| `move` | ✅ | 移动/重命名文件 |
| `fetch` | ✅ | HTTP GET（仅 http/https，30s 超时，5MB 上限）；HTML 转文本；只读自动放行 |
| `now` | ✅ | 当前时间（UTC / 本地 / 偏移 / unix 毫秒）；只读 |

- 全部来自官方 `rig-tools`；实际启用状态来自 `AppConfig.enabled_tools`，`list_tools` 直接返回注册表状态。
- MCP 工具以 `server__tool` 注册，启用状态由各自服务器配置决定。
- **审批优先级**：拒绝名单 → 放行名单 → 确认名单 → 调用级 footprint（写需确认、只读直执行）→ 工具级 `destructive` 注解 → 放行；等待超 120 秒按拒绝。
- **技能不在表中**：技能是 SKILL.md 指令包，由外部 `skills` CLI 装到各代理目录，**不**注册为本应用工具；技能管理页只调 `skills list --json`。
- **测试**：各 crate 的 `tests/` 目录（`api`、`server`、`protocol`、`client`、`features`、`core`、`desktop`），由 `cargo make rust-test` 统一跑整个 workspace。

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
- **迁移**：`migrate_tables()` 增量执行（加列 / 重命名）
- **表**：`bound_projects`、`execution_plan_steps`、`execution_plans`、`messages`、`persona_projects`、`personas`、`projects`、`runtime_version_cache`、`session_summaries`、`session_turn_logs`、`sessions`、`settings`、`system_prompts`、`workflow_runs`（旧库遗留的 `memories` / `memories_fts` / `persona_memories` 保留不 DROP，不再读写）

## 服务端连接与取消语义

- **握手补发**：事件泵先 `subscribe()`，再带 `since_seq` 补发握手窗口内事件，客户端按 `EventCursor` 去重。
- **慢客户端保护**：outbox 有界（1024），溢出即断开慢客户端，避免阻塞其他连接；`close()` 幂等并唤醒全部 pending 请求。
- **读侧 EOF**：服务端读侧断开时直接中止已派发的请求任务（不等待其自然完成），用于尽快回收慢/已断开客户端的后台工作；连接关闭采用短超时回收。若未来需要“排空运行中任务再退出”，应在此处增加可配置宽限超时。
- **优雅退出**：daemon 收到 Ctrl-C 后取消后台任务并终止托管 shell 进程；`serve_with_shutdown` 负责回收连接与 pipe 状态。
- **回合生命周期**：`TurnLogBook::reserve` 在首个 `await` 前原子占位（同 `turn_id` 复用），`TurnGuard` 在未显式收尾时 Drop 兜底 `finish`；`session.cancel` 通过取消令牌停止 `fast_loop::run_stream` 与 harness 轮次；活动回合期间归档/删除被拒绝。
