# 项目架构总览

> 本文是当前 Agent 桌面应用架构的**总入口**，以现有代码为准，覆盖 daemon 拓扑、crate 分层、核心运行时、回合引擎、任务模式、澄清、子代理、能力装配、工具审批、LLM、记忆、工作区/Git、MCP/技能、生命周期/概览/工作流、可观测性与前端。
>
> 相关文档：
> - [AGENTS.md](../AGENTS.md)：动代码前必读的硬约束
> - [docs/agents/architecture.md](agents/architecture.md)：架构细则（技术栈、Rig、工具、数据库等按需加载版本）
> - [docs/agents/code-style.md](agents/code-style.md)：代码风格与无注释约束
> - [docs/agents/business.md](agents/business.md)：业务域与流程裁决
> - [docs/agents/traps.md](agents/traps.md)：构建环境长尾坑
> - [docs/code-notes/README.md](code-notes/README.md)：按模块归档的代码说明

## 1. 系统定位

Agent 是一个本地优先的 AI 编码代理桌面应用，当前由两个进程组成：

- **桌面客户端 `agent`**（`crates/desktop`，Tauri 2.x + React 19）：瘦客户端，只负责窗口、WebView 前端、一个通用 `rpc` 转发命令、窗口拖拽与事件转发；带子命令时同一二进制可走 CLI（如 `agent toolchain status`）。
- **常驻守护进程 `agent-server`**（`crates/server`）：真正持有 SQLite、ProviderRegistry、ToolRegistry、Skills、Memory、Persona、MCP、Toolchain、Lifecycle、Clarification、Prompt/Agents 目录与后台任务，通过 JSON-RPC 2.0（NDJSON 帧）向客户端提供服务；传输支持 `--stdio` 或 `--pipe <NAME>`。

设计原则：

1. **进程边界即 crate 边界**：桌面壳不直接碰数据库与业务逻辑；业务装配收敛在 tauri-free 的 `crates/api`。
2. **单一装配根 `AppState`**：所有运行时服务挂在 `AppState`，以 `Arc`/`Arc<Mutex<...>>` 共享。
3. **事件驱动**：服务端事件经 `EventSink` 带单调 `seq` 广播，客户端按游标去重与补发。
4. **配置与目录分层**：`data_dir`（DB、worktree、shell 日志）、`config_dir`（`config.json`、全局 agents/prompts、memory 文件）、`resource_dir`（资源定位）分离。
5. **代码零注释**：说明集中在 `docs/`（本文件、`docs/agents/`、`docs/code-notes/`），守卫脚本禁止任何代码/配置注释。

## 2. 进程与部署拓扑

```mermaid
flowchart LR
    subgraph Desktop["桌面进程 agent (Tauri 2)"]
        UI["React 前端<br/>Zustand store slices"]
        RPC["Tauri command: rpc"]
        PUMP["事件泵 EventCursor<br/>rpc 返回值 / remote.rs"]
        WIN["窗口控制 / 拖拽<br/>window.set_window_position"]
        FWD["app.emit(topic, payload)"]
        UI -->|"invoke('rpc', {method, params})"| RPC
        PUMP --> FWD --> UI
        UI --> WIN
    end

    subgraph Daemon["常驻进程 agent-server"]
        PIPE["本地 IPC<br/>--pipe NAME 或 --stdio"]
        CONN["connection::serve_stream<br/>每行一个 JSON-RPC 帧"]
        SERVER["Server::handle<br/>dispatch 到 api 模块"]
        SINK["ProtocolEventSink<br/>seq + 最近 2000 条历史"]
        HUB["BroadcastWriter<br/>有界 outbox 1024/连接"]
        STATE["AppState<br/>DB / Providers / Tools / Services"]
        BG["后台任务<br/>Turn / Subagent / Watchers / Shell"]
        PIPE --- CONN --> SERVER --> STATE
        STATE --> SINK --> HUB --> PIPE
        STATE --- BG
    end

    RPC -->|"JSON-RPC request"| PIPE
    PIPE -->|"JSON-RPC response / event 帧"| PUMP
```

### 2.1 传输与握手

| 项 | 行为 |
|----|------|
| 传输选择 | `agent-server --stdio`（stdin/stdout）或 `--pipe <NAME>`（本地 IPC） |
| 本地 IPC | `interprocess` 统一抽象：Windows 命名管道（默认 `\\.\pipe\agent-<user>`）；Linux/macOS Unix 域套接字（优先 `$XDG_RUNTIME_DIR`，权限 `0600`，正常退出 unlink，崩溃残留启动时探测回收） |
| 帧格式 | 每行一条 JSON-RPC 2.0 消息（request / response / error / event 通知），由 `crates/protocol` 编解码 |
| 初始化 | 客户端先发 `initialize`（协议版本、client version、可选 `since_seq`），服务端返回 `protocol_version`、`server_version`、`pid`、`busy`、`last_seq` 等 |
| 事件补发 | 事件泵先 `subscribe()`，再用 `since_seq` 握手补发握手窗口内事件；客户端 `EventCursor` 按 `seq` 去重、检测缺口 |
| 慢客户端 | 每连接 outbox 有界 `1024`，溢出断开慢客户端，避免阻塞其他连接 |
| 并发 | 连接读循环每收到一帧就 spawn 一个任务处理，请求可并发；读侧 EOF 直接中止已派发任务，不等待自然完成 |
| 优雅退出 | `--pipe` 收到 Ctrl-C 后 `serve_with_shutdown` 回收连接与 pipe；daemon 退出前取消所有后台任务并 kill 所有托管 shell 进程 |

### 2.2 桌面端连接流程（`crates/desktop/src/app/remote.rs`）

1. 启动时若存在 CLI 子命令，直接走 CLI 分支、不开窗口。
2. 否则安装 WebView 守卫，构造 `Paths`，`RemoteState::connect_blocking` 连接默认 pipe。
3. 连接失败则拉起同目录 `agent-server` 并重试连接（约 100 次 × 100ms）。
4. 三次 `initialize` 握手：协议不兼容且非 busy 时杀掉旧 daemon 进程重启；busy 时提示用户关闭旧窗口；`pid` 缺失时要求手动重启。
5. 建立事件泵：先订阅广播，再 `initialize(since_seq)` 补发；`Lagged` 时记录并重新按 `last_seq` 补发。
6. 服务端事件帧到达后 `app.emit(topic, payload)` 给前端；前端 `listen()` 用法保持不变。监听必须在 `send_message_stream` 之前注册，避免丢流式事件。
7. `desktop` 仅注册两个 Tauri 命令：`rpc` 与 `set_window_position`。

### 2.3 服务端启动与生命周期

`crates/server/src/main.rs`：

```text
解析参数 paths(data/config/resource)
  → 创建 LineWriter（stdio: StdoutLineWriter；pipe: BroadcastWriter hub）
  → ProtocolEventSink（历史容量 2000）
  → AppState::new_shared(sink, paths)
  → spawn_agents_watcher() / spawn_prompts_watcher()
  → spawn bootstrap（除非 AGENT_SERVER_NO_BOOTSTRAP；pipe 默认启用，stdio 需 --bootstrap）
  → Server::new(state, sink)
  → serve（connection::serve_stream 或 pipe serve_with_shutdown）
  → 退出：background.cancel_all() + shell_processes.kill_all()
```

`AppState::new` 装配顺序（`crates/api/src/state.rs`）：

1. 打开 `data_dir/agent.db`，加载 `config_dir/config.json`。
2. 创建 `ToolApprovalService` 与 `ClarificationBroker`。
3. 按配置 `resolved_model_configs()` 构建 `ProviderRegistry`（注入审批 gate）。
4. 计算默认工作区：setting `default_workspace` 或 `fallback_workspace_dir(paths)`。
5. 加载 Agents 目录：全局 `config_dir/agents`、项目 `workspace_root/agents`。
6. 创建 PromptStore：全局根 `config_dir`、项目根 `workspace_root`。
7. 创建 `ShellProcesses`（变更时发 `shell_process_changed`）与 `OverviewService`。
8. 构建 `ToolRegistry`：内置工具 + `apply_builtin_enabled(config.enabled_tools)`、工作区根、审批 gate、subagent runner、shell 进程表、overview provider。
9. 创建 `PersonaManager`、`LifecycleManager`、`RuntimeServices`、`McpServerManager`（带 `RuntimeManager`）、`McpOnDemandResolver`。
10. 创建 `MemoryService`，注入 `StateMemoryWriter` 给 `remember` 工具。
11. 创建 `TurnLogBook` / `TurnTraceBook`。

`bootstrap::run` 异步执行（不阻塞 RPC 就绪）：

1. 旧 SQLite `memories` 一次性幂等导出到全局 `memory/MEMORY.md`。
2. 写全局搜索守卫标记文件。
3. 注入默认 Persona（已有则跳过）。
4. `toolchain.detect_all()`（遍历 PATH 与常见安装目录，首跑较慢）。
5. `mcp.connect_all(configs)`（连接失败只记日志，不阻塞）。
6. `lifecycle.load_config()`。
7. 归档检查 `run_archive_check`。

### 2.4 事件主题

事件帧结构：`{ topic, seq, session_id?, turn_id?, payload }`。主要主题：

| 主题 | 来源 | 用途 |
|------|------|------|
| `stream_chunk` | `session/harness.rs`、`ui.rs` | 流式输出、阶段 phase、工具调用/结果状态、最终 done |
| `execution_log` | `session/harness.rs` 等 | 执行日志条目（步骤、级别、消息） |
| `session_log` / `session_log_done` | `state.rs` TurnLogBook | 回合日志增量与落盘完成 |
| `llm_trace` | `state.rs` TurnTraceBook | 每次 LLM 子调用留痕 |
| `debug_messages` | `session/turn.rs` | 本轮组装后的完整消息快照 |
| `subagent_report` | `subagent_runner.rs` | 子代理结果回到父会话 |
| `task_state_updated` / `task_mode_chosen` | `task_runtime.rs` | 任务状态与模式持久化/自动选择 |
| `clarification_request` | `agent_engine::clarify` | 向界面请求澄清 |
| `tool_approval_request` / 审批相关 | `tools/approval.rs` | 工具人工确认请求与结果 |
| `prompt_catalog_updated` | `state.rs` | Prompt 覆盖写入/重置 |
| `shell_process_changed` | `tools/shell_process.rs` | 后台 shell 进程列表变化 |
| `branch_merged` | `workspace/git` 与生命周期 | 分支合并记录（概览更新信号） |
| `install_progress` | `toolchain` API | 运行时安装进度 |

## 3. Crate 架构

### 3.1 依赖分层

```mermaid
flowchart BT
    core["core<br/>agent-core"]
    protocol["protocol<br/>agent-protocol"]
    llm["llm<br/>agent-llm"]
    runtime["runtime<br/>agent-runtime"]
    agent["agent<br/>agent-engine"]
    features["features<br/>agent-features"]
    api["api<br/>agent-api"]
    client["client<br/>agent-client"]
    server["server<br/>agent-server"]
    desktop["desktop<br/>包名 agent"]

    llm --> core
    runtime --> core
    agent --> core
    agent --> llm
    agent --> runtime
    agent --> protocol
    features --> core
    features --> llm
    features --> runtime
    features --> agent
    api --> protocol
    api --> core
    api --> llm
    api --> runtime
    api --> agent
    api --> features
    client --> protocol
    server --> api
    server --> core
    server --> features
    server --> protocol
    desktop --> api
    desktop --> client
    desktop --> core
```

> 只允许上层依赖下层（详见根 `AGENTS.md`）；`core`、`protocol` 是叶层，`llm` 与 `runtime` 互不依赖，`client` 只依赖 `protocol`，`server` 不依赖 `desktop`。

### 3.2 各 crate 职责

| crate | 包名 | 职责与主要模块 |
|-------|------|----------------|
| `crates/core` | `agent-core` | 领域基础：`db`（SQLite repository/models/migrations）、`events`（EventSink）、`ipc`（StreamChunk/ToolCallEvent 等）、`clarify`（澄清领域类型）、`task_mode`、`prompts`（内置 Prompt、覆盖、frontmatter、ids）、`llm_trace`、`workflow_models`、`workflow_scanner`、`tool_names`、`keychain`、`util`（`truncate_chars` 等）、`error` |
| `crates/protocol` | `agent-protocol` | 协议契约：`jsonrpc` 信封与编解码、`events`（EventFrame、ExecutionLogEntry 与事件常量）、`initialize`（握手类型与默认 pipe 名）、`methods`（全部 RPC 方法名常量），`PROTOCOL_VERSION = 1` |
| `crates/runtime` | `agent-runtime` | 本地运行时与项目环境：`toolchain`（RuntimeManager、detector、installer、version resolver、alias、manager adapter、签名源等）、`project_env`（BoundProject 扫描/同步/需求解析） |
| `crates/llm` | `agent-llm` | LLM 适配：`catalog`（12 个 ProviderSpec 数据驱动）、`model`、`provider`（ProviderRegistry/ProviderBox/ApprovalGate/ToolPolicy）、`rig`（Rig v0.46 适配与流式/工具调用/结构化抽取）、`prompt`（系统提示 composer）、`tool_policy`、`util` |
| `crates/agent` | `agent-engine` | Agent 引擎：`fast_loop`（ToolLoop、CancelToken、StreamEvent、SegmentEnd）、`agents_catalog`（AgentDef、内置 profile、输出协议）、`clarify`（ClarificationBroker）、`tools`（registry/aliases/gates、审批、ask_user、subagent、todo_write、plan_dag、task executor、shell 控制与进程表、fetch/now/remember/project_overview/toolchain_status、rig_tools 适配）、`overview`、`search`、`workflow`、`orchestrator` |
| `crates/features` | `agent-features` | 业务能力：`agents`（Markdown 定义发现/校验/存储/监听）、`prompts`（覆盖 watcher）、`persona`（PersonaManager + 默认种子）、`memory`（file/mcp provider）、`mcp`（连接管理、工具包装、配置）、`skills`（外部 `skills` CLI 封装、市场、遗留导入）、`workspace`（git、tree、search、indexer、watcher）、`overview`（指纹、facts、profile store）、`session/lifecycle`（标题、摘要、归档、压缩）、`workflow`（PipelineEngine、StepRunner、scanner）、`file_watch` |
| `crates/api` | `agent-api` | tauri-free 装配根与 RPC 实现：`state`（AppState/Paths/TurnLogBook/TurnTraceBook/TurnGuard）、`config`、`bootstrap`、`session`（turn/harness/prompt/lifecycle/mod）、`turn_harness`、`task_runtime`/`task_protocol`/`todo_runner`/`dag_runner`、`clarification`、`subagent_runner`、`prompt_registry`、`provider`/`model`、`tool`、`memory`、`persona`、`mcp`、`skills`、`toolchain`、`project`/`project_env`、`overview`、`lifecycle`、`workflow`、`agents`、`settings`、`blocking`、`ui` |
| `crates/client` | `agent-client` | 传输无关 JSON-RPC 客户端：`Client`、`Transport`（stdio/pipe）、请求-响应匹配、事件广播订阅、`initialize`、`last_seq` |
| `crates/server` | `agent-server` | daemon 二进制：参数解析、transport、`connection::serve_stream`、`dispatch::Server`（方法路由到 `agent_api`）、`sink`（ProtocolEventSink/BroadcastWriter/StdoutLineWriter）、`pipe` 监听与关闭 |
| `crates/desktop` | `agent` | Tauri 瘦客户端：`main.rs`（CLI 或 Tauri 启动、仅注册 `rpc` 与 `set_window_position`）、`app/remote.rs`（daemon 拉起、握手、事件泵）、`app/commands`、`webview_guard`、前端 `frontend/` |

### 3.3 常见扩展点

| 能力 | 修改位置 |
|------|----------|
| 新 RPC 方法 | `crates/protocol/src/methods.rs` 加常量 → `crates/server/src/dispatch.rs`（或对应分发表）路由 → `crates/api/src/` 实现 → 前端 `api/*.ts` 封装 |
| 新内置工具 | 在 `crates/agent/src/tools/` 实现并接入 `ToolRegistry::new()`；优先复用 `rig-tools`；`crates/core/src/tool_names.rs` 补名称 |
| 新 Provider | `crates/llm/src/catalog.rs` 的 `PROVIDER_SPECS` + `ClientKind`；`crates/llm/src/rig.rs` 的 client 构造；必要时更新 `crates/desktop/tauri.conf.json` 的 CSP `connect-src` |
| 新 Prompt | 在 `crates/core/src/prompts/builtin/` 加 Markdown，并注册到 `BUILTIN_SOURCES` 与 `ids.rs`；覆盖文件按同 id 生效 |
| 新 Agent 定义 | 内置 profile 或用户在 `<config>/agents` / `<workspace>/agents` 放 Markdown 定义；watcher 热更新 |
| 新前端页面/状态 | `frontend/src/components/` + `store/*Slice.ts` + `api/*.ts`；`App.tsx` 的 `currentView` 分发 |

## 4. 核心运行时与持久化

### 4.1 AppState 服务表

| 字段 | 类型/服务 | 作用 |
|------|-----------|------|
| `paths` | `Paths { data_dir, config_dir, resource_dir }` | 目录分层 |
| `events` | `Arc<dyn EventSink>` | 事件出口（daemon 下为 ProtocolEventSink） |
| `db` | `Arc<Mutex<Database>>` | SQLite 连接与 repository |
| `config` | `Arc<Mutex<AppConfig>>` | `config.json` 读写 |
| `providers` | `Arc<Mutex<ProviderRegistry>>` | 模型 provider 注册表与懒构建 |
| `tools` | `Arc<Mutex<ToolRegistry>>` | 工具注册、启用、MCP 注册 |
| `skills` | `Arc<SkillsService>` | `skills` CLI 调用（列表/安装/更新/市场/遗留导入） |
| `memory` | `MemoryService` | file/mcp 记忆 provider |
| `persona` | `PersonaManager` | Persona CRUD、项目绑定、解析 |
| `mcp` | `Arc<McpServerManager>` | MCP 连接、工具注册、日志、统计 |
| `tool_resolver` | `Arc<dyn ToolResolver>` | 按需解析（含 MCP on-demand） |
| `toolchain` | `RuntimeServices` | RuntimeManager、安装器、版本缓存 |
| `lifecycle` | `LifecycleManager` | 标题/摘要/自动归档/配置 |
| `approval` | `Arc<ToolApprovalService>` | 工具审批请求与等待 |
| `clarification` | `Arc<ClarificationBroker>` | 澄清请求 broker |
| `turn_logs` | `Arc<TurnLogBook>` | 回合占位、取消令牌、事件、日志持久化 |
| `llm_traces` | `Arc<TurnTraceBook>` | LLM 子调用留痕缓冲与持久化 |
| `agents` | `Arc<RwLock<Arc<AgentCatalog>>>` | Agent 定义目录（热加载） |
| `agents_project_root` / `agents_global_root` | `PathBuf` | Agents 监听根 |
| `background` | `Arc<BackgroundRuns>` | 子代理后台任务表 |
| `shell_processes` | `Arc<ShellProcesses>` | 后台 shell 进程管理 |
| `prompts` | `PromptStore` | PromptCatalog 快照（热加载） |
| `prompts_global_root` / `prompts_project_root` | `PathBuf` | Prompt 覆盖根 |
| `overview` | `Arc<OverviewService>` | 项目概览生成/缓存 |
| `watchers` | 内部句柄表 | Agents/Prompts 文件监听停止 |

### 4.2 配置（`config.json`）

`AppConfig` 字段（`crates/api/src/config.rs`）：

- `providers: Vec<ProviderConfig>`：`id/name/client?/api_key/base_url/headers/enabled/models(Vec<CachedModel id,name,context_window>)/models_fetched_at`；`client` 覆盖默认路由。
- `default_model: Option<ModelRef { provider, model_id }>`。
- `enabled_tools: Vec<String>`：内置工具启用名单（默认含 read/write/edit/search/list/shell/delete/move/fetch/now/project_overview/remember）。
- `mcp_servers: Vec<McpServerConfig>`：MCP 服务器与每工具确认策略、启动策略。
- `workflow_vars` / `workflow_secrets`：工作流模板变量与密钥。
- `runtime_install_dir` / `download_proxy` / `active_managers` / `runtime_defaults`：工具链安装与版本管理器。
- `harness: HarnessAppConfig`：`per_segment_turns`（默认 40）、`max_segments`（5）、`total_turns`（200）、`wall_time_limit_secs`（0=不限）。
- `memory: MemoryConfig`：`file` 或 `mcp` 等。
- `schema_version`（当前 6）；旧 `models` 字段通过 `de_legacy_models` 兼容反序列化。
- API key 解析支持 keychain（`resolve_provider_key`）回退到配置值。

### 4.3 SQLite 数据模型

数据库位置：`data_dir/agent.db`（默认 `dirs::data_dir()/agent/agent.db`）。`migrate_tables()` 增量迁移：重建 `sessions` 加列/删列、删旧索引/表。当前核心表：

| 表 | 作用/关键列 |
|----|-------------|
| `projects` | 项目：`id,name,path,created_at,updated_at` |
| `sessions` | 会话：`id,title,model_id,provider,system_prompt,persona_id,config,title_source,archived,mode,project_id,parent_session_id,agent_id,kind,task_mode,subagent_brief,base_branch,base_commit,branch,worktree_path,created_at,updated_at` |
| `messages` | 消息：`id,session_id,role,content,tool_calls,tool_call_id,tool_name,tokens,created_at` |
| `settings` | 键值设置：`default_workspace`、`request_ctx:<session_id>`、`legacy_memory_exported` 等 |
| `system_prompts` | 旧式会话系统提示（UI 管理，与 PromptCatalog 并存） |
| `workflow_runs` | 工作流运行记录：`id,workflow_name,status,step_results,error,started_at,finished_at` |
| `runtime_version_cache` | 运行时可安装版本缓存 |
| `bound_projects` | 绑定的本地项目及其环境需求/同步状态 |
| `personas` / `persona_projects` | 虚拟人设定与项目绑定（`auto_select`） |
| `session_summaries` | 会话摘要区间（`message_start_id/message_end_id/key_points/token 计数`） |
| `clarification_sessions` | 澄清轮次持久化：`session_id,turn_id,original_content,phase,round,max_rounds,candidates_json,answers_json,resolved_json` |
| `session_turn_logs` | 回合日志：`turn_id,session_id,status,path,question,model_id,persona_name,started_at,finished_at,total_ms,entry_count,entries_json` |
| `session_task_state` | 会话当前任务态（单行/会话）：`session_id,mode,payload,updated_at` |
| `session_llm_traces` | 每次 LLM 子调用完整留痕：`turn_id,session_id,seq,stage,round,model_id,started_at,elapsed_ms,request_tokens,response_tokens,request_json,response_json` |

历史清理：`memories`（及 FTS）不再读写，旧库若存在仅用于首启导出；`execution_plans*`、`intents`、`intent_domains`、`resource_scopes` 等旧意图/执行计划表与相关 `sessions` 列在迁移时删除。旧会话恢复有 `recover_sessions_old` 兜底。

### 4.4 会话创建与 Git 绑定

- 创建会话必须绑定 `project_id`；项目根必须是已初始化 Git 仓库（先 `project.git_init`）。
- 取当前分支 `base_branch` 与 `base_commit`，创建分支 `ai/<session_id>` 与 worktree `data_dir/worktrees/<project_id>/<session_id>`；DB 写入失败时回滚删除 worktree 与分支。
- 会话字段 `kind`：`primary`（普通会话）或 `subagent`（子代理会话）；`mode` 默认 `chat`。
- 列表默认过滤 `subagent` 与已归档会话；`list_child_sessions` 返回子会话并附 `running` 状态。
- 归档只读：`archived=true` 后 `prepare_turn` 直接拒绝发送。

## 5. 协议层

### 5.1 JSON-RPC 帧与事件

- `crates/protocol/src/jsonrpc.rs`：request（`id, method, params`）、response（`id, result/error`）、event（`EventFrame { topic, seq, session_id?, turn_id?, payload }`）；`decode` 容错非法行。
- `crates/protocol/src/events.rs`：`SHELL_PROCESS_CHANGED`、`BRANCH_MERGED`、`ExecutionLogEntry`。
- `crates/protocol/src/initialize.rs`：协议版本、客户端版本校验、`busy` 判定、默认 pipe 名。
- 服务端 `ProtocolEventSink` 为事件分配全局递增 `seq` 并保留最近 `2000` 条；`BroadcastWriter` 分发给所有连接（stdio 为单连接 stdout）。

### 5.2 RPC 方法域（`crates/protocol/src/methods.rs`）

| 域 | 代表方法 |
|----|----------|
| 握手 | `initialize` |
| 会话 | `session.create_session/list_sessions/list_children/send_message_stream/send_message/cancel/get_session/delete_session/archive_session/git_status/delete_preflight/update_session_title/update_session_model/update_session_config/update_session_task_mode/get_session_task_state/clear_session/get_messages/get_request_context/get_session_turn_logs/get_session_turn_log/get_session_llm_traces/get_session_llm_trace` |
| 模型/Provider | `model.get_models/set_default_model/get_default_model`；`provider.list_providers/setup_provider/update_provider_config/remove_provider/get_provider_models/fetch_models/get_available_models` |
| 记忆 | `memory.get_memory_config/update_memory_config/read_memory_file/write_memory_file` |
| Persona | `persona.create/list/get/update/delete/resolve_persona/bind_persona_project/unbind_persona_project` |
| Prompt | `prompt.create_system_prompt/list_system_prompts/delete_system_prompt/set_default_system_prompt/get_default_system_prompt/list_catalog/save_override/reset_override/reset_all_overrides` |
| 设置/项目 | `settings.update_settings/get_settings`；`project.list_projects/create_project/list_project_files/delete_project/get_project_sessions/get_project_changes/get_project_diff/get_project_tree/search_project_files/read_project_file/get_project_file_pair`；`project.git_status/git_init/git_branches/git_log/git_commit/git_branch_create/git_branch_switch/git_branch_delete/git_pull/git_push` |
| 项目环境 | `project_env.scan_project/add_bound_project/list_bound_projects/remove_bound_project/sync_project` |
| Agents/子代理 | `agents.list_agents/get_agent/save_agent/delete_agent/render_agent/parse_agent`；`subagent.cancel` |
| 技能 | `skills.get_skills_env/list_skill_agents/list_installed_skills/get_skill_content/preview_skill_source/detect_legacy_skills/import_legacy_skills/install_skills/remove_skill/check_skill_updates/update_skills/list_market_top_skills/search_market_skills` |
| 工具/审批/澄清 | `tool.list_tools/toggle_tool/reset_tools/respond_tool_approval`；`clarification.respond/list_pending/get_pending` |
| 进程 | `shell.list_processes/kill_process` |
| 工具链 | `toolchain.list_runtimes/get_cached_runtimes/refresh_runtime/install_runtime/list_available_versions/refresh_version_cache/list_installed_versions/switch_runtime_version/uninstall_runtime_version/open_version_directory/get_runtime_install_dir/set_runtime_install_dir/validate_runtime/get_version_managers/set_active_manager/get_active_manager/install_manager_tool/suggest_runtime_for_command/set_runtime_default/get_runtime_default/resolve_version/check_runtime_updates/detect_path_conflicts/batch_install_runtimes/get_runtime_disk_usage` |
| MCP | `mcp.list_mcp_connections/add_mcp_server/remove_mcp_server/connect_mcp_server/disconnect_mcp_server/restart_mcp_server/get_mcp_server_logs/update_mcp_tool_config/update_mcp_startup_policy/get_mcp_connection_stats` |
| 生命周期/工作流 | `lifecycle.get_session_summaries/force_generate_summary/get_lifecycle_config/update_lifecycle_config`；`workflow.list_workflows/run_workflow/list_workflow_runs/pause_workflow_schedule/resume_workflow_schedule/get_workflow_run_detail/set_workflow_var/delete_workflow_var/list_workflow_vars/set_workflow_secret/delete_workflow_secret/list_workflow_secrets/generate_workflow` |

`crates/server/src/dispatch.rs` 负责方法名到 `agent_api` 函数的映射与参数反序列化（参数统一 `snake_case`）；`crates/desktop/frontend/src/api/*.ts` 负责前端驼峰到 snake_case 的适配。

## 6. 会话与回合引擎

### 6.1 回合生命周期

```mermaid
sequenceDiagram
    participant FE as 前端 ChatArea/store
    participant RPC as server dispatch
    participant T as session/turn.rs
    participant P as session/prompt.rs
    participant H as session/harness.rs
    participant L as ToolLoop (agent-engine)
    participant DB as SQLite

    FE->>RPC: session.send_message_stream(session_id, content, tools_enabled?, persona_id?, turn_id?)
    RPC->>T: send_message_stream
    T->>T: TurnLogBook.reserve(turn_id) 原子占位<br/>失败则 settle_stale_turn 后重试，仍忙返回 Busy
    T->>T: 创建 TurnGuard(Drop 兜底 finish)
    T->>P: prepare_turn
    P->>DB: 读取会话/历史，插入 user message（复用既有 turn 消息）
    P->>P: 系统提示/技能/Persona/任务协议/记忆/上下文压缩/模型与工具解析
    P-->>T: PreparedTurn
    T->>H: execute_harness_streaming
    loop 每个 segment 直到 Finish/Abort/取消
        H->>L: build_tool_loop(segment_turns)；run_stream(model, messages, tools_enabled, allowed_tools)
        L-->>H: StreamEvent 流（Content/ToolCall/ToolResult/Error/TurnLimitReached/Done）
        H-->>FE: stream_chunk / execution_log / session_log
        H->>DB: 落盘 assistant tool_calls 与 tool 结果消息（带 session_id）
        H->>H: 汇总 SegmentSummary → HarnessTracker.on_segment
        alt Continue/Closure/Retry
            H->>H: 用 SESSION_CONTINUATION/CLOSURE/RETRY 模板生成 briefing，追加到下一段消息
        else Finish/Abort
            H-->>T: 最终文本或错误
        end
    end
    T->>DB: 写入最终 assistant 消息，更新回合日志/追踪
    T->>T: spawn_lifecycle_hooks（标题/摘要/归档检查等）
    T-->>FE: session_log_done / stream_chunk(done)
```

关键语义：

- **同会话单活回合**：`TurnLogBook::reserve` 在首个 `await` 前原子占位；`TurnGuard` 在未显式收尾时 Drop 兜底 `finish`。
- **取消**：`session.cancel` 置取消令牌并等待最多 50×10ms；超过则强制标记 `cancelled`。流式/非流式均检查取消标记；取消后发出 `stream_chunk(done, phase=cancelled)`。
- **请求上下文留痕**：流式回合把组装后的 `fast_messages` 序列化写入 setting `request_ctx:<session_id>`，并发出 `debug_messages`；可用 `session.get_request_context` 读取。
- **非流式路径**：`session.send_message` 走同一 `prepare_turn` + `execute_harness_non_streaming`，仍经过 `HarnessTracker`；成功后落库 assistant 消息并触发生命周期钩子。
- **活动回合保护**：归档/删除在活动回合期间被拒绝（由生命周期/回合占位检查）。

### 6.2 提示词与上下文装配（`prepare_turn`）

顺序与规则：

1. **系统提示词**（`resolve_system_prompt`）：
   - 子代理会话优先用 `AgentCatalog` 中对应 `agent_id` 的 `system`；
   - 否则用 `session.system_prompt`（非空）；
   - 否则用 PromptCatalog 的 `session.default`。
2. **技能附录**：子代理若定义了 `skills`，通过 `SkillsService` 渲染 SKILL.md 附录并追加到系统提示词。
3. **Persona 块**（仅主会话）：按 `active_persona_id` / 会话 `persona_id` / Persona 自动解析（项目绑定与关键词）得到 system 块与可选模型覆盖。
4. **任务协议**：`tools_enabled` 时按会话 `task_mode` 取 `task_protocol.common` + `task_protocol.{auto|todo|dag}`。
5. **推理脚手架**：当用户输入字符数 ≥ `800`（`FAST_SCAFFOLD_MIN_CHARS`）时附加 `session.scaffold`。
6. **记忆召回**：调用 `MemoryService::recall`（上限 5 条、超时 10 秒），成功则包裹 `<remembered_context>`，失败/超时降级为无记忆。
7. **历史消息**：`history_messages(messages)` 映射为 Rig 消息序列（含工具调用/结果）。
8. **消息组装顺序**：`system(system_prompt)` → 可选 `system(persona)` → 可选 `system(task_protocol)` → 可选 `system(scaffold)` → 可选 `system(memory)` → 历史消息。
9. **上下文压缩**：`compress_context_if_needed` 依据模型 `context_window` 压缩历史（保留 system 与最近消息，结合 `session_summaries`）。
10. **模型解析优先级**：请求/子代理 `model_override` > Persona 指定模型 > 会话模型 > 配置默认模型 > 可用列表第一个；未注册模型回退下一候选并记录 `skipped_models`（发 execution_log 警告）。
11. **工具范围解析**：
    - 工具总开关 `tools_enabled`（默认 true）；
    - 会话级 `config.enabled_tools` 作为 ceiling（子代理再与 `AgentDef.tools` 取交集）；
    - 实际可用列表再经 `ToolRegistry.active(...)` 与审批策略计算。
12. **工作区解析**：会话 `worktree_path`（目录存在）> 绑定项目路径（目录存在）> setting `default_workspace` > `fallback_workspace_dir`。

### 6.3 Harness 分段循环（`turn_harness.rs` + `session/harness.rs`）

预算默认值来自 `HarnessAppConfig`（可在 `config.json` 覆盖）：`per_segment_turns=40`、`max_segments=5`、`total_turns=200`、`wall_time_limit_secs=0`。

- 每段创建新的 `ToolLoop`（`build_tool_loop`）：`max_iterations = next_segment_turns().clamp(1,100)`；注入工作区、LLM trace 上下文、会话 id、Agent 策略、可见子代理列表、任务工具 extras、取消令牌。
- `consume_segment_stream` 消费 `StreamEvent`，统计轮次、工具失败次数、最后失败原因，落盘工具调用/结果并向前端发 `stream_chunk`/`execution_log`。
- `HarnessTracker::on_segment` 结合 `SegmentSummary` 与耗时给出决策：
  - `SegmentEnd::Failed`：瞬时 provider 错误（`is_transient_provider_error`）且首次、预算未耗尽 → `Retry`（附 `session.retry` 简报）；否则 `Abort`。
  - `HitTurnLimit` → `Continue`（`session.continuation` 简报）。
  - 仍有失败工具且未用过 closure → `Closure`（`session.closure` 简报，一次）；再次出现 → `Continue`。
  - 预算耗尽且未干净完成 → `Finish { completed:false }`，文本由 `build_finish_text` 生成未完成说明（追加到已有输出）。
  - 已完成且无待办 → `Finish { completed:true }`。
- 待办来源：`DbTaskStateStore` 中 `session_task_state.payload` 的未完成 todo 项（`pending_todo_items`）。
- 续跑消息：把上一段最终文本作为 assistant 追加，再用 `next_segment_messages` 把简报作为新的 user/提示注入下一段。

`ToolLoop`（`crates/agent/src/fast_loop.rs`）内部约定：

- 默认最多 10 次模型调用（主流程由 harness 覆盖为分段预算）；参数畸形允许短暂重试，连续失败达到上限终止。
- 工具并发上限 4；同轮 footprint 冲突的调用跳过并回灌原因。
- 流式事件：`Content` / `ToolCall` / `ToolResult` / `Error` / `TurnLimitReached` / `Done`（`Done` 恰好一次，`FinalResponse` 不重复追加）。
- 失败判断依据 `ToolResult.is_error`，不靠字符串前缀。
- 支持按 `ToolPolicy` 做白名单/黑名单/确认规则与审批回调。

## 7. 任务模式与执行器（auto / todo / dag）

`TaskMode`：`auto`（默认）、`todo`、`dag`，存于 `sessions.task_mode`，可经 `session.update_session_task_mode` 切换；`session.get_session_task_state` 返回当前任务态。

- **协议文本**：`task_protocol_text` = `task_protocol.common` + `task_protocol.{auto|todo|dag}`；工具开关关闭时不注入。
- **允许的任务工具**（`allowed_task_tools`）：
  - `auto`：`todo_write`、`plan_dag`、`ask_user`
  - `todo`：`todo_write`、`ask_user`
  - `dag`：`plan_dag`、`ask_user`
- 任务工具仅对**主会话且 tools_enabled** 注入（子代理不注入），通过 `ToolLoop::with_task_extras` 作为额外 `ToolEntry` 提供给模型；它们不在常规工具列表中，但会绕过审批（`ask_user`）或复用同一权限框架。
- **状态持久化**：`DbTaskStateStore` 把 `mode + payload` 写入 `session_task_state`，并发出 `task_state_updated`（以及首次自动模式选择的 `task_mode_chosen`）。
- **`todo_write`**：更新待办清单并持久化；当带 executor 时，`TodoWrite` 触发 `TodoExecutor`（`todo_runner.rs`）按编辑器角色逐项执行未完成项，每项通过 `HarnessNodeExecutor` 运行 `ToolLoop`（受 `RunContext.max_iterations` 与 role steps 限制），限制历史/摘要长度，完成后写回任务状态。
- **`plan_dag`**：校验节点/边（必填 instruction、合法依赖、无环、无旧 intent 字段），持久化 DAG 初始 payload 后调用 `HarnessDagRunner`（`dag_runner.rs`）：
  - 依赖满足的节点可并发调度；
  - 角色由 `AgentCatalog` 解析（找不到时回退内置 profile：planner/explorer/editor/runner/reviewer/researcher 等），角色决定系统提示、模型、工具子集、权限合并（deny 优先）、skills、steps 上限与并发类别（read_parallel / write_serial / exclusive）；
  - `HarnessNodeExecutor` 执行节点时从允许工具中剔除 `todo_write`/`plan_dag`/`ask_user` 防止递归；
  - 节点结果/错误/状态写回 payload（截断上限：节点结果 2000 字、错误 500 字、上游输入 2000 字、单节点摘要 200 字、总摘要 4000 字）。
- **模式与状态的关系**：`auto` 下模型可自行选择使用 todo 或 DAG；一旦选择会通过 `chosen_emitted` 发 `task_mode_chosen` 并记录在 payload 的 `kind`/mode 中，刷新后由 `session_task_state` 恢复；`TodoExecutor`/`HarnessDagRunner` 只在对应模式启用。

## 8. 澄清与人工交互

模型通过 `ask_user` 工具向用户提问，解决发送前信息不足的问题：

- 领域类型（`core/clarify.rs`）：`ClarificationOption { label, description? }`、`ClarificationQuestion { id, header?, prompt, options, multi, allow_freeform }`、`ClarificationAnswer { question_id, selected, freeform? }`、`ClarificationOutcome::{Answered{answers}, Skipped, Cancelled}`、`ClarificationRequestEvent { id, session?, title?, questions, ... }`。
- `ClarificationBroker`（`agent_engine::clarify`）：维护 pending map，每个请求的 resolver 为 `oneshot::Sender`（异步等待）或回调；发出 `clarification_request` 事件；`respond(id, outcome)` 结算对应等待；`pending_for(session)` 供 UI 重放未答请求。
- 限制（`tools/ask_user.rs`）：每回合最多 3 次 `ask_user`、每次最多 6 个问题、每题最多 8 个选项、自由文本最多 2000 字；`bypasses_approval("ask_user")` 避免二次审批。
- RPC：`clarification.respond`（结算）、`clarification.list_pending`（内存 broker 按会话列出）、`clarification.get_pending`（读 `clarification_sessions` 最新未完成记录，返回 question/round/max_rounds）。
- 持久化：`clarification_sessions` 表与 `db/clarification_repo.rs` 支持创建、查询、最新 pending、追加轮次、记录回答、完成/取消、清理陈旧记录（24h 等）；当前运行回合通过 broker 实时交互，仓储用于跨刷新/后续流程恢复。
- 前端：`ClarifyPrompt` / `ClarificationBar` 与 `api/clarification.ts` 展示问题并在提交后调用 `clarification.respond`；同时监听 `clarification_request` 事件恢复进行中的提问。

## 9. 子代理与后台任务

- **Agents 目录**：Markdown 定义（frontmatter + 正文）从全局 `config_dir/agents` 与项目 `workspace_root/agents` 发现、校验、合并（项目覆盖全局），支持 `agents.*` 管理 RPC 与热加载。`AgentDef` 字段：`id, description, mode(primary|subagent|all), model{provider,model,variant?}, system, tools?, skills?, mcp_servers?, permissions[], steps?, hidden, color?, disabled`。
- **内置 profile**（`profile.rs`）：planner（primary）、explorer、editor、runner、reviewer、researcher、default、cot_steps、thinker、critic、mcp_bridge 等；profile 携带 worker kinds、prompt id、工具白名单、输出 schema、并发类别、评审要点、模型层级、最大轮数。`AgentCatalog::builtin_seeds()` 从 PromptCatalog 生成默认 AgentDef。
- **子代理工具 `subagent`**：仅主会话可见（可见子代理 = 非 hidden、非 disabled、非 primary）；参数含 `agent_id, prompt, task_id?, brief?`。
- **`BackgroundRuns`（`api/subagent_runner.rs`）**：
  - 校验 agent 存在且不是 primary-only；
  - 按 `task_id` 复用已有子会话或新建 `kind=subagent` 子会话（`parent_session_id`、`agent_id`、标题 `agent_id · prompt 前 24 字`、模型取 agent 指定或继承父会话、`subagent_brief` JSON）；
  - 后台 spawn 调 `session.send_message_stream(child_id, prompt, tools=true, persona=None)`，完成后向父会话发 `subagent_report { session_id, child_session_id?, content: "[agent_id] 结果/失败" }`；
  - 任务表上限 512，支持 `subagent.cancel`（按 session 取消）与 daemon 退出 `cancel_all()`。
- **子代理提示与预算**：系统提示优先 AgentDef 的 `system`；工具 = 会话 ceiling ∩ AgentDef.tools；Persona 不注入；任务工具不注入；子代理 `steps` 作为每段轮次上限；无嵌套子代理。
- **前端**：`SubagentCard` / `SubagentDetailView` 展示子会话与运行状态；`subagent_report` 到达后刷新消息/子会话列表。

## 10. Prompt Registry、Persona、Agents 与技能

### 10.1 Prompt Registry

- 内置 Prompt 以 Markdown 嵌入 `crates/core/src/prompts/builtin/`，经 `BUILTIN_SOURCES` 解析成 `PromptDoc { id, title, category, description, body, source }`；id 常量集中在 `prompts/ids.rs`（`task_protocol.*`、`session.*`、`role.*`、`planner.*`、`routing.scope`、`workflow.generate`、`overview.*` 等）。
- 来源优先级：内置 < 全局覆盖（`config_dir`）< 项目覆盖（`workspace_root`）。覆盖文件为带 frontmatter 的 Markdown，按 `id` 匹配；非法/空正文覆盖被标为 `invalid` 并保留上一有效版本。
- 查询/编辑：`PromptCatalog` 提供 `get(id)`、`docs()`、`is_invalid(id)`；`prompt_registry` API 提供 `list_catalog`、`save_override`、`reset_override`、`reset_all_overrides`，写入后 `reload_prompts()` 并广播 `prompt_catalog_updated`。
- 热加载：`spawn_prompts_watcher` 监听全局/项目根，变更时替换 `PromptStore` 快照并通知。

### 10.2 Persona

- 表 `personas`（名称唯一、system_prompt、temperature、response_style ∈ concise/verbose/academic、model_provider/model_name、is_default）与 `persona_projects`（项目路径绑定 + auto_select）。
- `PersonaManager`：CRUD、项目绑定、`resolve(content, project_dir?, active_persona_id?)` 返回 `PersonaResolution::{Manual, Auto, Default, None}`；支持 `/persona <name>` 或消息前缀名称触发；无显式指定时按项目绑定与路径关键词推断，再回退默认/首个；`seed_defaults()` 仅在表为空时注入默认种子。
- 回合装配：非子代理会话解析出 Persona 的 system 块、可选模型名与展示名；写入回合元数据。

### 10.3 技能（Skills）

- 技能不是本应用内置工具，而是外部 `skills` CLI（固定版本 `1.7.6`，要求 Node ≥ 22.20）安装的 `SKILL.md` 指令包，检出到各代理目录（如不同 Agent 的技能目录）。
- `SkillsService`（`features/skills`）封装：环境探测、代理目录枚举、已安装列表/详情、市场排行与搜索、安装/移除/更新检查、遗留技能扫描与导入；参数构造在 `args.rs`，输出解析在 `parse.rs`/`list.rs`，`mutation.rs` 解释结果。
- 与回合集成：子代理 AgentDef 可声明 `skills`，`prepare_turn` 用 `render_skill_appendix` 读取并追加到其系统提示；技能管理页只调用 `skills.*` RPC。

### 10.4 Agents 目录热加载

- `features/agents/discovery.rs` 解析 Markdown frontmatter（`id, description, mode, model, system, tools, skills, mcpServers, permissions, steps, hidden, color, disabled` 等）；`store.rs` 负责校验 id 与文件读写；`watch.rs` 监听全局/项目目录并触发 `AgentCatalog` 重建。
- API：`agents.list_agents/get_agent/save_agent/delete_agent/render_agent/parse_agent`。

## 11. 工具系统、审批与 MCP

### 11.1 工具注册表

- `ToolRegistry`（`agent_engine::tools::registry`）保存 `ToolEntry`（`DynamicTool` 包装）、启用状态、来源（`builtin` / `mcp:<server>`）、默认值、别名映射、审批 gate、工作区根、子代理/记忆/概览/后台进程提供者。
- 默认内置工具：
  - `rig-tools` 提供：`read`、`write`、`edit`、`search`、`list`、`delete`、`move`（由 `rig_tools::tool_entries()` 注册，带 annotations/footprint）；
  - 自定义：`shell`、`shell_output`、`shell_kill`、`fetch`（仅 http/https、30s 超时、5MB 上限、HTML 转文本）、`now`（UTC/本地/偏移/unix ms）、`toolchain_status`、`project_overview`、`remember`；
  - 运行时注入：`subagent`（主会话可见）、任务工具（`todo_write`/`plan_dag`/`ask_user`，按模式）、MCP 工具（`server__tool`）。
- 别名（`aliases.rs`）把模型常用别名（如 shell 类、read/write 等）映射到规范名；作用域判断同时比较规范名与别名。
- `catalog()` 输出 `ToolInfo`：名称、描述、参数 schema、启用、`read_only/destructive/open_world` 注解、来源、分类、默认启用；`tool.list_tools/toggle_tool/reset_tools` 管理内置工具开关（`reset` 只重置内置，不动 MCP）。

### 11.2 工具运行时与审批

- `ToolRegistry.tool_runtime_*` 生成带 `ToolMeta` 与作用域 `ApprovalGate` 的运行时；`with_policy` 支持 Agent 定义的 `RunPolicy`（rules 以 action/resource 匹配，`deny` 优先，合并时 deny 不可被覆盖）。
- **审批优先级**（文档约定与实现一致）：
  1. 拒绝名单（policy deny）→ 直接拒绝；
  2. 放行名单（allow）→ 直接执行；
  3. 确认名单（confirm）/ 非白名单调用 → 经 `ApprovalGate` 请求用户确认（等待超时默认 120 秒按拒绝）；
  4. 调用级 footprint：写操作需确认、只读直接执行；
  5. 工具级 `destructive` 注解 → 需确认；否则放行。
- `ToolApprovalService` 发出请求事件并等待前端 `tool.respond_tool_approval`；`ask_user` 等白名单工具绕过审批。
- `ToolRegistry` 的执行路径绑定工作区根与会话 id（shell 后台进程归属会话，记忆写入绑定 provider）。
- 输出：Rig `ToolOutput` 统一转为 `Value`/文本；工具错误通过 `ToolExecutionError` 返回并标记 `is_error`。

### 11.3 Shell 与后台进程

- `Shell` 工具跨平台：Windows 优先 PowerShell（pwsh → powershell → cmd），Unix 用 `sh -c`；每次默认需确认。
- 支持 `background: true` 后台运行，由 `ShellProcesses` 管理（日志目录 `data_dir/shell-logs`，记录 session_id）；`shell_output` 轮询输出、`shell_kill` 终止、`shell.list_processes`/`shell.kill_process` 经 RPC 管理；状态变化发 `shell_process_changed`。
- 应用退出时 `kill_all()` 终止托管进程。

### 11.4 MCP

- `McpServerManager`（`features/mcp`）管理服务器配置、连接、工具注册、日志与统计：
  - 启动 `connect_all`：逐个连接，失败只打日志；支持按需连接（`McpOnDemandResolver` 在工具解析时按配置连接）。
  - 每个 MCP 工具以 `server__tool` 注册，确认策略 `auto_allow` / `confirm_once` / `deny` 及每工具 `ToolConfig`；启动策略控制自动/按需/禁用。
  - 提供连接状态、统计、stderr 日志（`mcp.get_mcp_server_logs`）与重连/重启/断开；工具更新/移除从注册表同步。
  - 记忆系统可选用 MCP provider 调用已连接 MCP 记忆服务器（`{server}__{tool}`，参数映射与 `content_shape`）。

## 12. LLM 层与 Provider 体系

- **Rig v0.46** 是唯一 LLM 基础设施：`rig = "0.46"`（无 provider feature flag），`schemars = "1.2"` 匹配 derive；负责 client → model → 类型擦除为 `DynModel<Completion>`、流式与工具调用、结构化提取（`ExtractorBuilder`，失败时回退 chat JSON 解析）。
- **Provider 目录**（`llm/catalog.rs` 数据驱动 `PROVIDER_SPECS`，12 个）：`openai`、`anthropic`、`google`、`groq`、`deepseek`、`zhipu`、`moonshot`、`siliconflow`、`ollama`、`lmstudio`、`llamacpp`、`opencode-go`。`ClientKind` 决定实际客户端：OpenAI/Anthropic/Gemini/Groq/DeepSeek/Moonshot/Ollama 走同名 Rig 客户端；`opencode-go` 走 `rig::providers::opencode::go_new`（自带会话头）；`zhipu`/`siliconflow`/`lmstudio`/`llamacpp` 等走 `OpenAiCompatible` 并切 base_url（本地服务可不需 key）。
- **`ProviderRegistry`**（`llm/provider.rs`）：按 `ModelConfig` 懒构建 `ProviderBox`（`RigProvider` 包装 `DynModel<Completion>` + 审批 gate）；支持 `prompt`、`chat`、`stream_prompt`、`stream_with_tools`（`StreamingResult`）、`extract_structured<T>`；记录默认模型；模型不可用回退；流式工具调用并发上限 4。
- **配置与选择**：`config.resolved_model_configs()` 把 `providers[].models[]` 展平为 `ModelConfig`（含旧 `models` 兼容迁移）；`ModelRef` 只在可用模型列表内解析；`build_model_config` 解析 keychain API key、provider client 覆盖、headers、base_url、context_window。
- **API key 与 CSP**：`crates/llm/src/catalog.rs` 给默认 base_url；新增 provider 需同步 `crates/desktop/tauri.conf.json` CSP `connect-src`（实际请求主要在 daemon 进程发起，但保留约束）。
- **工具策略**：`ToolPolicy`（allow/confirm/deny 列表）与 `ApprovalGate` 抽象位于 llm/provider 层，供 `Agent` 执行时回调审批；`ToolPolicyHook`/`on_dispatch` 返回 `skip(reason)` 拒绝。
- **Prompt composer**：`llm/prompt/composer.rs` 负责基础消息拼装/上下文窗口裁剪辅助。

## 13. 记忆系统

统一接口 `MemoryProvider`（`recall` / `remember`），`MemoryService` 按 `AppConfig.memory` 选择 provider：

| provider | 存储/检索 | 配置 |
|----------|-----------|------|
| `file`（默认） | 全局 `<config_dir>/memory/MEMORY.md` + 项目 `<workspace>/memory/MEMORY.md`；召回整篇（保尾 4000 字符） | 无 |
| `mcp` | 调用已连接 MCP 记忆服务器的召回/写入工具；参数名/`content_shape` 可映射 | `AppConfig.memory.mcp` |

- 配置每次调用即时读取；RPC `memory.get_memory_config` / `update_memory_config` 读写；`read_memory_file` / `write_memory_file` 读写全局/项目文件。
- 回合召回：`load_memory_prompt` 每轮一次，10 秒超时，失败/超时 warn 降级，成功包裹 `<remembered_context>`。
- 写入：`remember` 工具经 `StateMemoryWriter` 转发当前 provider（无工作区写全局文件）。
- 遗留数据：SQLite `memories` 表保留不删，不再读写；启动时按 setting 幂等导出到全局 `MEMORY.md`。已无 embedding/向量索引。

## 14. 工作区、Git 与运行时工具链

### 14.1 branch-per-session 与归档

- 会话创建即绑定 `ai/<session_id>` 分支与独立 worktree（见 4.4）；回合工作区优先 worktree，工具与 shell 在 worktree 执行。
- `session.git_status` / `project.git_*` 使用 `GitIntegration`（`features/workspace/git`）封装：status/diff/changes、commit、branch 创建/切换/删除、log、pull、push（本地 RPC，不自动执行推送）、worktree 创建/删除、当前分支/head、changed_paths_between、merge_branch 等。
- **归档**（`session.archive_session`）：提交 worktree 脏改动 → 检查主工作区在 base 分支 → 合并会话分支（fast-forward 或 merge commit）；返回 `ArchiveOutcome::{Legacy, NothingToMerge, FastForwarded, Merged, Conflict}`。冲突时回滚主工作区并保留分支/worktree；成功则清理 worktree 与分支、标记 `archived`、记录 `branch_merged` 并通知概览服务。旧会话无 worktree 时走 `Legacy`。
- **删除风险**（`session.delete_preflight`）：报告脏文件、未合并提交、是否有 worktree；`delete_session` 需 force 处理并清理 worktree/分支/DB 行。
- 前端 `SessionGitBadge`、`ProjectGitBar`、`ProjectChangesSection`、`DiffViewer` 展示分支与改动。

### 14.2 项目文件/搜索与环境

- `features/workspace/tree.rs`：目录树（默认深度 4、最多 2000 节点）、文件搜索（默认 50 条，排除规则 `is_excluded_dir`）、读文件（最大 256KB）、`resolve_in_root` 防路径逃逸、文件对比较。
- `workspace/search.rs`、`indexer.rs`：代码索引与语言/依赖识别（供项目概览与环境分析）。
- `file_watch`：目录监听句柄，用于项目/文件变更事件。
- **项目环境**（`crates/runtime/project_env`）：`bound_projects` 表保存绑定项目、自动同步、扫描需求（语言/运行时版本约束）；RPC `project_env.*` 支持扫描、绑定、解绑、同步；`RuntimeServices` 可据此校验/建议运行时。

### 14.3 运行时工具链管理（`crates/runtime/toolchain`）

- `RuntimeManager`：检测已安装运行时（遍历 PATH、安装目录、版本管理器）、安装/切换/卸载/校验、默认版本与活动管理器、缓存版本列表（`runtime_version_cache`）、磁盘占用、更新检查、路径冲突检测。
- `RuntimeInstaller`：从各语言官方源/镜像下载归档并安装（Node、Python、Go、Rust、Java、Deno、Bun、Ruby 等），`sources/*.rs` 提供版本清单与镜像候选，`platform.rs` 生成平台/架构产物名，`http_client.rs` 支持代理与进度回调（`install_progress`）。
- 版本管理器集成：检测 fnm/nvm/volta/pyenv/rustup 等（`manager_detector.rs`），`manager_executor.rs` 调用外部管理器执行安装/切换/卸载；`node_integration.rs` 处理外部 Node 管理器策略。
- 版本切换通过 alias/目录策略，不改系统 PATH；`alias.rs` 管理稳定别名目录。`node_toolchain.rs` 提供 Node 项目工具链推荐与不匹配检测。
- CLI：桌面二进制带子命令时走 `agent toolchain ...`（如 `agent toolchain status`），不启动窗口。

## 15. 生命周期、上下文压缩、概览与工作流

### 15.1 会话生命周期（`features/session/lifecycle`）

回合结束（`spawn_lifecycle_hooks`）异步触发，不阻塞回复：

- **标题生成**（`titler.rs`）：在标题为空/默认时用模型生成短标题并更新 `sessions.title`（`title_source` 标记）。
- **摘要**（`summarizer.rs`）：按消息区间生成 `session_summaries`，供上下文压缩与长会话回忆。
- **上下文压缩**（`compactor.rs` + `compress_context_if_needed`）：按模型 `context_window` 与历史长度压缩较早消息为摘要块，保留 system 与近段消息。
- **自动归档/清理**（`archiver.rs` + `LifecycleManager`）：后台检查过期会话并执行归档；配置 `LifecycleConfig` 可经 `lifecycle.get_lifecycle_config/update_lifecycle_config` 读写，`force_generate_summary` 强制生成摘要。
- 前端 `LifecycleBadge` 展示生命周期状态。

### 15.2 项目概览（`overview`）

- `OverviewService`（`api/overview.rs`）按项目根与分支维护概览 profile：`features/overview` 计算指纹（`fingerprint.rs`，基于 manifest 与关键文件摘要）、收集事实（`facts.rs`，语言/依赖/结构/文档节选），生成五段式概览（`SECTION_NAMES`）并写入 `OverviewStore`（按项目路径/分支持久化）。
- 生成走 PromptCatalog 的 `overview.generate` / `overview.update`（默认使用默认模型，可在构造函数注入 `DefaultOverviewModel`），带冷却时间与失败记录（`record_failure`、`in_cooldown`），变更信号用 `change_signal_for` 判断是否降级为轻量提示。
- 合并事件：归档合并分支时 `on_branch_merged` 更新分支 profile；工具 `project_overview` 读取/触发概览并可带 `OverviewRequest`。
- 失败时返回 `empty_response`/`notice`，不阻塞主流程。

### 15.3 工作流引擎（`features/workflow`）

- **定义文件**：工作流 YAML 由 `workflow_scanner`（`core/workflow_scanner.rs`）扫描（用户目录 `~/.config/agent/workflows/*.yaml` 等），模型由 `WorkflowDef { name, description, trigger, steps }` 表达：
  - `TriggerDef`：`manual`、`cron{schedule}`、`file_watch{path, pattern}`；
  - `StepDef`：`tool_call{tool, params, retry?, on_error?, timeout_seconds?}`、`llm_call{prompt, model_id?, system_prompt?, max_tokens?, temperature?, retry?, on_error?, timeout_seconds?}`、`condition{condition, on_false}`；
  - `RetryConfig{max, delay_seconds?}`；`on_error` 默认 `"fail"`；`on_false` 默认 `"end"`。
  - 模板渲染：`{{ steps.<id>.result }}`、`{{ vars.<key> }}`、`{{ secrets.<key> }}`。
- **执行**（`PipelineEngine`）：最多 50 步；每步发 `StepProgress{step_id,status,duration_ms,error,result_summary}` 进度事件并经事件通道回传；写入 `workflow_runs` 记录（状态、步骤结果、错误、起止时间）；支持工具调用（继承 `ToolRegistry`/resolver 与可选工具白名单）与 LLM 调用（取 ProviderRegistry 默认/指定模型），条件步决定跳转或结束；重试与超时参数化。
- **API**：`workflow.list_workflows`（扫描）、`run_workflow`（执行并汇总结果）、`list_workflow_runs`/`get_workflow_run_detail`（读取 `workflow_runs`）、`set/list/delete_workflow_var` 与 `set/list/delete_workflow_secret`（写 `config.json` 的 `workflow_vars`/`workflow_secrets`，secret 列表只返回 key）、`generate_workflow`（用 `workflow.generate` prompt 通过默认模型生成 YAML 并保存到 `~/.config/agent/workflows/ai-generated-<timestamp>.yaml`）。
- **现状边界**：`TriggerDef`/定时设置已建模，但 `pause_workflow_schedule`/`resume_workflow_schedule` 当前仅记录日志未实现调度器；工作流执行目前由手动 `workflow.run_workflow` 驱动，UI `WorkflowManagerPage` 管理列表、运行记录与变量/密钥。

## 16. 可观测性

- **回合日志**（`TurnLogBook`）：每回合在 `session_turn_logs` 记录 `turn_id/session_id/status/path/question/model_id/persona_name/started_at/finished_at/total_ms/entry_count/entries_json`；实时条目通过 `session_log` 事件推送，结束时 `session_log_done` 并落盘。上限：每回合 200 条、单条 detail 8KB、整份 JSON 512KB（`TURN_LOG_MAX_*`）。日志阶段包括 `route/prepare/question/answer/notice` 等，供 UI `SessionLogPanel`/`Timeline` 展示。
- **LLM 留痕**（`TurnTraceBook` + `session_llm_traces`）：每次 LLM 子调用记录 `turn_id/seq/stage/round/model_id/started_at/elapsed_ms/request_tokens/response_tokens/request_json/response_json`，缓冲后落盘并经 `llm_trace` 事件实时推送给 `LlmTraceTable`；与回合日志大小上限解耦，完整保留原文。
- **请求上下文**：setting `request_ctx:<session_id>` 保存最后一次流式回合组装后的消息快照；`session.get_request_context` 读取；`debug_messages` 事件实时发送。
- **执行日志**：`execution_log` 事件（`ExecutionLogEntry {timestamp, level, step, message, detail?}`）用于前端 `TurnActivity` 等轻量进度展示。
- **调用追踪注入**：`ToolLoop::with_trace(TraceCtx)` 把 `LlmTraceSink` 传入 Rig 调用，`stage` 默认 `execute`。

## 17. 前端架构

### 17.1 入口与视图

- `App.tsx`：顶部自绘标题栏（窗口最小化/最大化/关闭、拖拽移动走 `set_window_position`），左侧 `ModuleBar`，`currentView` 决定主区域：
  - `chat`：`Sidebar` + `ChatArea`（无当前会话时 `WelcomePage`）；有 `activeProjectId` 时右侧附加 `ProjectDetailPanel`；
  - 管理页：`SkillManagerPage`、`McpManagerPage`、`ToolManagerPage`、`AgentsPanel`、`MemoryManagerPage`、`PersonaManagerPage`、`RuntimeManagerPage`、`WorkflowManagerPage`；
  - `settings`：`SettingsPage`（对话/Prompt/Provider/运行时等 Tab）。
- 全局监听：`subagent_report`、`execution_log`、`session_log`、`session_log_done`、`llm_trace`、`task_state_updated`、审批与澄清初始化监听等；事件驱动刷新 store。

### 17.2 API 层

`frontend/src/api/`：

- `rpc.ts`：`invoke('rpc', { method, params })` 的薄封装与统一错误处理；
- `session.ts`：会话、消息、流式发送、任务状态、日志/追踪、模型/会话更新；
- `management.ts`：项目、Git、工具链、MCP、工具、生命周期、工作流、设置等管理 RPC；
- 其他：`agents.ts`、`clarification.ts`、`config.ts`、`prompts.ts`、`shellProcess.ts`、`tauri.ts`（Tauri 事件 `listen` 与 `setWindowPosition`）。前端只把 camelCase 转为后端 snake_case 参数，不承担领域逻辑。

### 17.3 Zustand store 切片

`store/index.ts` 组合以下切片（每个切片维护自身状态与动作）：

`uiSlice`、`sessionSlice`、`streamChunk`（流式增量处理）、`approvalSlice`（工具审批）、`modelSlice`、`projectSlice`、`gitSlice`、`skillSlice`、`mcpSlice`、`memorySlice`、`personaSlice`、`promptSlice`、`runtimeSlice`、`lifecycleSlice`、`shellProcessSlice`、`workflowSlice`；`store/__tests__` 覆盖 git、session、streamChunk、subagent、skill、sessionLog 等关键逻辑。

### 17.4 组件分层

- `components/common`：窗口/布局/通用组件（`Sidebar`、`ModuleBar`、`WelcomePage`、`DirectoryPicker`、`CodeBlock`、`Toast`、`ErrorBoundary`、`ManagerPageLayout`、`scopeLabels`）。
- `components/session`：`ChatArea`、`ChatInput`、`MessageBubble`、`ToolGroupCard`、`ToolApprovalBar`、`ClarificationBar`、`ClarifyPrompt`、`TaskPanel`、`TaskModeSwitch`、`TurnActivity`、`SessionConfigPanel`、`SessionLogPanel`、`LlmTraceTable`、`SubagentCard`/`SubagentDetailView`、`SessionShellProcessBar`、`SessionGitBadge`、`timeline`/`phaseLabel`。
- `components/management`：项目管理（`ProjectDetailPanel`、`ProjectFileTree`、`ProjectGitBar`、`ProjectChangesSection`、`ProjectOutputSection`、`ProjectBindingPanel`、`DiffViewer`、`ProjectSessionInfo`）、技能/MCP/工具/Agents/Memory/Persona/运行时/工作流管理页、`AgentEditDrawer`、`HealthCenter`、`UpdatePanel`、`VersionSelector`/`VersionTimeline`/`VersionCompareDialog`、`LifecycleBadge` 等。
- `components/settings`：`SettingsPage`/`SettingsModal`/`SettingsContent` 与 `tabs/{Conversation,Prompts,Providers,Runtime}`、`PromptCatalogSection`/`PromptForm`、`providerForm`、`ThemeToggle`。
- 样式：TailwindCSS 3 + antd 6 + 自定义紫色主题，深色模式由 `dark` class 控制。

## 18. 测试与质量门

- **入口唯一**：一律 `cargo make <task>`；常用：`cargo make ci`（无代码注释 + fmt + clippy `-D warnings` + tsc + eslint + vitest + workspace Rust 测试 + ui build）、`cargo make docs-check`（无代码注释 + 提示词字面量 + 看板 + change 阶段门）、`cargo make rust-test` / `rust-test-one`、`cargo make ui-test` / `ui-test-one`、`cargo make board-check` / `board-archive`、`cargo make flow-check` / `change-archive <name>`。
- **Rust 测试**：各 crate 的单元/集成测试（`api`、`server`、`protocol`、`client`、`features`、`core`、`desktop` 等 `tests/` 与模块内 `#[cfg(test)]`），覆盖回合 harness、任务模式、工具审批/作用域、PromptCatalog、Agents 发现、记忆、生命周期、daemon 传输与客户端补发等。
- **前端测试**：Vitest + 组件测试（如 `SessionGitBadge.test.tsx`）与 store 测试。
- **代码约束守卫**：`scripts/check-no-comments.mjs` 扫描 `crates/**`、`scripts/**`、根/crate 配置、`.github/**`、`.vscode/*.json`、`.gitignore` 中任意代码/配置注释；`docs-check` 另校验提示词字面量、看板卡与 change 分级产物。
- **流程约束**：有任务看板仓库先建卡再开工；功能变更走 OpenSpec change（`proposal.md` grade + `tasks.md`，standard/large 需 specs，large 需 design.md ≥10 行）；看板卡关联 PRD（`status: approved`）与 change，验收填 `verified: <sha>`；完成后归档卡与 change。

## 19. 不变量与已知边界

### 19.1 必须保持的不变量

- **crate 依赖方向**不得反向（见 3.1）；`client` 仅依赖 `protocol`，`server` 不依赖 `desktop`。
- **代码/配置零注释**；说明写到 `docs/` 或 `docs/code-notes/`；新增脚本只允许 Node `.js`/`.mjs`。
- **禁止按字节截断字符串**，统一用 `core::util::truncate_chars`（中文安全）。
- **不使用 `unwrap`/`expect`**（`clippy.toml` 禁用，`-D warnings` 全 workspace）；前端禁止 `as any`/`@ts-ignore`/`@ts-expect-error`。
- **Rig 约束**：裸 `rig = "0.46"`，`schemars = "1.2"`；provider 无 feature flag；工具失败必须透传 `ToolResult.is_error`。
- **数据库访问参数化**；API key 不硬编码、不打印敏感值；配置与密钥写入走 keychain/配置封装。
- **AI 不主动 `git push`**；本地 commit/merge 为上限。
- **同会话单活回合**；`TurnLogBook.reserve` 必须在首个 `await` 前完成占位。
- **事件 `seq` 单调递增**；客户端按 `EventCursor` 去重/补发；监听先注册再发起请求。
- **工具审批不可绕过**（除显式白名单如 `ask_user`）；策略合并时 `deny` 优先。

### 19.2 已知边界与演进点

- **CLI 与 daemon 共享本地数据库**：桌面二进制带子命令（如 `agent toolchain ...`）直接访问本地数据/目录，不经过 daemon，属于已知限制。
- **同会话单活回合**：发送中再次发送返回 `Busy`；取消超时后强制标记。跨会话可并发。
- **工作流调度器**：`cron`/`file_watch` 触发器与暂停/恢复接口已建模，但定时/文件触发调度尚未接入；当前以手动执行为主。
- **澄清持久化**：`clarification_sessions` 仓储与 `get_pending` 已提供，但当前回合内交互主要走内存 broker；跨进程/重启恢复需要进一步接线。
- **MCP 工具与 Provider 能力**随外部进程/服务可用性变化；连接失败只降级不阻塞启动。
- **技能能力依赖外部 Node `skills` CLI**（Node ≥ 22.20），不满足时技能管理页显示环境缺失。
- **记忆无 embedding**：向量/图谱检索由外部 MCP 服务器或文件语义承担。
- **上下文压缩与摘要**依赖模型上下文窗口配置；缺失 `context_window` 时按默认策略处理。

## 20. 文档索引与阅读路径

| 想了解 | 阅读 |
|--------|------|
| 当前架构总览（本文） | `docs/architecture.md` |
| 硬约束、命令入口、crate 分层摘要 | 根 `AGENTS.md` |
| 架构细则（Rig、工具、数据库、连接语义） | `docs/agents/architecture.md` |
| 代码风格、无注释、类型与依赖约定 | `docs/agents/code-style.md` |
| 业务域、流程裁决、branch-per-session | `docs/agents/business.md` |
| 构建陷阱、Rig 迁移史 | `docs/agents/traps.md` |
| 按 crate/模块的代码说明 | `docs/code-notes/README.md` |
| 历史设计与计划 | `docs/design/`、`docs/plans/` |
| PRD / 规格 / 路线图 | `docs/prd/`、`docs/specs/`、`docs/roadmap/` |
