# 项目架构文档

> **一句话概括**：这是一个本地运行的 AI 编码代理桌面应用。桌面进程负责界面和窗口，常驻后台的 `agent-server` 负责真正干活——调模型、跑工具、读写数据库、管理 Git 工作区。
>
> **怎么读本文**：
> - 第一次接触：看第 1～4 章，大约 10 分钟建立整体印象；
> - 要改某个功能：按目录找到对应的“环节”，每节都按“这一环做什么 → 处理流程 → 关键设计 → 代码入口 → 边界”展开；
> - 查配置、表名、事件名、方法名：直接看第 22～26 章速查。
>
> 相关文档：[AGENTS.md](../AGENTS.md)（硬约束与命令入口）、[docs/agents/architecture.md](agents/architecture.md)（细则速查）、[docs/agents/code-style.md](agents/code-style.md)、[docs/agents/business.md](agents/business.md)、[docs/agents/traps.md](agents/traps.md)、[docs/code-notes/README.md](code-notes/README.md)（按模块代码说明）。

## 目录

**第一部分：主架构**

1. 一分钟看懂这个项目
2. 主架构：进程、分层与数据
3. 一次对话的完整旅程
4. 术语小抄

**第二部分：分环节详解**

5. 环节 1：桌面端启动与连接 daemon
6. 环节 2：daemon 总装与启动
7. 环节 3：会话与 Git 工作区
8. 环节 4：回合引擎——发一条消息后发生什么
9. 环节 5：提示词与上下文装配（Prompt / Persona / Agents / Skills）
10. 环节 6：模型调用层（Rig 与 Provider）
11. 环节 7：工具循环与工具系统
12. 环节 8：回合 Harness（分段续跑）
13. 环节 9：任务模式与执行器（auto / todo / dag）
14. 环节 10：向用户澄清（ask_user）
15. 环节 11：子代理与后台任务
16. 环节 12：MCP 与记忆
17. 环节 13：项目文件、研究环境与运行时工具链
18. 环节 14：回合收尾与生命周期
19. 环节 15：项目概览与工作流
20. 环节 16：可观测性
21. 环节 17：前端界面与状态管理

**第三部分：速查与约束**

22. 配置与数据表速查
23. 事件主题与 RPC 方法域速查
24. 代码分层、扩展点与不变量
25. 质量门与已知边界
26. 文档索引

---

# 第一部分：主架构

## 1. 一分钟看懂这个项目

这个应用解决的是“在桌面里让 AI 帮我改代码”的问题：用户选一个本地项目，新建会话，输入需求；AI 读取文件、修改代码、执行命令；用户确认或取消，最后可以把会话分支合并回主分支。

它由**两个进程**组成：

| 进程 | 代码 | 一句话职责 |
|------|------|-----------|
| 桌面客户端 `agent` | `crates/desktop` | 提供窗口和 React 界面；把前端请求通过一个通用 `rpc` 命令转发给 daemon；把 daemon 事件转发给前端；窗口拖拽/最小化等本地操作；带子命令时可当 CLI 用 |
| 常驻守护进程 `agent-server` | `crates/server` + `crates/api` | 真正持有业务状态：SQLite、模型 Provider、工具、记忆、Persona、MCP、技能、工具链、生命周期、澄清、Prompt/Agents 目录和所有后台任务 |

此外，`crates/sdk`（`agent-sdk`）提供 Rust 嵌入库，通过同一套本地 IPC 驱动 daemon（见第 5 章「SDK 嵌入模式」）。

理解整个系统，可以抓住**三条主线**：

1. **对话主线**：用户输入 → 桌面转发 → daemon 的回合引擎装配上下文 → 调模型 → 模型要工具就执行工具 → 再调模型 → 结果落库 → 事件流回前端渲染。
2. **能力装配主线**：daemon 启动时把数据库、模型、工具、记忆等装进 `AppState`；每回合开始前再按会话/角色/项目装配系统提示词、Persona、任务协议、记忆和工具范围。
3. **支撑面**：Git 分支与 worktree、SQLite 持久化、外部 MCP 服务、外部 `skills` CLI、本地运行时工具链。

先看整体主架构图：

```mermaid
flowchart LR
    subgraph Desktop["桌面进程 agent（Tauri 2 + React 19）"]
        UI["React 界面<br/>Zustand 状态"]
        RPC["Tauri 命令 rpc"]
        REMOTE["remote.rs<br/>连接 / 握手 / 事件泵"]
        UI -->|"invoke('rpc')"| RPC
        REMOTE -->|"app.emit(topic, payload)"| UI
    end

    subgraph Daemon["后台进程 agent-server"]
        IPC["本地 IPC<br/>--pipe 或 --stdio"]
        SERVER["JSON-RPC 分发<br/>dispatch → api"]
        STATE["AppState 总装配<br/>DB / 模型 / 工具 / 服务"]
        TURN["回合引擎<br/>prepare_turn + Harness + ToolLoop"]
        BG["后台任务<br/>子代理 / 监听 / Shell / 生命周期"]
        EVENTS["ProtocolEventSink<br/>seq + 最近 2000 条历史"]
        IPC --> SERVER --> STATE
        STATE --> TURN
        STATE --> BG
        STATE --> EVENTS
    end

    subgraph External["外部世界"]
        LLM["LLM Provider<br/>经 Rig 调用"]
        SQLITE["SQLite<br/>agent.db"]
        FS["项目目录 / Git worktree"]
        MCP["MCP 服务 / skills CLI"]
    end

    RPC -->|"JSON-RPC 请求"| IPC
    EVENTS -->|"事件帧"| REMOTE
    TURN --> LLM
    TURN --> FS
    STATE --> SQLITE
    STATE --> MCP
```

几个设计取舍：

- **进程边界就是 crate 边界**：桌面壳不碰数据库和业务逻辑，业务都收敛在 tauri-free 的 `crates/api`。
- **单一装配根 `AppState`**：所有运行时服务挂在 `AppState` 上，用 `Arc` / `Arc<Mutex<...>>` 共享。
- **事件驱动**：daemon 事件带全局递增 `seq` 广播，客户端按游标去重和补发，前端 `listen()` 的用法保持稳定。
- **数据与配置分目录**：`data_dir`（数据库、worktree、shell 日志）、`config_dir`（`config.json`、全局 Agents/Prompts、记忆文件）、`resource_dir`（资源定位）各管各的。
- **代码零注释**：说明集中在 `docs/` 和 `docs/code-notes/`，守卫脚本禁止源码/配置中出现注释。

## 2. 主架构：进程、分层与数据

<a id="main-architecture"></a>

### 2.1 五层视图

从“用户看到什么”到“最底层存什么”，可以分成五层：

| 层 | 主要代码 | 一句话职责 |
|----|----------|-----------|
| 界面层 | `crates/desktop/frontend` | React 页面、Zustand 状态切片、事件监听与渲染 |
| 通信层 | `crates/desktop/src/app/remote.rs`、`crates/protocol`、`crates/client`、`crates/server`、`crates/sdk` | 桌面/嵌入 SDK 连接 daemon、JSON-RPC 编解码与分发、事件广播/补发 |
| 装配与业务层 | `crates/api` | `AppState` 装配根；会话回合、任务模式、澄清、子代理、Prompt/Persona/Agents、MCP、技能、工具链等 RPC 实现 |
| 能力层 | `crates/agent`、`crates/llm`、`crates/features`、`crates/runtime` | Agent 工具循环、Rig 模型适配、业务能力（记忆/工作流/工作区/生命周期等）、本地运行时管理 |
| 基础层 | `crates/core`、SQLite、文件系统 | 数据模型与仓储、事件类型、Prompt 目录、工具名、CLI 工具链等 |

### 2.2 Crate 依赖分层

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
    sdk["sdk<br/>agent-sdk"]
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
    server --> client
    server --> core
    server --> features
    server --> protocol
    desktop --> api
    desktop --> protocol
    desktop --> client
    desktop --> core
    desktop --> runtime
    desktop --> llm
    desktop --> agent
    desktop --> features
    sdk --> client
    sdk --> protocol
    sdk --> core
```

只允许上层依赖下层：

- `core`、`protocol` 是叶层，无内部依赖；
- `llm` 与 `runtime` 并列，互不依赖；
- `client` 只依赖 `protocol`；
- `sdk` 只依赖 `client`/`protocol`/`core`，不依赖 `api`/`server`/`agent`；
- `server` 依赖 `api`/`core`/`features`/`protocol`/`client`，不依赖 `desktop`；
- `desktop` 依赖 `api`/`client`/`core`/`protocol`/`runtime`/`llm`/`agent`/`features`，但不反向被依赖。

### 2.3 各 crate 职责

| crate | 包名 | 主要模块与职责 |
|-------|------|----------------|
| `crates/core` | `agent-core` | 领域基础：`db`（SQLite repository/models/migrations）、`events`（EventSink）、`ipc`（流式事件类型）、`clarify`（澄清领域类型）、`approval`（`ToolApprovalRequest`）、`task_mode`、`prompts`（内置 Prompt、覆盖与 frontmatter）、`llm_trace`、`workflow_models`/`workflow_scanner`、`tool_names`、`keychain`、`paths`（默认数据/配置目录）、`util`、`error` |
| `crates/protocol` | `agent-protocol` | 协议契约：`jsonrpc` 信封与编解码、`events`（EventFrame、ExecutionLogEntry、事件常量）、`params`（各 RPC 参数/结果类型）、`initialize`（握手与默认 pipe 名）、`methods`（全部 RPC 方法名常量），`PROTOCOL_VERSION = 1` |
| `crates/runtime` | `agent-runtime` | 本地运行时与项目环境：`toolchain`（RuntimeManager、检测、安装器、版本解析、别名、版本管理器适配、下载源）、`project_env`（BoundProject 扫描/同步/需求解析） |
| `crates/llm` | `agent-llm` | LLM 适配：`catalog`（12 个 ProviderSpec）、`model`、`provider`（ProviderRegistry/ProviderBox/ApprovalGate/ToolPolicy）、`rig`（Rig v0.46 适配）、`prompt`（提示词拼装辅助）、`tool_policy` |
| `crates/agent` | `agent-engine` | Agent 引擎：`fast_loop`（ToolLoop、CancelToken、StreamEvent、SegmentEnd）、`agents_catalog`（AgentDef、内置 profile）、`clarify`（ClarificationBroker）、`tools`（`base`/`convert` 工具抽象、`registry/` 注册与策略分发、审批、ask_user、subagent、todo_write、plan_dag、Shell 控制、fetch/now/remember/project_overview/toolchain_status、rig-tools 适配）、`overview`、`search`、`workflow`、`orchestrator` |
| `crates/features` | `agent-features` | 业务能力：`agents`（Markdown 定义发现/校验/存储监听）、`prompts`（覆盖 watcher）、`persona`、`memory`（file/mcp）、`mcp`、`skills`（外部 CLI 封装/市场/遗留导入）、`workspace`（`git/`、tree/search/indexer/watcher）、`overview`、`session/lifecycle`（标题/摘要/归档/压缩）、`workflow`（PipelineEngine/StepRunner/scanner）、`file_watch` |
| `crates/api` | `agent-api` | tauri-free 装配根与 RPC 实现：`state`（AppState/Paths/TurnLogBook/TurnTraceBook/TurnGuard）、`config`、`bootstrap`、`session`（turn/harness/prompt/lifecycle/mod）、`turn_harness`、`task_runtime`/`task_protocol`/`todo_runner`/`dag_runner`、`clarification`、`subagent_runner`、`prompt_registry`、`prompt`、`provider`/`model`、`provider_fetch`、`tool`、`memory`、`persona`、`mcp`、`skills`、`toolchain`、`project`/`project_env`、`overview`、`lifecycle`、`workflow`、`agents`、`settings`、`blocking`、`ui` |
| `crates/client` | `agent-client` | 传输无关 JSON-RPC 客户端：`Client`、`Transport`（stdio/pipe）、请求-响应匹配、事件订阅、`initialize`、`last_seq`；共享 daemon 生命周期 `ensure_daemon`/`DaemonLaunch`/`EventCursor` |
| `crates/server` | `agent-server` | daemon 二进制：参数解析、transport、`connection::serve_stream`、`dispatch::Server`（方法路由到 `agent_api`）、`sink`（ProtocolEventSink/BroadcastWriter/StdoutLineWriter）、`pipe` 监听与关闭 |
| `crates/sdk` | `agent-sdk` | 本机引擎嵌入 SDK：`Engine`（连接/拉起 daemon、`open_workspace`、`create_session`、流式发送、事件订阅与重连补发）、`TurnHandle`、`EngineOptions`、审批/澄清回应与 `request_value` 逃生口 |
| `crates/desktop` | `agent` | Tauri 瘦客户端：`main.rs`（CLI 或 Tauri 启动，只注册 `rpc` 与 `set_window_position`）、`app/remote.rs`（拉起 daemon、握手、事件泵）、`app/commands`、`webview_guard`、`frontend/` |

### 2.4 目录与数据放在哪里

| 位置 | 内容 |
|------|------|
| `data_dir` | `agent.db`（SQLite）、`worktrees/<project_id>/<session_id>`（每会话独立工作区）、`shell-logs`（后台 Shell 输出日志）、`agent-server.log`（daemon stdout/stderr 重定向日志）等。默认 `dirs::data_dir()/agent`；桌面拉起 daemon 时传 `--data-dir <data_root>`，server 再追加 `agent` 段 |
| `config_dir` | `config.json`、全局 `agents/`、Prompt 覆盖文件、`memory/MEMORY.md`、`workspace/`（默认工作区回退路径）等；默认 `dirs::config_dir()/agent`；启动参数 `--config-dir <config_root>` 同样追加 `agent` 段 |
| `resource_dir` | 资源定位目录（默认当前可执行文件所在目录）；用于定位随应用分发的资源 |
| 项目目录 | 用户选定的本地 Git 仓库；每会话的改动发生在 `data_dir` 下的 worktree 中，不直接弄脏主工作区 |

### 2.5 daemon 的核心：`AppState`

`AppState` 是整个 daemon 的总服务台。所有模块通过它拿数据库、配置、模型、工具和各类管理器：

| 字段 | 类型/服务 | 作用 |
|------|-----------|------|
| `paths` | `Paths { data_dir, config_dir, resource_dir }` | 目录分层 |
| `events` | `Arc<dyn EventSink>` | 事件出口（daemon 下为 ProtocolEventSink） |
| `db` | `Arc<Mutex<Database>>` | SQLite 连接与 repository |
| `config` | `Arc<Mutex<AppConfig>>` | `config.json` 读写 |
| `providers` | `Arc<Mutex<ProviderRegistry>>` | 模型 provider 注册表与懒构建 |
| `tools` | `Arc<Mutex<ToolRegistry>>` | 工具注册、启用、审批与 MCP 工具 |
| `skills` | `Arc<SkillsService>` | 外部 `skills` CLI 调用 |
| `memory` | `MemoryService` | file/mcp 记忆 provider |
| `persona` | `PersonaManager` | Persona CRUD、项目绑定、解析 |
| `mcp` | `Arc<McpServerManager>` | MCP 连接、工具注册、日志、统计 |
| `tool_resolver` | `Arc<dyn ToolResolver>` | 按需解析工具（含 MCP on-demand） |
| `toolchain` | `RuntimeServices` | RuntimeManager、安装器、版本缓存 |
| `lifecycle` | `LifecycleManager` | 标题/摘要/自动归档/配置 |
| `approval` | `Arc<ToolApprovalService>` | 工具审批请求与等待 |
| `clarification` | `Arc<ClarificationBroker>` | 澄清请求 broker |
| `turn_logs` | `Arc<TurnLogBook>` | 回合占位、取消令牌、事件、日志持久化 |
| `llm_traces` | `Arc<TurnTraceBook>` | LLM 子调用留痕缓冲与持久化 |
| `agents` | `Arc<RwLock<Arc<AgentCatalog>>>` | Agent 定义目录（热加载） |
| `agents_project_root` / `agents_global_root` | `PathBuf` | Agents 监听根（项目 / 全局） |
| `background` | `Arc<BackgroundRuns>` | 子代理后台任务表 |
| `shell_processes` | `Arc<ShellProcesses>` | 后台 shell 进程管理 |
| `prompts` | `PromptStore` | PromptCatalog 快照（热加载） |
| `prompts_global_root` / `prompts_project_root` | `PathBuf` | Prompt 覆盖根 |
| `overview` | `Arc<OverviewService>` | 项目概览生成/缓存 |
| `watchers` | 内部句柄表 | Agents/Prompts 文件监听，退出时统一停止 |

## 3. 一次对话的完整旅程

这一章把后面的所有环节串起来。假设用户在某个项目的会话里输入：“帮我修复登录页的校验 bug 并跑测试”。

```mermaid
sequenceDiagram
    participant U as 用户界面
    participant D as 桌面端 rpc / 事件泵
    participant S as agent-server
    participant T as 回合引擎
    participant M as 模型（Rig）
    participant W as 工具 / 工作区
    participant DB as SQLite

    U->>D: invoke('rpc', session.send_message_stream)
    D->>S: JSON-RPC 请求
    S->>T: send_message_stream
    T->>T: TurnLogBook.reserve 占位，TurnGuard 兜底
    T->>DB: 读取会话与历史，插入用户消息
    T->>T: prepare_turn 装配提示词/记忆/模型/工具
    loop 每个 segment，直到完成/失败/取消
        T->>M: 发送消息 + 可用工具
        M-->>T: 流式文本 / 工具调用
        T-->>S: stream_chunk / execution_log / session_log
        S-->>D: 事件帧（带 seq）
        D-->>U: app.emit(topic, payload)
        opt 模型调用工具
            T->>W: 审批后执行工具
            W-->>T: 工具结果
            T->>DB: 落盘工具调用与结果
        end
        T->>T: HarnessTracker 判断继续 / 收尾 / 重试 / 结束
    end
    T->>DB: 写入最终 assistant 消息与 request_ctx
    T->>T: spawn_lifecycle_hooks（标题/摘要/归档检查）
    T-->>U: stream_chunk(done) / session_log_done
```

按顺序看，每一步对应哪一章：

| 步骤 | 发生什么 | 对应章节 |
|------|----------|----------|
| 1 | 桌面启动，连上或拉起 daemon，建立事件通道 | 环节 1（第 5 章） |
| 2 | daemon 启动，装配 AppState，跑异步 bootstrap | 环节 2（第 6 章） |
| 3 | 前端点击发送，进入 `session.send_message_stream` | 环节 17（第 21 章） |
| 4 | 回合引擎占位并准备上下文（提示词/Persona/技能/记忆/模型/工具/工作区） | 环节 4～5（第 8～9 章） |
| 5 | 模型经 Rig 流式返回；需要工具时进入 ToolLoop | 环节 6～7（第 10～11 章） |
| 6 | 一段对话结束后，Harness 决定续跑、收尾或重试 | 环节 8（第 12 章） |
| 7 | 模型可写待办、拆 DAG、向用户提问、派子代理 | 环节 9～11（第 13～15 章） |
| 8 | 工具执行、审批、MCP、记忆读写、Git worktree | 环节 7、12、13（第 11、16、17 章） |
| 9 | 回合收尾：标题、摘要、上下文压缩、自动归档 | 环节 14（第 18 章） |
| 10 | 事件回传、日志/追踪落库、前端刷新 | 环节 16～17（第 20～21 章） |

**一句话记住数据流**：前端只发请求、收事件；所有状态在 daemon；模型只看到本轮装配好的消息和工具；工具只改会话绑定的工作区；所有产物最终落到 SQLite 和事件流。

## 4. 术语小抄

| 术语 | 白话解释 |
|------|----------|
| RPC / JSON-RPC | 桌面端和 daemon 之间的“远程调用”约定：发一个带方法名和参数的 JSON，收一个结果或错误 |
| 事件（Event） | daemon 主动推给桌面的通知，比如“模型吐了一段字”“工具要审批”“子代理完成了”；每条带递增 `seq` |
| Session（会话） | 一段持续对话，绑定了项目、模型、任务模式、Git 分支与 worktree |
| Turn（回合） | 用户发一条消息到 AI 最终回复完，算一个回合；同一会话同一时间只允许一个活动回合 |
| Segment（段） | Harness 把长回合切成的“小段”，每段内部是若干次模型调用 + 工具调用；段与段之间可以注入续跑简报 |
| Harness | 回合的“分段续跑管理器”：管预算、判断 Continue/Closure/Retry/Finish/Abort，决定何时继续或收尾 |
| ToolLoop | 模型调用工具的循环：模型说“要调工具” → 执行 → 把结果喂回模型 → 再请求模型，直到模型不再调用工具 |
| Tool（工具） | 模型可以调用的动作，比如读写文件、跑 Shell、抓网页、读项目概览、向用户提问 |
| Worktree | Git 的独立工作目录；本项目每个会话一个 worktree，配合独立分支，互不干扰 |
| branch-per-session | 每个会话从当前基线切出 `ai/<session_id>` 分支，结束时再把分支合并回基线 |
| Persona | 用户设定的角色/说话风格，可绑定项目、可指定模型，在回合装配时作为一段 system 提示注入 |
| Agent | 一个可复用的助手定义（Markdown frontmatter）：系统提示、可用工具、技能、模型、权限、步数等；内置 profile 也是一种 Agent |
| Prompt / PromptCatalog | 系统提示词模板；PromptCatalog 把内置模板和全局/项目覆盖合在一起，支持热更新 |
| Skill | 外部 `skills` CLI 安装的 `SKILL.md` 指令包，不是本应用内置工具；子代理可按 Agent 定义加载技能附录 |
| MCP | Model Context Protocol；连接外部 MCP 服务，把它的工具以 `server__tool` 名字挂进工具列表 |
| Provider / Model | Provider 是模型服务商（OpenAI、Anthropic、DeepSeek 等），Model 是具体模型；都经 Rig 适配 |
| Memory（记忆） | 跨回合保存的偏好/事实；默认读写 `MEMORY.md` 文件，也可切换到 MCP 记忆服务 |
| Subagent（子代理） | 由主会话派生的后台子会话，用另一个 Agent 定义并行/独立执行任务，完成后把结果报告回父会话 |
| Clarification（澄清） | 模型通过 `ask_user` 工具向用户提问，拿到选择/自由文本后继续执行 |
| Overview（概览） | 对一个项目/分支持续维护的结构化摘要（五段式），供模型快速了解项目 |
| Workflow（工作流） | 用 YAML 定义的步骤编排（工具调用/LLM 调用/条件），目前以手动触发执行为主 |

---

# 第二部分：分环节详解

下面每一章对应一个“环节”。每章尽量回答四个问题：**这一环做什么、流程怎么走、关键设计是什么、代码在哪里**。

## 5. 环节 1：桌面端启动与连接 daemon

> **一句话**：用户双击应用后，桌面壳先找到（必要时拉起）`agent-server`，完成握手并建立事件通道，然后把控制权交给界面。

### 这一环做什么

- 让用户看到窗口和界面；
- 找到已经运行的 daemon，或者自己拉起一个；
- 检查协议版本是否兼容，必要时重启旧 daemon；
- 把前端的 `rpc` 请求转成 JSON-RPC 发给 daemon；
- 把 daemon 推来的事件转成 Tauri 事件发给前端。

### 处理流程

1. **CLI 分支**：如果启动参数带子命令（例如 `agent toolchain status`），直接走命令行分支，不开窗口。
2. **安装 WebView 守卫**，构造 `Paths`（`data_dir` / `config_dir` / `resource_dir`）。
3. **尝试连接默认 pipe**：`RemoteState::connect_blocking` 经 `ensure_daemon` 连接默认端点（Windows 是 `\\.\pipe\agent-<user>`，Unix 是 `$XDG_RUNTIME_DIR` 下的 socket）。
4. **连接失败则拉起 daemon**：按 显式 `binary` → 环境变量 `AGENT_SERVER_BIN` → 当前可执行文件同目录 → `PATH` 的顺序解析 `agent-server`；以 `--pipe <name> --data-dir <data_root> --config-dir <config_root> --resource-dir <resource_dir>` 启动，stdin 为 null，stdout/stderr 追加到 `<data_dir>/agent-server.log`，Windows 上加 `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`；随后按 `CONNECT_ATTEMPTS=100` × `CONNECT_INTERVAL=100ms` 重试连接。
5. **最多三轮 `initialize` 握手**（单次超时 `HANDSHAKE_TIMEOUT=10s`）：校验协议版本、读 `pid`、判断 `busy`：
   - 协议不兼容且 daemon 不忙：杀掉旧进程（Windows `taskkill`）、等待 pipe 关闭后重新拉起并连接；
   - daemon 忙：提示用户先关闭占用它的窗口；
   - 拿不到 `pid`：提示用户手动重启；
   - 三轮后仍不兼容则报错退出。
6. **建立事件泵**：先订阅事件广播，再用 `initialize(since_seq)` 发起握手并补发历史事件；`EventCursor.accept` 丢弃 `seq <= last_seq` 的重复帧，发现缺口只记 `warn` 并推进 `last_seq`（不自动补洞）；如果事件队列溢出（`Lagged`），用 `last_seq` 重新 `initialize` 补发。
7. **事件转发**：收到事件帧后 `app.emit(topic, payload)`，前端用熟悉的 `listen()` 接收。
8. **注册命令**：桌面端只注册两个 Tauri 命令：`rpc`（通用转发）和 `set_window_position`（窗口拖拽定位）。

### 关键设计

- **桌面端极薄**：除窗口与转发外没有业务逻辑，避免“两套状态”不一致。
- **自动拉起与自愈**：用户不需要手动启动 daemon；版本不兼容时自动重启。daemon 的 stdout/stderr 追加到 `<data_dir>/agent-server.log`，便于排查启动失败。
- **监听先于请求**：前端必须在调用 `send_message_stream` 之前注册事件监听，否则可能错过最早的流式事件。
- **两种传输**：默认走 pipe（本地 IPC，唯一外部入口，支持多窗口/多客户端广播）；`--stdio` 仅用于测试与单进程调试，启动前探测默认端点，已有常驻 daemon 时退出码 3，避免双写 SQLite。

### SDK 嵌入模式（`crates/sdk`）

`agent-sdk` 在 `agent-client` 之上提供 Rust 嵌入 API，通过本地 IPC（默认 pipe）驱动 daemon，不暴露 stdio，也不直接访问数据库（`open_workspace` 仅在本地规范化工作区路径）：

- `EngineOptions` 描述连接参数（`data_dir` / `config_dir` / `resource_dir`、`binary`、`endpoint`、`client_name`、`client_version`，提供 `with_paths` / `with_binary` / `with_endpoint` / `with_client_name` / `with_client_version` 链式构造）。
- `Engine::connect` 只连接已有 daemon 并校验协议；`Engine::connect_or_spawn` 复用 `ensure_daemon`（没有就拉起）；`Engine::reconnect` 按 `last_seq` 重新握手补发，失败时按创建方式重连 pipe 或重新拉起 daemon；`Engine::from_client` 可复用已有 `Client`。
- 编排入口：`default_model` / `list_models`、`open_workspace(path, init_git)`（查或建项目，初始化或校验 Git 仓库）、`create_session(workspace, options)`、`send_message_stream` 返回 `TurnHandle`（`next_event` / `wait` / `cancel` / `respond_approval` / `respond_clarification`）。
- 交互响应：`cancel_session`、`respond_tool_approval(id, approved)`、`respond_clarification(id, outcome)`、`get_pending_clarifications(session_id)`；其他 RPC 可用 `request_value(method, params)` 直接转发。
- 事件：`subscribe_session(session_id)` 返回按会话过滤的 `SessionSubscription`（`recv()`）；内部事件泵同样按 `EventCursor` 去重。

### 代码入口

- `crates/desktop/src/main.rs`
- `crates/desktop/src/app/remote.rs`
- `crates/desktop/src/app/commands/`
- `crates/desktop/frontend/src/api/tauri.ts`
- `crates/desktop/frontend/src/api/rpc.ts`
- `crates/client/src/daemon.rs`（`ensure_daemon` / `handshake` / `resolve_server_binary` / `EventCursor`）
- `crates/client/`、`crates/server/src/pipe.rs`
- `crates/sdk/src/lib.rs`（`Engine` / `EngineOptions` / `TurnHandle`）

### 边界与注意

- 带子命令的 CLI 直接操作本地数据/目录，不经过 daemon，与 daemon 共享同一份本地文件是已知限制。
- 事件监听如果注册晚于流式请求，早期事件会丢失；这是前端代码必须遵守的时序约定。

## 6. 环节 2：daemon 总装与启动

<a id="daemon-startup"></a>

> **一句话**：daemon 启动时先把数据库、模型、工具、记忆、目录等装进 `AppState`，再在后台慢慢做耗时初始化，不阻塞 RPC 就绪。

### 这一环做什么

- 解析启动参数、选择传输方式（pipe / stdio）；
- 创建事件出口和 `ProtocolEventSink`；
- 构造 `AppState` 并启动文件监听；
- 异步执行 bootstrap（导出旧记忆、检测运行时、连接 MCP 等）；
- 处理连接并发、慢客户端、退出清理。

### 启动流程

`crates/server/src/main.rs`：

```text
解析参数 paths（data / config / resource）
  → 创建 LineWriter（stdio：StdoutLineWriter；pipe：BroadcastWriter hub）
  → ProtocolEventSink（事件历史容量 2000）
  → AppState::new_shared(sink, paths)
  → spawn_agents_watcher() / spawn_prompts_watcher()
  → spawn bootstrap（除非 AGENT_SERVER_NO_BOOTSTRAP；pipe 默认启用，stdio 需 --bootstrap）
  → Server::new(state, sink)
  → serve（connection::serve_stream 或 pipe serve_with_shutdown）
  → 退出：background.cancel_all() + shell_processes.kill_all() + 停止 watchers
```

`AppState::new` 的同步装配顺序（`crates/api/src/state.rs`）：

1. 打开 `data_dir/agent.db`，加载 `config_dir/config.json`。
2. 创建 `ToolApprovalService` 与 `ClarificationBroker`。
3. 按 `resolved_model_configs()` 创建 `ProviderRegistry`（懒构建模型，不在此刻联网）。
4. 计算默认工作区：setting `default_workspace` 或 `fallback_workspace_dir(paths)`。
5. 加载 Agents 目录：全局 `config_dir/agents`、项目 `workspace_root/agents`。
6. 创建 PromptStore：全局根 `config_dir`、项目根 `workspace_root`。
7. 创建 `ShellProcesses`（变化时发 `shell_process_changed`）和 `OverviewService`。
8. 构建 `ToolRegistry`：内置工具 + 按 `config.enabled_tools` 应用开关 + 工作区根、审批 gate、子代理 runner、Shell 进程表、概览 provider。
9. 创建 `PersonaManager`、`LifecycleManager`、`RuntimeServices`、`McpServerManager`（带 RuntimeManager）、`McpOnDemandResolver`。
10. 创建 `MemoryService`，把 `StateMemoryWriter` 注入 `remember` 工具。
11. 创建 `TurnLogBook` / `TurnTraceBook`（后者由前者持有）。

`bootstrap::run` 异步执行（不阻塞 RPC）：

1. 旧 SQLite `memories` 一次性幂等导出到全局 `memory/MEMORY.md`。
2. 写全局搜索守卫标记文件。
3. 注入默认 Persona（已有则跳过）。
4. `toolchain.detect_all()`：遍历 PATH 与常见安装目录，首次较慢。
5. `mcp.connect_all(configs)`：逐个连接，失败只记日志。
6. `lifecycle.load_config()`。
7. 归档检查 `run_archive_check`。

### 事件出口与连接模型

- **`ProtocolEventSink`**：给每个事件分配全局递增 `seq`，保留最近 2000 条历史，用于 `since_seq` 补发。
- **`BroadcastWriter`**：每个连接一个有界 outbox（容量 1024）；客户端太慢导致溢出就断开它，避免拖慢其他连接。
- **stdio 模式**（仅测试/单进程调试）：只有单连接，事件直接写 stdout；已有常驻 daemon 时拒绝启动。
- **连接并发**：连接读循环每收到一行 JSON-RPC 就 spawn 一个任务处理，请求可以并发；读侧 EOF 时中止已派发任务。
- **优雅退出**：`--pipe` 收到 Ctrl-C 后 `serve_with_shutdown` 关闭监听与连接；退出前取消所有后台任务（含子代理）并 kill 所有托管 Shell 进程。

### 关键设计

- **快启动，慢初始化异步化**：数据库和必要服务同步装配，工具链检测、MCP 连接、归档检查放后台，界面不用等。
- **事件可补发**：客户端晚连或断线重连后，用 `since_seq` 补上历史事件，不丢关键状态。
- **失败降级**：MCP 连接失败、旧记忆导出失败等只记日志，不阻塞启动。

### 代码入口

- `crates/server/src/main.rs`
- `crates/server/src/pipe.rs`、`crates/server/src/connection.rs`、`crates/server/src/sink.rs`
- `crates/server/src/dispatch.rs`
- `crates/api/src/state.rs`
- `crates/api/src/bootstrap.rs`
- `crates/api/src/config.rs`

## 7. 环节 3：会话与 Git 工作区

> **一句话**：每个会话 = 一条独立分支 + 一个独立 worktree。用户在会话里的所有文件改动都发生在自己的工作目录，结束时再合并回主分支。

### 会话创建流程

1. 创建会话必须绑定 `project_id`；项目根目录必须是已初始化的 Git 仓库（没有就先 `project.git_init`）。
2. 读取当前分支作为 `base_branch`、当前 HEAD 作为 `base_commit`。
3. 创建分支 `ai/<session_id>` 和 worktree `data_dir/worktrees/<project_id>/<session_id>`。
4. 把 `base_branch / base_commit / branch / worktree_path` 写入会话记录；如果数据库写入失败，回滚删除 worktree 和分支。

会话字段摘要：`kind` 为 `primary`（普通会话）或 `subagent`（子代理会话）；`mode` 默认 `chat`；`task_mode` 为 `auto` / `todo` / `dag`；`archived` 为已归档只读标记。

### 归档流程

`session.archive_session` 把会话成果合并回基线：

1. 如果会话 worktree 还有未提交改动，先自动提交。
2. 检查主工作区当前是否在 `base_branch` 上。
3. 合并会话分支：
   - 能快进则 fast-forward；
   - 否则创建 merge commit；
   - 结果用 `ArchiveOutcome` 表达：`Legacy`（无 worktree 的旧会话）、`NothingToMerge`、`FastForwarded`、`Merged`、`Conflict`。
4. 合并成功：清理 worktree 和会话分支，标记 `archived`，发出 `branch_merged` 事件并通知概览服务刷新。
5. 合并冲突：回滚主工作区，保留分支与 worktree，向用户报错。

归档后会话变为只读：`prepare_turn` 会直接拒绝继续发送。

### 删除流程

- `session.delete_preflight` 先检查风险：worktree 是否有脏文件、是否有未合并提交、是否存在 worktree。
- `session.delete_session` 带 `force` 参数确认后清理 worktree、分支和数据库记录。
- 有活动回合时，归档和删除都会被拒绝。

### 列表与查询

- 会话列表默认过滤掉 `subagent` 会话和已归档会话。
- `session.list_children` 返回子代理会话，并附带 `running` 状态。
- 前端通过 `SessionGitBadge`、`ProjectGitBar`、`ProjectChangesSection`、`DiffViewer` 等组件展示分支、改动和差异。

### 代码入口

- `crates/api/src/session/mod.rs`、`crates/api/src/session/lifecycle.rs`
- `crates/api/src/project.rs`
- `crates/features/src/workspace/git/`

## 8. 环节 4：回合引擎——发一条消息后发生什么

> **一句话**：用户消息进入 `session/turn.rs`，先占住“本会话当前回合”，再交给 `prepare_turn` 装配上下文，最后交给 Harness 分段跑模型和工具，结束后落库并触发生命周期钩子。

### 入口

前端调用 `session.send_message_stream`（流式，界面使用）或 `session.send_message`（非流式，仍走同一套装配和 Harness）。关键参数：`session_id`、`content`、`tools_enabled?`、`persona_id?`、`turn_id?`。

### 处理流程

1. **占位**：`TurnLogBook.reserve(turn_id)` 在第一个 `await` 之前原子占位，保证同一会话同时只有一个活动回合。
   - 已有同一 `turn_id` 则复用；
   - 其他活动回合占用则先尝试 `settle_stale_turn` 清理陈旧回合，再尝试；仍忙返回 `Busy`。
   - 创建 `TurnGuard`：如果执行路径意外提前结束，`Drop` 时兜底把回合标记为结束。
2. **准备上下文**：调用 `prepare_turn`：
   - 读取会话与历史消息（归档会话直接拒绝）；
   - 插入用户消息（如果是同一 `turn_id` 重试，则复用已有消息）；
   - 依次装配系统提示词、技能附录、Persona、任务协议、推理脚手架、记忆召回、历史消息、上下文压缩；
   - 解析模型、工具范围和工作区；
   - 返回 `PreparedTurn`。
3. **执行 Harness**：流式调 `execute_harness_streaming`，非流式调 `execute_harness_non_streaming`；两者都进入 `run_harness`，分段循环直到结束。
4. **保存结果**：写入最终 assistant 消息；更新回合日志与 LLM 追踪。
5. **触发收尾**：`spawn_lifecycle_hooks` 异步生成标题/摘要/归档检查等，不阻塞回复。
6. **通知前端**：流式输出 `stream_chunk`（阶段、内容、工具状态、最终 done）、`session_log` / `session_log_done`；流式版本还会把完整提示词快照写入 setting `request_ctx:<session_id>` 并发出 `debug_messages`。

### 取消

- `session.cancel` 给会话的取消令牌置位，同时调用 `approval.cancel_session(session_id)` 唤醒该会话挂起的审批（按未批准返回，工具不执行）并调用 `clarification.cancel_turn(session_id)` 以 `ClarificationOutcome::Cancelled` 结算挂起的澄清；随后等待最多 50 × 10ms 让回合自然收尾。
- 超时仍未结束就强制调用 `turn_logs.finish(..., "cancelled", "cancelled")` 结束回合。
- 流式与非流式路径都会检查取消标记；取消后发出 `stream_chunk(done, phase=cancelled)`。
- 回归测试 `cancel_session_wakes_pending_approval_and_clarification` 覆盖挂起审批/澄清被取消唤醒的路径。

### 代码入口

- `crates/api/src/session/turn.rs`（`send_message` / `send_message_stream` / `cancel_session`）
- `crates/api/src/session/prompt.rs`（`prepare_turn`）
- `crates/api/src/session/harness.rs`（`run_harness`）
- `crates/api/src/state.rs`（`TurnLogBook`、`TurnTraceBook`、`TurnGuard`）

### 边界与注意

- 同一个会话不能并发发两条消息；不同会话可以并行。
- 回合被取消或失败时，`TurnGuard` 和取消清理保证不会永久占住会话。
- 归档/删除/清空等操作在活动回合期间会被拒绝。

## 9. 环节 5：提示词与上下文装配（Prompt / Persona / Agents / Skills）

> **一句话**：这一环决定“模型这一轮到底看到了什么”。输入是会话、用户消息、项目和工作区；输出是 PreparedTurn 里的消息列表、模型、工具范围和工作区。

### 5.1 装配总顺序

`prepare_turn` 的装配顺序如下（可以对照代码理解）：

1. **系统提示词**：
   - 子代理会话：优先用 `AgentCatalog` 里该 `agent_id` 的 `system`；
   - 否则用会话自己的 `system_prompt`（非空）；
   - 否则用 PromptCatalog 的 `session.default`。
2. **技能附录**：子代理如果在其 Agent 定义里声明了 `skills`，用 `SkillsService` 读取对应 `SKILL.md` 渲染附录，追加到系统提示词后。
3. **Persona 块**：仅主会话。先看 active persona，再看会话 `persona_id`，再按项目绑定/自动规则解析；得到 system 文本、可选模型和展示名。
4. **任务协议**：当 `tools_enabled` 为真时，按会话 `task_mode` 取 `task_protocol.common` + `task_protocol.{auto|todo|dag}`。
5. **推理脚手架**：当用户输入字符数 ≥ 800 时，追加 `session.scaffold`，提醒模型先规划再动手。
6. **记忆召回**：`MemoryService.recall`，最多 5 条、超时 10 秒；成功则包成 `<remembered_context>`，失败/超时降级为无记忆。
7. **历史消息**：把数据库消息（含工具调用与工具结果）转成 Rig 的 Message 序列。
8. **组装系统块和消息**：顺序固定为：
   `system(系统提示词)` → 可选 `system(Persona)` → 可选 `system(任务协议)` → 可选 `system(脚手架)` → 可选 `system(记忆)` → 历史消息。
9. **上下文压缩**：按模型配置的 `context_window` 判断是否需要压缩；需要时调用压缩器把较早的消息折叠成摘要（结合 `session_summaries`），保留系统块和最近消息。
10. **解析模型、工具范围、工作区**：见下文 5.6。

### 5.2 Prompt Registry（提示词目录）

- 内置 Prompt 以 Markdown 文件放在 `crates/core/src/prompts/builtin/`，编译时嵌入；id 常量集中在 `prompts/ids.rs`（`task_protocol.*`、`session.*`、`role.*`、`planner.*`、`routing.scope`、`workflow.generate`、`overview.*` 等）。
- 来源优先级：**内置 < 全局覆盖（`config_dir`）< 项目覆盖（`workspace_root`）**。
- 覆盖文件是带 frontmatter 的 Markdown，按 `id` 匹配；正文为空或格式非法时标记为 `invalid`，继续使用上一份有效版本。
- `PromptCatalog` 提供 `get(id)`、`docs()`、`is_invalid(id)`；写入或重置覆盖后调用 `reload_prompts()` 并广播 `prompt_catalog_updated`。
- 文件监听 `spawn_prompts_watcher` 会在全局/项目根变化时自动重建快照。
- 管理 RPC：`prompt.list_catalog`、`prompt.save_override`、`prompt.reset_override`、`prompt.reset_all_overrides`。

### 5.3 Persona（角色设定）

- 数据存放在 `personas`（名称唯一、`system_prompt`、`temperature`、`response_style`、`model_provider` / `model_name`、`is_default`）和 `persona_projects`（项目路径绑定 + `auto_select`）。
- `PersonaManager` 负责 CRUD、项目绑定和解析；解析结果 `PersonaResolution` 有 `Manual` / `Auto` / `Default` / `None` 四种。
- 用户可在消息中用 `/persona <name>` 或前缀名称显式触发；否则按项目绑定和关键词自动匹配，再回退默认或第一个 Persona。
- `seed_defaults()` 只在 `personas` 表为空时注入默认种子。
- 只有主会话注入 Persona 块；子代理不注入 Persona。

### 5.4 Agents 目录（可复用助手定义）

- Agent 定义是 Markdown 文件（frontmatter + 正文），从**全局** `config_dir/agents` 和**项目** `workspace_root/agents` 发现，项目定义覆盖全局定义。
- `AgentDef` 主要字段：`id`、`description`、`mode`（`primary` / `subagent` / `all`）、`model`（provider/model/variant）、`system`、`tools`、`skills`、`mcp_servers`、`permissions`、`steps`、`hidden`、`color`、`disabled`。
- 内置 profile（`agents_catalog/profile.rs`）定义了 planner、explorer、editor、runner、reviewer、researcher 等；profile 里带 worker 类型、prompt id、工具白名单、输出协议、并发类别、评审要点、模型层级、最大轮数。`AgentCatalog::builtin_seeds()` 从 PromptCatalog 生成默认 Agent 定义。
- `spawn_agents_watcher` 监听全局/项目目录并热重载；管理 RPC：`agents.list_agents` / `get_agent` / `save_agent` / `delete_agent` / `render_agent` / `parse_agent`。
- 可见子代理 = 非 hidden、非 disabled、非 primary。

### 5.5 Skills（技能）

- 技能**不是**本应用内置工具，而是外部 `skills` CLI（固定版本 1.7.6，要求 Node ≥ 22.20）安装的 `SKILL.md` 指令包，放在各代理的技能目录中。
- `SkillsService`（`crates/features/src/skills`）封装：环境探测、代理目录枚举、已安装列表/详情、市场排行与搜索、安装/移除/更新检查、遗留技能扫描与导入；参数构造在 `args.rs`，输出解析在 `parse.rs` / `list.rs`，结果解释在 `mutation.rs`。
- 与回合的集成点在系统提示词：子代理 Agent 定义声明 `skills` 时，`prepare_turn` 通过 `render_skill_appendix` 读取技能内容并追加到系统提示词；技能管理页只调用 `skills.*` RPC，不直接操作工具注册表。

### 5.6 模型、工具、工作区怎么定

**模型优先级**（`resolve_turn_model`）：

1. 请求/子代理显式指定的 `model_override`；
2. Persona 指定的模型；
3. 会话自己的 `model_id`（同 provider 优先）；
4. 配置里的 `default_model`；
5. 可用模型列表的第一个。

不在可用列表里的候选会被跳过，记入 `skipped_models` 并输出警告日志/execution_log。选中的模型会懒构建到 `ProviderRegistry`。

**工具范围**：

1. 总开关 `tools_enabled`（默认 true）；
2. 会话级 `config.enabled_tools` 作为上限（ceiling）；
3. 子代理再与 Agent 定义的 `tools` 取交集；
4. 运行时再经 `ToolRegistry.active(...)` 和审批策略过滤。

**工作区优先级**（`resolve_workspace`）：

1. 会话 `worktree_path` 且目录存在；
2. 会话绑定项目的 `path` 且目录存在；
3. setting `default_workspace`；
4. `fallback_workspace_dir(paths)`。

### 代码入口

- `crates/api/src/session/prompt.rs`
- `crates/core/src/prompts/`（`mod.rs`、`ids.rs`、`builtin/`）
- `crates/features/src/agents/`、`crates/api/src/agents.rs`
- `crates/features/src/persona/`、`crates/api/src/persona.rs`
- `crates/features/src/skills/`、`crates/api/src/skills.rs`
- `crates/api/src/prompt_registry.rs`

## 10. 环节 6：模型调用层（Rig 与 Provider）

> **一句话**：所有模型请求都走 `crates/llm`：把配置里的 Provider/Model 变成 Rig 客户端，再包装成统一的 `ProviderBox` 供回合引擎、子代理、工作流等调用。

### 为什么用 Rig

Rig v0.46 是项目统一的 AI 基础设施层，负责：

- 把不同服务商的客户端统一成 `DynModel<Completion>`；
- 流式输出与工具调用；
- 结构化抽取（`ExtractorBuilder`，失败时退回 chat JSON 解析）；
- 类型擦除：调用方只看到 `ProviderBox`，不直接接触各 provider 的泛型类型。

依赖约束：`rig = \"0.46\"`（**没有** provider feature flag，写 `features = [\"openai\"]` 会构建失败），`schemars = \"1.2\"` 与 Rig 的 derive 版本匹配。

### Provider 目录（12 个）

`crates/llm/src/catalog.rs` 的 `PROVIDER_SPECS` 数据驱动：

| 客户端类型 | Provider | 说明 |
|------------|----------|------|
| 原生 Rig 客户端 | `openai`、`anthropic`、`groq`、`deepseek`、`moonshot`、`ollama` | 使用同名 Rig 客户端 |
| Gemini | `google` | 走 `rig::providers::gemini` |
| OpenCode Go | `opencode-go` | 走 `rig::providers::opencode::go_new`（自带会话头） |
| OpenAI 兼容 | `zhipu`、`siliconflow`、`lmstudio`、`llamacpp` | 复用 OpenAI 兼容客户端并切换 base_url；本地服务可不填 key |

`ProviderConfig.client` 可以覆盖默认客户端路由。新增 Provider 时要同步：`PROVIDER_SPECS`、`ClientKind`、`rig.rs` 构造分支，以及 `crates/desktop/tauri.conf.json` 的 CSP `connect-src`。

### ProviderRegistry 与 RigProvider

- `ProviderRegistry` 按 `ModelConfig` 懒构建 `ProviderBox`；`ProviderBox` 由 `RigProvider { DynModel<Completion> }` 实现，并带审批 gate 与工具策略。
- 统一能力：`prompt`、`chat`、`stream_prompt`、`stream_with_tools`（返回 `StreamingResult`）、`extract_structured<T>`。
- 维护默认模型；模型不可用时回退到候选列表；流式工具调用并发上限为 4。
- `build_model_config` 负责解析 API key（keychain 优先，回退配置值）、provider 覆盖、headers、base_url 和 context_window。

### 关键设计

- **按需构建**：启动时不联网、不创建所有模型客户端；只在首次使用某模型时构建，失败只记日志，由回合解析决定回退。
- **适配层隔离 Rig 类型**：Rig 的 `Message` / `DynamicTool` 只出现在 LLM 适配层与工具层，`crates/api` 和前端不感知。
- **策略在注册表、执行在 Rig**：工具启用、别名、来源、审批通道由 `ToolRegistry` 管；参数校验、工具调用循环由 Rig/ToolLoop 管。

### 代码入口

- `crates/llm/src/catalog.rs`
- `crates/llm/src/model.rs`
- `crates/llm/src/provider.rs`
- `crates/llm/src/rig.rs`
- `crates/llm/src/tool_policy.rs`
- `crates/llm/src/prompt/composer.rs`
- `crates/api/src/provider.rs`、`crates/api/src/model.rs`
- `crates/api/src/session/prompt.rs`（`build_model_config`、`resolve_turn_model`）

## 11. 环节 7：工具循环与工具系统

> **一句话**：模型说“我要调用工具”后，ToolLoop 负责执行工具、把结果喂回模型、再请求模型，直到模型不再调用工具或达到预算。工具能不能用、要不要审批，由 ToolRegistry 和审批策略决定。

### 11.1 工具注册表

`ToolRegistry`（`crates/agent/src/tools/registry/mod.rs`）保存：

- `ToolEntry`（把工具包装成 Rig 可用的动态工具）；
- 每个工具的启用状态、来源（`builtin` 或 `mcp:<server>`）、默认值；
- 别名映射、审批 gate、工作区根；
- 运行时提供者：子代理 runner、记忆 writer、项目概览 provider、Shell 进程表。

内置工具分三类：

| 分类 | 工具 | 默认启用 | 说明 |
|------|------|----------|------|
| rig-tools 文件工具 | `read`、`write`、`edit`、`search`、`list`、`delete`、`move` | ✅ | 来自官方 `rig-tools`，带 annotations 和 footprint（读/写影响范围） |
| 自研基础工具 | `shell` | ✅ | 跨平台：Windows 优先 PowerShell（pwsh → powershell → cmd），Unix 用 `sh -c`；默认需要确认 |
| 自研基础工具 | `fetch`、`now`、`project_overview`、`remember` | ✅ | 抓网页（仅 http/https、30 秒超时、5 MB 上限、HTML 转文本）、时间、项目概览、写记忆 |
| 自研辅助工具 | `shell_output`、`shell_kill` | 默认配置未开启（旧版迁移会自动加入） | 轮询/终止后台 Shell 进程 |
| 自研辅助工具 | `toolchain_status` | 默认配置未开启 | 查看项目工具链状态与建议 |
| 运行时注入 | `subagent` | 主会话可见 | 派发子代理，不在常规列表里，由会话额度决定可见性 |
| 运行时注入 | `todo_write`、`plan_dag`、`ask_user` | 按任务模式和开关 | 任务工具，见第 13、14 章 |
| 外部工具 | MCP `server__tool` | 按服务器配置 | 每个 MCP 工具以 `server__tool` 注册 |

说明：仓库里的 `ToolRegistry::new()` 注册工具时默认置为开启；`AppState::new` 随后用 `config.enabled_tools` 调用 `apply_builtin_enabled` 覆盖内置工具开关。新配置的默认启用名单是 `read`、`write`、`edit`、`search`、`list`、`shell`、`delete`、`move`、`fetch`、`now`、`project_overview`、`remember`。用户可在工具管理页通过 `tool.list_tools` / `toggle_tool` / `reset_tools` 调整；`reset_tools` 只重置内置工具，不影响 MCP。

### 11.2 工具审批优先级

`decide` 与 `apply_workspace_trust`（`crates/llm/src/provider.rs`）按以下顺序判定：

1. **Agent 权限规则 `RunPolicy`**：命中 `deny` 直接拒绝，且合并规则时 `deny` 优先、不可被覆盖；
2. **`ToolPolicy.allow_list`**（放行名单）→ 直接执行；
3. **`ToolPolicy.confirm_list`**（确认名单）→ 强制进入确认；
4. **调用级 footprint**：`Touches::Writes` 需确认，`Touches::Reads` / `Touches::Independent` 直接放行；
5. **无 footprint 时看工具 `destructive` 注解**：`destructive` 需确认，否则放行；
6. **工作区信任降级**：判定为确认且工具不在 `confirm_list` 时，若写操作 footprint 的路径（符号链接解析后）全部位于工作区根内，则降级为直接放行。

补充：

- 需要确认的调用通过 `ApprovalGate` 请求用户确认：**无限等待、不设超时**，退出路径仅回应 / `session.cancel` / 发起连接断开 / daemon 退出。
- `ToolApprovalService` 发出 `tool_approval_request` 事件，前端通过 `tool.respond_tool_approval` 回应；没有独立的“审批结果”事件（工具结果随 `stream_chunk` 与回合日志体现）。
- `ask_user` 通过 `bypasses_approval` 显式绕过审批。
- 工具执行时绑定工作区根与会话 id：Shell 后台进程归属会话，记忆写入绑定当前 provider。

### 11.3 ToolLoop 的内部约定

`ToolLoop` 位于 `crates/agent/src/fast_loop.rs`：

- 默认最多 10 次模型调用；主流程由 Harness 按段预算覆盖（默认每段 40，范围收敛到 1～100）；子代理受 Agent `steps` 限制。
- 参数格式错误允许短暂重试；连续失败达到上限终止。
- 同一轮可并发执行工具，上限 4；命中同一 footprint 冲突的调用会被跳过并把原因反馈给模型。
- 流式事件：`Content` / `ToolCall` / `ToolResult` / `Error` / `TurnLimitReached` / `Done`；`Done` 只发一次，`FinalResponse` 文本不重复追加。
- 失败判断看 `ToolResult.is_error`，不靠字符串前缀猜测。

### 11.4 Shell 与后台进程

- `Shell` 支持 `background: true`；后台进程由 `ShellProcesses` 管理，日志写到 `data_dir/shell-logs`，记录所属会话。
- `shell_output` 读取输出、`shell_kill` 结束进程；RPC `shell.list_processes` / `shell.kill_process` 供前端管理；状态变化发 `shell_process_changed`。
- 应用退出时 `kill_all()` 结束所有托管进程。

### 代码入口

- `crates/agent/src/fast_loop.rs`
- `crates/agent/src/tools/registry/`
- `crates/agent/src/tools/approval.rs`、`policy.rs`
- `crates/agent/src/tools/shell.rs`、`shell_control.rs`、`shell_process.rs`
- `crates/agent/src/tools/rig_tools.rs`、`fetch.rs`、`now.rs`、`remember.rs`、`project_overview.rs`、`toolchain_status.rs`
- `crates/api/src/tool.rs`

## 12. 环节 8：回合 Harness（分段续跑）

<a id="harness"></a>

> **一句话**：一轮对话可能很长。Harness 把一轮拆成若干段，每段是一个独立的 ToolLoop 调用；段结束时根据“轮次预算、工具失败、是否达到上限、瞬时错误”决定继续、收尾、重试还是结束，并在继续时注入一段简报。

### 预算

默认值来自 `HarnessAppConfig`（可在 `config.json` 的 `harness` 字段覆盖）：

| 参数 | 默认值 | 含义 |
|------|--------|------|
| `per_segment_turns` | 40 | 每段最多模型调用轮次（实现再收敛到 1～100） |
| `max_segments` | 5 | 一轮最多分段数 |
| `total_turns` | 200 | 整轮总轮次上限 |
| `wall_time_limit_secs` | 0 | 整轮墙钟时间上限，0 表示不限 |

子代理还会受 Agent 定义里的 `steps` 上限约束（`subagent_turn_budget` 取两者较小值）。

### 每段怎么跑

1. 检查取消标记；已取消则发 `stream_chunk(done, phase=cancelled)` 并返回错误。
2. 用 `build_tool_loop` 建一个该段的 `ToolLoop`，注入工作区、LLM trace 上下文、会话 id、Agent 策略、可见子代理列表、任务工具 extras、取消令牌。
3. `run_stream` 消费模型流；`consume_segment_stream` 统计轮次、工具失败次数和最后失败原因，落盘工具调用/结果，向前端发 `stream_chunk` / `execution_log`。
4. 汇总 `SegmentSummary`（结束原因、轮次、文本、失败工具数、待办、最后失败），交给 `HarnessTracker.on_segment` 决策。

### 决策规则

| 情况 | 决策 | 说明 |
|------|------|------|
| `SegmentEnd::Failed`，是瞬时错误（超时/限流/5xx 等）、首次且预算未耗尽 | `Retry` | 用 `session.retry` 模板生成重试简报，下一段继续 |
| `SegmentEnd::Failed`，其他错误（401/403/鉴权/取消等）或已重试过 | `Abort` | 回合失败，发 `done(failed)` |
| 预算耗尽（总轮次/最大段数/墙钟时间到）且未干净完成 | `Finish { completed: false }` | 用 `build_finish_text` 生成未完成说明，追加到已有输出 |
| 本段达到轮次上限（`HitTurnLimit`） | `Continue` | 用 `session.continuation` 简报继续下一段 |
| 本段有工具失败且还没做过收尾核对 | `Closure` | 用 `session.closure` 简报提醒模型检查失败工具，仅用一次 |
| 本段仍有工具失败（再次） | `Continue` | 继续用续跑简报 |
| 其他情况（模型正常结束、无失败工具，且未触发预算耗尽） | `Finish { completed: true }` | 保存最终文本，发 `done(completed)` |

说明：`pending_todos`（来自 `session_task_state` 的未完成待办）用于判断预算耗尽时是否算“干净完成”，并会写进未完成说明；单纯有未完成待办不会强制额外分段，是否继续主要由失败工具、轮次上限和预算决定。

### 续跑简报怎么注入

- 把上一段最终文本作为 assistant 消息追加；
- 再把按模板生成的简报作为新的 user 提示追加到下一段消息；
- 模板来自 PromptCatalog：`session.continuation`、`session.closure`、`session.retry`，可在 Prompt 设置中被覆盖，变量包括目标、已完成进展、待完成事项、最近失败、段号、剩余预算。
- 如果预算耗尽，`compose_finish_content` 会把未完成说明拼到已有文本后面，避免丢失已产出的内容。

### 代码入口

- `crates/api/src/turn_harness.rs`（`HarnessBudget`、`HarnessTracker`、`HarnessDecision`、瞬时错误判断）
- `crates/api/src/session/harness.rs`（`run_harness`、`consume_segment_stream`、流事件、落盘）
- `crates/api/src/session/prompt.rs`（`harness_budget`、`build_tool_loop`）

## 13. 环节 9：任务模式与执行器（auto / todo / dag）

> **一句话**：任务模式决定模型能使用哪些“任务工具”，以及待办/DAG 如何被真正执行。它是回合 Harness 之上的任务编排层。

### 模式与工具

`TaskMode` 有三种：`auto`（默认）、`todo`、`dag`，保存在 `sessions.task_mode`，可通过 `session.update_session_task_mode` 切换，`session.get_session_task_state` 查看当前任务态。

| 模式 | 允许的任务工具 |
|------|----------------|
| `auto` | `todo_write`、`plan_dag`、`ask_user` |
| `todo` | `todo_write`、`ask_user` |
| `dag` | `plan_dag`、`ask_user` |

- 任务协议文本 = `task_protocol.common` + 对应模式模板（`task_protocol.{auto|todo|dag}`）；`tools_enabled=false` 时不注入。
- 任务工具只对**主会话且工具开启**时注入，子代理不注入；它们通过 `ToolLoop::with_task_extras` 作为额外工具提供，不在常规工具列表中。
- `DbTaskStateStore` 把 `mode + payload` 写入 `session_task_state`，并发出 `task_state_updated`；自动模式下模型首次选定具体方式时会发 `task_mode_chosen`。
- `ask_user` 会绕过审批；其他任务工具复用统一权限框架。

### `todo_write` 与 `TodoExecutor`

- 模型调用 `todo_write` 更新待办清单并持久化。
- 当带有执行器时，`TodoWrite` 会触发 `TodoExecutor`（`crates/api/src/todo_runner.rs`）：按 editor 角色逐项执行未完成待办，每项通过 `HarnessNodeExecutor` 跑一个受预算限制的 ToolLoop，完成后把状态写回任务状态。
- 执行器限制历史/摘要长度，避免待办项之间上下文无限膨胀。
- 预算限制来自 `RunContext.max_iterations` 与角色配置的 steps。

### `plan_dag` 与 `HarnessDagRunner`

- 模型调用 `plan_dag` 提交 DAG（节点 + 边），会校验：节点必须带 instruction、依赖存在、无环、不携带旧 intent 字段。
- 校验通过后先持久化初始 payload，再交给 `HarnessDagRunner`（`crates/api/src/dag_runner.rs`）：
  - 依赖满足的节点可以并发调度；
  - 角色从 `AgentCatalog` 解析，找不到时回退内置 profile（planner / explorer / editor / runner / reviewer / researcher 等）；
  - 角色决定系统提示、模型、工具子集、权限合并（deny 优先）、skills、steps 上限与并发类别（`read_parallel` / `write_serial` / `exclusive`）；
  - `HarnessNodeExecutor` 执行节点时会剔除 `todo_write` / `plan_dag` / `ask_user`，防止递归嵌套；
  - 节点状态、结果、错误写回 payload，并限制长度：节点结果 2000 字、错误 500 字、上游输入 2000 字、单节点摘要 200 字、总摘要 4000 字。

### 自动模式如何记住选择

`auto` 模式下，模型可以自己决定用 todo 还是 DAG；一旦选择，payload 里记录 `kind`/mode，通过 `task_mode_chosen` 通知前端；刷新页面后从 `session_task_state` 恢复。只有对应模式启用时才会注入 `TodoExecutor` / `HarnessDagRunner`。

### 代码入口

- `crates/api/src/task_runtime.rs`、`task_protocol.rs`、`todo_runner.rs`、`dag_runner.rs`
- `crates/core/src/task_mode.rs`
- `crates/agent/src/tools/todo_write.rs`、`plan_dag.rs`、`task.rs`、`task_executor.rs`
- `crates/agent/src/agents_catalog/profile.rs`

## 14. 环节 10：向用户澄清（ask_user）

> **一句话**：当模型觉得需求信息不够、需要用户做选择时，它调用 `ask_user` 工具发问；界面展示问题，用户提交后把答案交回当前回合。

### 流程

1. 模型调用 `ask_user`，提交问题列表（选项 + 可选自由文本）。
2. 领域层构造 `ClarificationRequestEvent`，`ClarificationBroker` 登记 pending 请求并发出 `clarification_request` 事件。
3. 前端 `ClarifyPrompt` / `ClarificationBar` 展示问题；用户提交后调用 `clarification.respond`。
4. `respond(id, outcome)` 结算对应等待（`Answered{answers}` / `Skipped` / `Cancelled`），被阻塞的回合继续执行。
5. 如果前端刷新或错过事件，可用 `clarification.get_pending` 从数据库读取最新未完成记录恢复界面；`clarification.list_pending` 则返回内存 broker 中的待处理项。

### 限制与规则

- 每回合最多调用 3 次 `ask_user`；
- 每次最多 6 个问题；
- 每题最多 8 个选项；
- 自由文本最多 2000 字；
- `ask_user` 属于审批白名单，不会二次弹审批确认。

### 持久化与边界

- `clarification_sessions` 表保存澄清轮次（`session_id`、`turn_id`、原始内容、阶段、轮次、候选、回答、是否已解决等），仓储支持创建、查询最新 pending、追加轮次、记录回答、完成/取消和陈旧清理。
- 当前实时交互主要走内存 broker；数据库仓储用于刷新/恢复场景，跨进程重启的完整恢复还需要继续接线。

### 代码入口

- `crates/core/src/clarify.rs`
- `crates/agent/src/clarify.rs`、`crates/agent/src/tools/ask_user.rs`
- `crates/api/src/clarification.rs`
- `crates/desktop/frontend/src/api/clarification.ts`
- `crates/desktop/frontend/src/components/session/ClarificationBar.tsx`、`ClarifyPrompt.tsx`

## 15. 环节 11：子代理与后台任务

> **一句话**：主会话可以调用 `subagent` 工具，把一项独立任务交给另一个 Agent 在后台子会话里执行；子代理完成后把结果作为报告送回父会话。

### 流程

1. 主会话模型调用 `subagent`，参数包含 `agent_id`、`prompt`，可选 `task_id` 和 `brief`。
2. `BackgroundRuns`（`crates/api/src/subagent_runner.rs`）校验：
   - agent 必须存在，且不能是 primary-only；
   - `brief` 如果提供必须是合法 JSON。
3. 如果带 `task_id` 且已有对应子会话，则复用该会话并更新 brief；否则新建 `kind=subagent` 的子会话：
   - `parent_session_id` 指向父会话；
   - 记录 `agent_id`；
   - 标题取 `agent_id · prompt 前 24 字`；
   - 模型取 Agent 定义指定模型，否则继承父会话；
   - `subagent_brief` 存 JSON；
   - 同样走 branch-per-session，建独立分支/worktree。
4. 后台 spawn `session.send_message_stream(child_id, prompt, tools=true, persona=None)`。
5. 完成后向父会话发送 `subagent_report { session_id: 父会话, child_session_id?, content: "[agent_id] 结果/失败" }`：若父会话仍有活动回合，先等待其结束再投递（有重试上限）；报告同时作为 `tool_name="subagent_report"` 的 assistant 消息落库，前端刷新子会话列表和消息。
6. 任务表最多跟踪 512 个任务；`subagent.cancel` 按会话取消当前任务并向父会话回报 `[agent_id] 已取消`；daemon 退出时 `cancel_all()` 取消全部子代理。

### 子代理的上下文差异

- 系统提示词优先用 Agent 定义里的 `system`；
- 工具范围 = 会话上限 ∩ Agent 定义 `tools`；
- 不注入 Persona；
- 不注入任务工具（不能递归派任务/子代理）；
- Agent 定义的 `steps` 限制每段轮次；
- 子代理会话不出现在默认会话列表里，通过 `list_children` 查看。

### 前端

`SubagentCard` / `SubagentDetailView` 展示子会话和运行状态；收到 `subagent_report` 后刷新消息与子会话列表。

### 代码入口

- `crates/api/src/subagent_runner.rs`
- `crates/agent/src/tools/subagent.rs`
- `crates/agent/src/agents_catalog/`
- `crates/desktop/frontend/src/components/session/SubagentCard.tsx`、`SubagentDetailView.tsx`

## 16. 环节 12：MCP 与记忆

### 16.1 MCP（外部工具服务）

`McpServerManager`（`crates/features/src/mcp`）负责 MCP 服务器的配置、连接、工具注册、日志和统计：

- 启动时 `bootstrap` 调 `connect_all` 逐个连接；失败只记日志，不阻塞启动。
- 支持按需连接：`McpOnDemandResolver` 在解析工具时按配置连接对应服务器。
- 每个 MCP 工具以 `server__tool` 名字注册；每个工具可配置确认策略（`auto_allow` / `confirm_once` / `deny`）和启动策略（自动 / 按需 / 禁用）。
- 提供连接状态、统计、stderr 日志（`mcp.get_mcp_server_logs`）、重连/重启/断开；工具更新或移除时会同步更新注册表。
- 记忆系统也可选 MCP provider，调用已连接 MCP 记忆服务器的工具（`{server}__{tool}`，支持参数映射和 `content_shape`）。

关键 RPC：`mcp.list_mcp_connections`、`add_mcp_server`、`remove_mcp_server`、`connect_mcp_server`、`disconnect_mcp_server`、`restart_mcp_server`、`get_mcp_server_logs`、`update_mcp_tool_config`、`update_mcp_startup_policy`、`get_mcp_connection_stats`。

### 16.2 记忆（Memory）

统一接口 `MemoryProvider` 提供 `recall` 和 `remember`，`MemoryService` 按 `AppConfig.memory` 选择实现：

| provider | 存储位置/方式 | 说明 |
|----------|---------------|------|
| `file`（默认） | 全局 `<config_dir>/memory/MEMORY.md` + 项目 `<workspace>/memory/MEMORY.md` | 召回整篇内容（保留尾部 4000 字符） |
| `mcp` | 调用已连接 MCP 记忆服务器的召回/写入工具 | 通过 `AppConfig.memory.mcp` 配置工具名、参数映射和 `content_shape` |

- 每回合开始前 `load_memory_prompt` 调用 `recall`：最多 5 条、10 秒超时；失败或超时只记日志并降级为无记忆；成功内容包成 `<remembered_context>` 注入 system 块。
- 写入通过 `remember` 工具，经 `StateMemoryWriter` 转发给当前 provider；无工作区时写全局文件。
- RPC：`memory.get_memory_config` / `update_memory_config` / `read_memory_file` / `write_memory_file`。
- 旧 SQLite `memories` 表保留不删、不再读写；启动时按 setting 幂等导出到全局 `MEMORY.md`。当前已无 embedding/向量索引。

### 代码入口

- `crates/features/src/mcp/`、`crates/api/src/mcp.rs`
- `crates/features/src/memory/`、`crates/api/src/memory.rs`
- `crates/agent/src/tools/remember.rs`

## 17. 环节 13：项目文件、研究环境与运行时工具链

> **一句话**：这一环为模型和界面提供“看项目、查环境、装运行时”的能力；文件与 Git 操作在会话工作区里进行，工具链管理在 daemon 里进行。

### 17.1 项目文件与搜索

- `features/workspace/tree.rs`：目录树（默认深度 4、最多 2000 节点）、文件搜索（默认 50 条，排除规则 `is_excluded_dir`）、读取文件（最大 256 KB）、`resolve_in_root` 防路径逃逸、文件对比较。
- `workspace/search.rs`、`indexer.rs`：代码索引与语言/依赖识别，供项目概览和环境分析使用。
- `file_watch`：目录监听句柄，用于项目/文件变更事件。
- 对应 RPC 主要在 `project.*` 域：目录树、文件内容、搜索、diff、Git 状态等。

### 17.2 项目环境

`crates/runtime/project_env` 维护 `bound_projects` 表：绑定项目、自动同步开关、扫描到的语言/运行时版本需求。`project_env.*` RPC 支持扫描、绑定、解绑、同步；`RuntimeServices` 可据此校验或建议运行时。

### 17.3 运行时工具链管理

`crates/runtime/toolchain` 负责：

- **`RuntimeManager`**：检测已安装运行时（遍历 PATH、安装目录、版本管理器）、安装/切换/卸载/校验、默认版本与活动管理器、版本缓存（`runtime_version_cache`）、磁盘占用、更新检查、路径冲突检测。
- **`RuntimeInstaller`**：从各语言官方源/镜像下载并安装（Node、Python、Go、Rust、Java、Deno、Bun、Ruby 等）；`sources/*.rs` 提供版本清单与镜像候选；`platform.rs` 生成平台/架构产物名；`http_client.rs` 支持代理和进度回调（`install_progress` 事件）。
- **版本管理器集成**：检测 fnm / nvm / volta / pyenv / rustup 等（`manager_detector.rs`），需要时调用外部管理器执行安装/切换/卸载；`node_integration.rs` 专门处理 Node 管理器策略。
- **不改系统 PATH**：版本切换通过别名目录/目录策略完成；`alias.rs` 管理稳定别名目录；`node_toolchain.rs` 提供 Node 项目工具链推荐与不匹配检测。

CLI 子命令 `agent toolchain ...` 直接调用这套能力，不启动窗口、不经过 daemon（与 daemon 共享本地数据是已知限制）。

### 代码入口

- `crates/features/src/workspace/`
- `crates/runtime/src/project_env/`
- `crates/runtime/src/toolchain/`
- `crates/api/src/project.rs`、`project_env.rs`、`toolchain.rs`

## 18. 环节 14：回合收尾与生命周期

> **一句话**：回合结束后，后台异步做几件“维护性工作”：生成标题、生成摘要、必要时压缩上下文、检查自动归档；这些工作失败不影响本轮回复。

### 回合结束触发

`spawn_lifecycle_hooks` 在回合结束时异步 spawn，不阻塞返回给前端的最终结果。

### 四类维护

| 工作 | 做什么 | 位置 |
|------|--------|------|
| 标题生成 | 标题为空或仍是默认值时，用模型生成短标题并更新 `sessions.title`，标记 `title_source` | `features/session/lifecycle/titler.rs` |
| 摘要生成 | 按消息区间生成摘要，写入 `session_summaries`，供上下文压缩和长会话回忆 | `features/session/lifecycle/summarizer.rs` |
| 上下文压缩 | 按模型 `context_window` 与历史长度，把较早消息折叠成摘要块，保留 system 与最近消息 | `features/session/lifecycle/compactor.rs` + `compress_context_if_needed` |
| 自动归档检查 | 后台检查过期会话并执行归档 | `features/session/lifecycle/archiver.rs` + `LifecycleManager` |

### 配置与接口

- `LifecycleConfig` 可通过 `lifecycle.get_lifecycle_config` / `update_lifecycle_config` 读写。
- `lifecycle.force_generate_summary` 强制生成摘要；`lifecycle.get_session_summaries` 查询摘要。
- 前端 `LifecycleBadge` 展示生命周期状态。

### 代码入口

- `crates/features/src/session/lifecycle/`
- `crates/api/src/lifecycle.rs`、`crates/api/src/session/lifecycle.rs`

## 19. 环节 15：项目概览与工作流

### 19.1 项目概览（Overview）

- `OverviewService`（`crates/api/src/overview.rs`）按项目根与分支维护概览 profile。
- `features/overview` 计算指纹（`fingerprint.rs`，基于 manifest 与关键文件摘要）、收集事实（`facts.rs`，语言/依赖/结构/文档节选），生成五段式概览（`SECTION_NAMES`），写入 `OverviewStore`（按项目路径/分支存储）。
- 生成使用 PromptCatalog 的 `overview.generate` / `overview.update`，默认使用默认模型；带冷却时间与失败记录（`record_failure`、`in_cooldown`）；变更信号由 `change_signal_for` 判断是否降级为轻量提示。
- 分支合并后通过 `on_branch_merged` 更新对应分支的概览；`project_overview` 工具可以读取/触发概览。
- 失败时返回 `empty_response` / `notice`，不阻塞主流程。

### 19.2 工作流引擎（Workflow）

**定义文件**：YAML 文件由 `workflow_scanner` 扫描（位于 `.config/agent/workflows/*.yaml|yml` 等目录）。模型结构：

- `WorkflowDef { name, description, trigger, steps }`
- `TriggerDef`：`manual`、`cron { schedule }`、`file_watch { path, pattern }`
- `StepDef`：
  - `tool_call { tool, params, retry?, on_error?, timeout_seconds? }`
  - `llm_call { prompt, model_id?, system_prompt?, max_tokens?, temperature?, retry?, on_error?, timeout_seconds? }`
  - `condition { condition, on_false }`（`on_false` 默认 `end`）
- `RetryConfig { max, delay_seconds? }`；`on_error` 默认 `fail`；`timeout_seconds` 可选。
- 模板变量：`{{ steps.<id>.result }}`、`{{ vars.<key> }}`、`{{ secrets.<key> }}`。

**执行**：`PipelineEngine`（`crates/features/src/workflow`）

- 最多 50 步；每步发 `StepProgress { step_id, status, duration_ms, error, result_summary }` 进度事件并回传；
- 运行记录写入 `workflow_runs`（状态、步骤结果、错误、起止时间）；
- 支持工具调用（继承 `ToolRegistry` / resolver 与可选工具白名单）、LLM 调用（从 `ProviderRegistry` 取默认或指定模型）、条件跳转/结束、重试与超时。

**API**：`workflow.list_workflows`、`run_workflow`、`list_workflow_runs`、`get_workflow_run_detail`、`set/list/delete_workflow_var`、`set/list/delete_workflow_secret`（写 `config.json`，secret 列表只返回 key）、`generate_workflow`（用 `workflow.generate` Prompt 生成 YAML 并保存）。

**现状边界**：`cron` / `file_watch` 触发器与暂停/恢复接口已经建模，但调度器尚未接入，当前以手动 `workflow.run_workflow` 为主；`pause_workflow_schedule` / `resume_workflow_schedule` 目前只记录日志。前端 `WorkflowManagerPage` 管理列表、运行记录与变量/密钥。

### 代码入口

- `crates/api/src/overview.rs`、`crates/features/src/overview/`
- `crates/features/src/workflow/`
- `crates/core/src/workflow_models.rs`、`workflow_scanner.rs`
- `crates/api/src/workflow.rs`
- `crates/desktop/frontend/src/components/management/WorkflowManagerPage.tsx`

## 20. 环节 16：可观测性

> **一句话**：出问题时要知道“模型看到了什么、调了什么、花了多久、返回了什么”。这一环提供回合日志、LLM 留痕、请求上下文快照和执行日志。

### 四类观测数据

| 数据 | 产生者 | 存放位置 | 前端使用 |
|------|--------|----------|----------|
| 回合日志 | `TurnLogBook` | `session_turn_logs`（`turn_id`、状态、问题、模型、Persona、起止时间、耗时、条目 JSON） | `SessionLogPanel`、`Timeline` |
| LLM 留痕 | `TurnTraceBook` + `LlmTraceSink` | `session_llm_traces`（每次模型子调用的请求/响应、tokens、耗时、阶段） | `LlmTraceTable` |
| 请求上下文 | 流式回合结束时写入 setting | `request_ctx:<session_id>` | `session.get_request_context` 读取 |
| 执行日志 | `emit_execution_log` | `execution_log` 事件（不落库） | `TurnActivity` 等进度展示 |

### 关键限制

- 回合日志：每回合最多 200 条、单条 detail 最多 8 KB、整份 JSON 最多 512 KB（`TURN_LOG_MAX_*`）；超出会追加截断提示。
- 实时事件：`session_log`（增量）、`session_log_done`（落盘完成）、`llm_trace`（每次调用摘要，不含原文）、`debug_messages`（完整消息快照）、`execution_log`（轻量日志）。
- LLM 留痕完整保留原文，与回合日志大小上限解耦；调用入口 `ToolLoop::with_trace(TraceCtx)`，默认 `stage = execute`。
- 查询 RPC：`session.get_session_turn_logs`、`get_session_turn_log`、`get_session_llm_traces`、`get_session_llm_trace`。

### 代码入口

- `crates/api/src/state.rs`（`TurnLogBook`、`TurnTraceBook`）
- `crates/core/src/llm_trace.rs`
- `crates/api/src/session/harness.rs`、`crates/api/src/ui.rs`

## 21. 环节 17：前端界面与状态管理

> **一句话**：React 前端是一个薄视图层：用 `api/*.ts` 把界面动作转成 RPC，用 Zustand 切片保存界面状态，用事件监听把 daemon 的流式结果刷新到界面。

### 21.1 入口与视图

`App.tsx` 负责：

- 顶部自绘标题栏（最小化/最大化/关闭、拖拽移动走 `set_window_position`）；
- 左侧 `ModuleBar` 切换 `currentView`；
- 主区域按视图渲染：
  - `chat`：`Sidebar` + `ChatArea`（没有当前会话时显示 `WelcomePage`）；有 `activeProjectId` 时右侧显示 `ProjectDetailPanel`；
  - 管理页：技能、MCP、工具、Agents、记忆、Persona、运行时、工作流管理页；
  - `settings`：`SettingsPage`（对话/Prompt/Provider/运行时等 Tab）。

### 21.2 API 层

`frontend/src/api/`：

- `rpc.ts`：`invoke('rpc', { method, params })` 的薄封装与统一错误处理；
- `session.ts`：会话、消息、流式发送、任务状态、日志/追踪、模型与会话更新；
- `management.ts`：项目、Git、工具链、MCP、工具、生命周期、工作流、设置等管理 RPC；
- `agents.ts`、`clarification.ts`、`config.ts`、`prompts.ts`、`shellProcess.ts`；
- `tauri.ts`：Tauri 事件 `listen` 封装与 `setWindowPosition`。

约定：前端只做驼峰到 snake_case 的参数映射和数据类型转换，不承担领域逻辑；所有状态以 daemon 为准。

### 21.3 Zustand store 切片

`store/index.ts` 组合以下切片：

- 会话与流式：`sessionSlice`、`streamChunk`（流式增量合并）、`approvalSlice`（工具审批）
- 项目与 Git：`projectSlice`、`gitSlice`
- 能力管理：`skillSlice`、`mcpSlice`、`memorySlice`、`personaSlice`、`promptSlice`、`runtimeSlice`、`lifecycleSlice`、`workflowSlice`
- 其他：`uiSlice`、`modelSlice`、`shellProcessSlice`

`store/__tests__` 覆盖 git、session、streamChunk、subagent、skill、sessionLog 等关键逻辑。

### 21.4 组件分层

- `components/common`：`Sidebar`、`ModuleBar`、`WelcomePage`、`DirectoryPicker`、`CodeBlock`、`Toast`、`ErrorBoundary`、`ManagerPageLayout`、`scopeLabels`
- `components/session`：`ChatArea`、`ChatInput`、`MessageBubble`、`ToolGroupCard`、`ToolApprovalBar`、`ClarificationBar`、`ClarifyPrompt`、`TaskPanel`、`TaskModeSwitch`、`TurnActivity`、`SessionConfigPanel`、`SessionLogPanel`、`LlmTraceTable`、`SubagentCard` / `SubagentDetailView`、`SessionShellProcessBar`、`SessionGitBadge`、`timeline` / `phaseLabel`
- `components/management`：项目管理（`ProjectDetailPanel`、`ProjectFileTree`、`ProjectGitBar`、`ProjectChangesSection`、`ProjectOutputSection`、`ProjectBindingPanel`、`DiffViewer`、`ProjectSessionInfo`）、各类管理页、`AgentEditDrawer`、`HealthCenter`、`UpdatePanel`、`VersionSelector` / `VersionTimeline` / `VersionCompareDialog`、`LifecycleBadge`
- `components/settings`：`SettingsPage` / `SettingsModal` / `SettingsContent`、`tabs/{Conversation,Prompts,Providers,Runtime}`、`PromptCatalogSection` / `PromptForm`、`providerForm`、`ThemeToggle`

样式：TailwindCSS 3 + antd 6 + 自定义紫色主题，深色模式由 `dark` class 控制。

### 21.5 事件监听

应用启动时注册全局监听：`subagent_report`、`execution_log`、`session_log`、`session_log_done`、`llm_trace`、`task_state_updated`、工具审批与澄清请求；同时初始化拉取任务状态和待处理澄清。收到事件后更新对应 slice 或刷新列表。

**重要约定**：调用 `send_message_stream` 前必须先注册好流式事件监听。

### 代码入口

- `crates/desktop/frontend/src/App.tsx`
- `crates/desktop/frontend/src/api/`
- `crates/desktop/frontend/src/store/`
- `crates/desktop/frontend/src/components/`

---

# 第三部分：速查与约束

## 22. 配置与数据表速查

<a id="database"></a>

### 22.1 `config.json`（`AppConfig`）

字段来自 `crates/api/src/config.rs`：

| 字段 | 说明 |
|------|------|
| `providers` | Provider 列表：`id`、`name`、`client?`、`api_key`、`base_url`、`headers`、`enabled`、`models`（`id/name/context_window`）等 |
| `default_model` | 默认模型 `{ provider, model_id }` |
| `enabled_tools` | 内置工具启用名单；默认 `read`、`write`、`edit`、`search`、`list`、`shell`、`delete`、`move`、`fetch`、`now`、`project_overview`、`remember` |
| `mcp_servers` | MCP 服务器配置、每工具确认策略、启动策略 |
| `workflow_vars` / `workflow_secrets` | 工作流模板变量与密钥 |
| `runtime_install_dir` | 运行时安装目录覆盖 |
| `download_proxy` | 下载代理 |
| `active_managers` / `runtime_defaults` | 各运行时首选版本管理器与默认版本 |
| `harness` | `per_segment_turns`（40）、`max_segments`（5）、`total_turns`（200）、`wall_time_limit_secs`（0） |
| `memory` | 记忆 provider 配置（`file` 或 `mcp` 及其参数） |
| `schema_version` | 当前 6 |
| `legacy_models` | 旧版 `models` 字段（serde rename 为 `models`，序列化时跳过），仅在 v2 迁移时读入并转成 `providers`，随后清空 |
| `config_dir` | 加载时注入的配置目录（`#[serde(skip)]`，不写入 `config.json`） |

迁移链（`load_from` + `migrate_config`）：旧工具名 `file_system`/`code_executor`/`calculator`/`web_search`/`run_workflow` 改写为 rig-tools 与 `shell` → v1 补 `fetch`、`now` → v2 把旧 `models` 合并为 `providers` 与 `default_model` → v3 补全 provider 的 `name` 与 `client` → v4 补 `shell_output`、`shell_kill` → v5 补 `project_overview` → v6 补 `remember`；每次迁移后尽量写回，v3 之前先备份为 `config.json.bak`。

API key 解析：优先 keychain（`resolve_provider_key`），再回退配置值；日志不打印敏感值。

### 22.2 SQLite 数据表

数据库位于 `data_dir/agent.db`。`migrate_tables()` 做增量迁移（重建/加列/删旧表旧列/恢复旧会话）。核心表：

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
| `personas` / `persona_projects` | 角色设定与项目绑定（`auto_select`） |
| `session_summaries` | 会话摘要区间（起止消息、要点、token 计数） |
| `clarification_sessions` | 澄清轮次持久化：`session_id,turn_id,original_content,phase,round,max_rounds,candidates_json,answers_json,resolved_json` |
| `session_turn_logs` | 回合日志：`turn_id,session_id,status,path,question,model_id,persona_name,started_at,finished_at,total_ms,entry_count,entries_json` |
| `session_task_state` | 会话当前任务态（列 `session_id,mode,payload,updated_at`） |
| `session_llm_traces` | 每次 LLM 子调用完整留痕：`turn_id,session_id,seq,stage,round,model_id,started_at,elapsed_ms,request_tokens,response_tokens,request_json,response_json` |

历史清理：`memories` / `memories_fts` 旧库存在时保留不删，仅用于首启导出到 `MEMORY.md`，不再读写；`execution_plans*`、`intents`、`intent_domains`、`resource_scopes` 等旧表及 `sessions` 相关旧列（如 `execution_status`、`active_plan_id`、意图相关列）在迁移时清理；旧会话恢复有 `recover_sessions_old` 兜底。

### 22.3 文件布局速查

| 路径 | 内容 |
|------|------|
| `<data_dir>/agent.db` | SQLite 数据库 |
| `<data_dir>/agent-server.log` | daemon 由桌面端拉起时的 stdout/stderr 日志 |
| `<data_dir>/worktrees/<project_id>/<session_id>/` | 会话 worktree |
| `<data_dir>/shell-logs/` | 后台 Shell 日志 |
| `<config_dir>/config.json` | 应用配置 |
| `<config_dir>/agents/*.md` | 全局 Agent 定义 |
| `<config_dir>/<prompt-id>.md` | 全局 Prompt 覆盖（按 id 匹配） |
| `<config_dir>/memory/MEMORY.md` | 全局记忆文件 |
| `<workspace>/agents/*.md` | 项目级 Agent 定义（覆盖全局） |
| `<workspace>/<prompt-id>.md` | 项目级 Prompt 覆盖 |
| `<workspace>/memory/MEMORY.md` | 项目记忆文件 |

## 23. 事件主题与 RPC 方法域速查

### 23.1 事件主题

事件帧结构：`{ topic, seq, session_id?, turn_id?, payload }`。

`crates/protocol/src/events.rs` 定义了 14 个协议事件常量：

| 主题 | 来源 | 用途 |
|------|------|------|
| `stream_chunk` | `session/harness.rs`、`tools/approval.rs` 等 | 流式文本、阶段 phase（含审批时的 `waiting_confirmation` / `thinking`）、工具调用/结果状态、最终 done |
| `execution_log` | `session/harness.rs` 等 | 轻量执行日志（级别、步骤、消息） |
| `session_log` / `session_log_done` | `state.rs` TurnLogBook | 回合日志增量与落盘完成 |
| `llm_trace` | `state.rs` TurnTraceBook | 每次 LLM 子调用摘要 |
| `debug_messages` | `session/turn.rs` | 本轮组装后的完整消息快照 |
| `subagent_report` | `subagent_runner.rs` | 子代理结果回传父会话 |
| `task_state_updated` / `task_mode_chosen` | `task_runtime.rs` | 任务状态与模式选择 |
| `clarification_request` | `agent_engine::clarify` | 向界面请求澄清 |
| `tool_approval_request` | `tools/approval.rs` | 工具人工确认请求；没有独立的“审批结果”事件，响应走 `tool.respond_tool_approval` |
| `prompt_catalog_updated` | `state.rs` | Prompt 覆盖写入/重置/热加载 |
| `shell_process_changed` | `tools/shell_process.rs` | 后台 Shell 进程列表变化 |
| `branch_merged` | `api/src/session/lifecycle.rs` | 会话归档合并成功（概览刷新信号） |
| `install_progress` | `api/src/toolchain.rs`（`ui.emit` 原始主题） | 运行时安装进度；不在 `events.rs` 常量中，前端 `runtimeSlice` 监听 |

### 23.2 RPC 方法域

`crates/protocol/src/methods.rs` 集中定义方法名；`crates/server/src/dispatch.rs` 把方法名路由到 `agent_api` 函数并反序列化参数（统一 `snake_case`）；前端 `api/*.ts` 负责驼峰映射。

| 域 | 代表方法 |
|----|----------|
| 握手 | `initialize` |
| 会话 | `session.create_session` / `list_sessions` / `list_children` / `send_message_stream` / `send_message` / `cancel` / `get_session` / `delete_session` / `delete_preflight` / `archive_session` / `git_status` / `update_session_title` / `update_session_model` / `update_session_config` / `update_session_task_mode` / `get_session_task_state` / `clear_session` / `get_messages` / `get_request_context` / `get_session_turn_logs` / `get_session_turn_log` / `get_session_llm_traces` / `get_session_llm_trace` |
| 模型/Provider | `model.get_models` / `set_default_model` / `get_default_model`；`provider.list_providers` / `setup_provider` / `update_provider_config` / `remove_provider` / `get_provider_models` / `fetch_models` / `get_available_models` |
| 记忆 | `memory.get_memory_config` / `update_memory_config` / `read_memory_file` / `write_memory_file` |
| Persona | `persona.create_persona` / `list_personas` / `get_persona` / `update_persona` / `delete_persona` / `resolve_persona` / `bind_persona_project` / `unbind_persona_project` |
| Prompt | `prompt.create_system_prompt` / `list_system_prompts` / `delete_system_prompt` / `set_default_system_prompt` / `get_default_system_prompt` / `list_catalog` / `save_override` / `reset_override` / `reset_all_overrides` |
| 设置/项目 | `settings.update_settings` / `get_settings`；`project.list_projects` / `create_project` / `delete_project` / `list_project_files` / `get_project_sessions` / `get_project_changes` / `get_project_diff` / `get_project_tree` / `search_project_files` / `read_project_file` / `get_project_file_pair`；`project.git_status` / `git_init` / `git_branches` / `git_log` / `git_commit` / `git_branch_create` / `git_branch_switch` / `git_branch_delete` / `git_pull` / `git_push` |
| 项目环境 | `project_env.scan_project` / `add_bound_project` / `list_bound_projects` / `remove_bound_project` / `sync_project` |
| Agents/子代理 | `agents.list_agents` / `get_agent` / `save_agent` / `delete_agent` / `render_agent` / `parse_agent`；`subagent.cancel` |
| 技能 | `skills.get_skills_env` / `list_skill_agents` / `list_installed_skills` / `get_skill_content` / `preview_skill_source` / `detect_legacy_skills` / `import_legacy_skills` / `install_skills` / `remove_skill` / `check_skill_updates` / `update_skills` / `list_market_top_skills` / `search_market_skills` |
| 工具/审批/澄清 | `tool.list_tools` / `toggle_tool` / `reset_tools` / `respond_tool_approval`；`clarification.respond` / `list_pending` / `get_pending` |
| 进程 | `shell.list_processes` / `kill_process` |
| 工具链 | `toolchain.list_runtimes` / `get_cached_runtimes` / `refresh_runtime` / `install_runtime` / `list_available_versions` / `refresh_version_cache` / `list_installed_versions` / `switch_runtime_version` / `uninstall_runtime_version` / `open_version_directory` / `get_runtime_install_dir` / `set_runtime_install_dir` / `validate_runtime` / `get_version_managers` / `set_active_manager` / `get_active_manager` / `install_manager_tool` / `suggest_runtime_for_command` / `set_runtime_default` / `get_runtime_default` / `resolve_version` / `check_runtime_updates` / `detect_path_conflicts` / `batch_install_runtimes` / `get_runtime_disk_usage` |
| MCP | `mcp.list_mcp_connections` / `add_mcp_server` / `remove_mcp_server` / `connect_mcp_server` / `disconnect_mcp_server` / `restart_mcp_server` / `get_mcp_server_logs` / `update_mcp_tool_config` / `update_mcp_startup_policy` / `get_mcp_connection_stats` |
| 生命周期/工作流 | `lifecycle.get_session_summaries` / `force_generate_summary` / `get_lifecycle_config` / `update_lifecycle_config`；`workflow.list_workflows` / `run_workflow` / `list_workflow_runs` / `pause_workflow_schedule` / `resume_workflow_schedule` / `get_workflow_run_detail` / `set_workflow_var` / `delete_workflow_var` / `list_workflow_vars` / `set_workflow_secret` / `delete_workflow_secret` / `list_workflow_secrets` / `generate_workflow` |

## 24. 代码分层、扩展点与不变量

### 24.1 扩展点速查

| 想新增 | 需要改哪里 |
|--------|------------|
| 新 RPC 方法 | `crates/protocol/src/methods.rs` 加常量 → `crates/server/src/dispatch.rs` 路由 → `crates/api/src/<模块>.rs` 实现 → 前端 `api/*.ts` 封装 |
| 新内置工具 | 在 `crates/agent/src/tools/` 实现并接入 `ToolRegistry::new()`；优先复用 `rig-tools`；在 `crates/core/src/tool_names.rs` 补名称常量 |
| 新 Provider | `crates/llm/src/catalog.rs` 的 `PROVIDER_SPECS` + `ClientKind` → `crates/llm/src/rig.rs` 构造分支 → 必要时更新 `crates/desktop/tauri.conf.json` 的 CSP `connect-src` |
| 新 Prompt | 在 `crates/core/src/prompts/builtin/` 加 Markdown，并注册到 `BUILTIN_SOURCES` 与 `ids.rs`；覆盖文件按同 id 生效 |
| 新 Agent 定义 | 可以用内置 profile，也可以在 `<config>/agents` 或 `<workspace>/agents` 放 Markdown；watcher 自动热加载 |
| 新前端页面/状态 | `frontend/src/components/` + `store/*Slice.ts` + `api/*.ts`；在 `App.tsx` 的 `currentView` 分发 |
| 新文件类型/项目分析 | `crates/features/src/workspace/`（tree/search/indexer）与 `crates/features/src/overview/` |
| 新工作流步骤 | `crates/core/src/workflow_models.rs` + `crates/features/src/workflow/` |
| 新嵌入式能力入口 | 在 `crates/sdk/src/lib.rs` 的 `Engine` 上封装已有 RPC（或直接用 `request_value`）；遵守 `sdk` 只依赖 `client`/`protocol`/`core` 的分层 |

### 24.2 必须保持的不变量

- **crate 依赖方向**不得反向（见 2.2）；`client` 只依赖 `protocol`；`server` 不依赖 `desktop`。
- **代码/配置零注释**：Rust 的 `//`、`///`、`//!`、`/* */`，前端的 `//`、`/* */`、JSDoc、JSX 注释，脚本/CSS/TOML/YAML/JSONC/`.gitignore` 注释全部禁止（shebang 除外）；说明写到 `docs/` 或 `docs/code-notes/`。
- **新增脚本只允许 Node `.js`/`.mjs`**，由 `Makefile.toml` 调用。
- **禁止按字节截断字符串**，统一用 `core::util::truncate_chars`（中文安全）。
- **不使用 `unwrap`/`expect`**（`clippy.toml` 禁用，`-D warnings` 全 workspace）；前端禁止 `as any`、`@ts-ignore`、`@ts-expect-error`。
- **Rig 约束**：裸 `rig = \"0.46\"`、`schemars = \"1.2\"`、provider 无 feature flag；工具失败必须透传 `ToolResult.is_error`。
- **数据库访问参数化**；API key 不硬编码、不打印敏感值；密钥优先走 keychain/配置封装。
- **AI 不主动 `git push`**；本地 commit / merge 是上限，推送由人来做。
- **同会话单活回合**：`TurnLogBook.reserve` 必须在第一个 `await` 之前完成占位；`session.cancel` 必须同时唤醒挂起审批（`approval.cancel_session`）与澄清（`clarification.cancel_turn`）。
- **事件 `seq` 单调递增**：客户端按 `EventCursor` 去重/补发；前端监听先注册再发流式请求。
- **工具审批不可绕过**（除显式白名单如 `ask_user`）；策略合并时 `deny` 优先；审批请求无限等待，仅回应 / 取消 / 断连 / 退出可结束等待。
- **外部入口只走本地 IPC**：桌面端与 SDK 都只通过 pipe 与 daemon 通信，不直接访问数据库；`--stdio` 仅用于测试与单进程调试。

## 25. 质量门与已知边界

### 25.1 命令入口与质量门

统一通过 `cargo make <task>` 执行：

| 目的 | 命令 |
|------|------|
| 查看全部任务 | `cargo make` |
| 本地复现 CI | `cargo make ci`（无代码注释 + fmt + clippy `-D warnings` + tsc + eslint + vitest + workspace Rust 测试 + ui build） |
| 文档与流程总检 | `cargo make docs-check`（无代码注释 + 提示词字面量 + 看板 + change 阶段门） |
| Rust 测试 | `cargo make rust-test` / `cargo make rust-test-one <test_name>` |
| server 集成测试 | `cargo make server-test` |
| 前端类型检查 / lint | `cargo make ui-typecheck` / `cargo make ui-lint` |
| 前端测试 | `cargo make ui-test` / `cargo make ui-test-one <file>` |
| 无代码注释校验 / 测试 | `cargo make no-comments-check` / `cargo make no-comments-test` |
| 看板校验 / 归档 | `cargo make board-check` / `cargo make board-archive` |
| change 校验 / 归档 | `cargo make flow-check` / `cargo make change-archive <name>` |
| 开发 / 打包 | `cargo make tauri-dev` / `cargo make tauri-build` |

测试与守卫：

- **Rust 测试**：各 crate 的 `tests/` 集成测试与模块内 `#[cfg(test)]` 单元测试，覆盖回合 harness、任务模式、工具审批、PromptCatalog、Agents 发现、记忆、生命周期、daemon 传输与客户端补发等。
- **前端测试**：Vitest + 组件测试（如 `SessionGitBadge.test.tsx`）与 store 测试。
- **流程约束**：有任务看板的仓库先建卡再开工；功能变更走 OpenSpec change（`proposal.md` 标 `grade`，`tasks.md` 列步骤；`standard`/`large` 还需要 specs，`large` 需要 design.md）；看板卡关联 PRD（`status: approved`）与 change，验收填 `verified: <sha>`，完成后归档卡与 change。

### 25.2 已知边界与演进点

- **CLI 与 daemon 共享本地数据**：桌面二进制的子命令（如 `agent toolchain ...`）直接访问本地目录/数据库，不经过 daemon，属于已知限制。
- **同会话单活回合**：发送中再次发送会返回 `Busy`；取消超时后强制标记 `cancelled`；不同会话可并发。
- **工作流调度器**：`cron` / `file_watch` 触发器与暂停/恢复接口已建模，但调度器未接入，当前以手动执行为主。
- **澄清持久化**：`clarification_sessions` 仓储与 `get_pending` 已提供，但实时交互主要走内存 broker；跨进程重启恢复需要继续接线。
- **MCP / 外部服务可用性**：MCP 连接失败只降级不阻塞启动；工具和 Provider 能力随外部服务变化。
- **技能依赖外部 `skills` CLI**：Node 版本不满足时技能管理页会显示环境缺失。
- **记忆无 embedding**：向量/图谱检索由外部 MCP 服务或文件内容承担。
- **上下文压缩**依赖模型 `context_window` 配置；未配置时不做按窗口压缩。

## 26. 文档索引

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
| PRD / 规格 / 路线图 | `docs/prd/`、`docs/specs/`（对外协议见 `docs/specs/daemon-protocol.md`）、`docs/roadmap/` |
