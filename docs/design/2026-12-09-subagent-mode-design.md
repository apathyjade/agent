# 子代理模式设计（OpenCode 式）

状态：待批准 · 2026-12-09

## 1. 背景与动机

现状：项目的"角色"是编译期静态表 `AgentProfile`（`crates/agent/src/workers/profile.rs`），由意图的 `role_config.preferred_roles` 以字符串引用；执行走 `WorkerKernel::run(profile, task)`（`crates/agent/src/workers/kernel.rs:86`）。

由此产生的限制（已核实）：

- 用户不能新增 agent，新增角色需改 Rust 重编译。
- 模型不能自选子代理；选择由意图策略/planner 确定性指定。
- 意图角色只在 fast 单步路径生效（`crates/api/src/intent_plan.rs:312`），deep 路径角色完全来自 planner（`intent_plan.rs:248,272`）。
- `AgentProfile` 的 `concurrency`/`model_tier`/`output_schema`/`review_rubric` 声明但运行时未消费。
- 会话表没有父子关系（`crates/core/src/db/repository.rs:87-108`），无法表达"子代理跑在子会话"。

目标是对齐 OpenCode 的子代理模式：**agent 是数据、模型按 description 自选、子代理在隔离上下文里执行并回报、父级用权限门控可启动哪些子代理**。

## 2. 目标 / 非目标 / 反目标

### 目标
1. agent 由 Markdown 文件定义（frontmatter + body 作 system prompt），支持全局与项目目录、分层合并、热加载。
2. `mode`：`primary` / `subagent` / `all`。
3. 暴露 `subagent` 工具，模型按 description 选择；父 agent 的 `subagent` 权限决定可否启动。
4. 子代理运行在独立子会话，全新上下文，只回报结果；支持后台运行并在完成后报告。
5. 每个 agent 可配 model/model 档位、工具与权限、步数、隐藏/颜色。
6. 复用 `WorkerKernel` / `ToolLoop`，不重写执行内核。

### 非目标
- 不移植 OpenCode 的 provider/plugin/marketplace 全生态。
- 不替换意图路由；意图继续负责分类与澄清。
- 不在本期实现与 OpenCode 完全一致的规则 DSL 语义（先映射到现有 `ToolPolicy` + 工具白名单，逐步增强）。
- 不做远程/多机。

### 反目标
- 不允许"文件定义"与"DB 里另存一份 agent"两套配置并存漂移。
- 不允许子代理静默扩权（权限未解析或未知 agent 必须失败关闭）。
- 不破坏现有意图计划、已有会话与 `role` 字符串引用。

## 3. 约束（现状事实）

- **分层**：`agent (agent-engine)` 不得向上依赖；`features` 可依赖 `agent-engine`（见根 `AGENTS.md`）。文件加载放 `features`，定义与执行放 `agent`。
- **执行内核**：`ToolLoop::run` 在每次运行时用 `registry.tool_runtime_in(allowed, workspace)` 构造工具集（`crates/agent/src/fast_loop.rs:228-235`），因此**按运行注入权限覆盖是可行的**，无需改共享注册表。
- **审批**：`ToolPolicy { allow_list, confirm_list }` + `ApprovalGate`（`crates/llm/src/provider.rs:89-140`；`crates/agent/src/tools/approval.rs`）。没有 allow/ask/deny 三态规则。
- **会话**：`sessions` 表无 `parent_session_id`（`repository.rs:87-95`）；`messages` 以 `session_id` 外键（`repository.rs:97-108`）。
- **回合模型**：`send_message_stream` 同步执行并持每会话 Busy 锁（`crates/api/src/session.rs:619-630`），后台子会话必须使用独立 session id 与 turn log。
- **事件**：`core::events::EventSink` + `crates/server/src/sink.rs`，可向父会话推进度/报告。
- **文件监听**：`notify = "7"` 已在 `crates/features/Cargo.toml:20`，`features/src/workspace/watcher.rs:68` 有现成用法。

## 4. 方案对比

| 方案 | 内容 | 取舍 |
|---|---|---|
| A（已选） | 文件定义 agent + `subagent` 工具 + 子会话 + 后台 + 热加载 | 最贴近 OpenCode；工程面最大 |
| B | DB 定义 agent + `subagent` 工具 | 贴合现有 DB/管理页；不能"仓库丢个 md 就复用"，需另做编辑 UI |
| C | 静态 profile 只加调度 | 最小；用户仍无法加 agent，不满足目标 |

选择 A 的理由：目标明确是 OpenCode 子代理模式，文件定义是它"可被其他工具/仓库复用"的核心；B/C 都拿不到这一点。

## 5. 详细设计

### 5.1 数据模型

新增 owned 类型（`crates/agent/src/workers/agent_def.rs`）：

```rust
pub enum AgentMode { Primary, Subagent, All }

pub struct PermissionRule {
    pub action: String,   // shell|edit|read|glob|grep|webfetch|websearch|subagent|*
    pub resource: String, // glob（路径/命令/agent id）
    pub effect: Effect,   // Allow | Ask | Deny
}

pub struct AgentDef {
    pub id: String,                 // 路径推导或 frontmatter.name
    pub description: String,
    pub mode: AgentMode,
    pub model: Option<ModelSpec>,   // provider/model/variant
    pub system: String,             // body
    pub tools: Option<Vec<String>>, // 工具上限（可选，与 permissions 取交集）
    pub permissions: Vec<PermissionRule>,
    pub steps: Option<usize>,
    pub hidden: bool,
    pub color: Option<String>,
    pub source: AgentSource,        // Global | Project(path)
    pub disabled: bool,
}
```

- `AgentProfile` 保留为**内置种子**，启动时转成 `AgentDef` 注入目录；同名文件定义覆盖内置。
- 新增 `ResolvedAgent`（owned、执行期视图）与 `AgentCatalog`（`HashMap<String, ResolvedAgent>`）。执行路径（`executor.rs`、`intent_plan.rs`、`session.rs`、`kernel.rs`）改为通过 catalog 解析，不再直接 `AgentProfile::by_name`。

### 5.2 发现、合并、热加载

- 目录（已定）：项目 `agents/**/*.md`（提交进仓库） + 全局 `~/.config/agent/agents/**/*.md`。子路径并入 id（`team/reviewer.md` → `team/reviewer`）。
  - 说明：项目 `.opencode/` 已被 gitignore（根 `AGENTS.md`），故不复用 `.opencode/agents`，改在仓库根 `agents/`。
- 合并：全局 → 项目；标量后者覆盖，权限规则追加（最后匹配生效），与 OpenCode 一致。
- 热加载：`notify` 监听两个目录，防抖后整体重解析为新的 `AgentCatalog`，原子替换 `AppState` 中的句柄（`RwLock<Arc<AgentCatalog>>`）；解析失败的文件跳过并 `log::warn`，不影响启动。
- 内置种子与文件定义同 id 时文件优先；文件被删除后回落到内置。

### 5.3 选择与 `subagent` 工具

- 新增 `crates/agent/src/tools/subagent.rs`，注册到 `ToolRegistry::new()`。
- 破环依赖：仿 `set_gate` 模式，工具持有 `Arc<dyn SubagentRunner>`，由运行时在装配后注入：

```rust
#[async_trait]
pub trait SubagentRunner: Send + Sync {
    async fn run(&self, parent_session: &str, agent_id: &str, prompt: &str) -> Result<Report>;
}
```

  实现放在能访问 providers/tools/catalog/db 的层（`api` 或 `agent` 的编排服务），避免 `ToolRegistry` 自引用。
- 工具 schema：`{ "agent": string, "prompt": string, "task_id"?: string }`；`task_id` 用于续跑已有子会话。工具描述中列出所有可见 `subagent`/`all` agent 的 id + description，供模型选择（对应 OpenCode 把 description 展示给模型）。
- 启动前检查父 agent 的 `subagent` 规则；`Deny`/未匹配到允许 → 失败关闭。

### 5.4 子会话与执行

一次 `subagent` 调用：

1. 建子会话行：`sessions(id, title, model_id, parent_session_id, agent_id, kind='subagent')`。
2. 用子 agent 的 system prompt + 用户 prompt 现造消息（复用 `agent_task_messages_with` 的同构逻辑），不带父会话历史。
3. `ToolLoop` 执行；工具集 = 父允许 ∩ 子 `tools`，并按子 `permissions` 编译出运行级 policy。
4. 子会话消息落库到子 `session_id`；事件经 `EventSink` 带上 `parent_session_id`/`agent_id` 推送，前端可嵌套展示。
5. 子任务产出 `Report`（最终 content + 结构化 metadata），作为回报内容；`subagent` 工具本身只返回 `task_id`（见 5.5）。

### 5.5 后台与并发（首版即后台）

子代理**一律后台运行**，`subagent` 工具不阻塞父回合：

1. 工具调用立即建子会话并 spawn detached tokio 任务，返回 `{ task_id, session_id, status: "started" }`。
2. 子任务用子 agent 的 system prompt + prompt 现造消息（不带父历史），`ToolLoop` 执行；消息落子 `session_id`。
3. 子代理**每次空闲**（一轮结束）经 `EventSink` 向父会话投递一条报告，事件带 `parent_session_id` / `agent_id` / `task_id`。
4. 父会话在空闲时消费报告：`BackgroundRuns` 维护 `task_id -> 状态/句柄`；父无活跃回合则发起一次"报告回合"（把报告作为合成系统消息喂给父模型），父忙则入队，等当前回合结束再投递。
5. 多轮：`subagent` 可用 `task_id` 续跑同一子会话；每次空闲都回报。

并发：不同子会话天然并行；同一父回合内的多个 `subagent` 调用并行 spawn。需要：

- 子会话独立 `turn_logs`，不与父会话 Busy 锁争用（`crates/api/src/session.rs:619-630`）。
- 父报告回合复用现有 `EventSink`/`Ui` 推送，避免与用户输入回合交叉写入。
- `BackgroundRuns` 生命周期挂在 `AppState`，进程退出时取消未完成任务。

### 5.6 权限（首版即 allow/ask/deny 三态）

规则：`PermissionRule { action, resource, effect }`，`effect ∈ {Allow, Ask, Deny}`；`action`/`resource` 支持 `*` 与简单 glob；**最后匹配生效**（宽规则在前、例外在后），与 OpenCode 一致。

编译为每次运行的 `RunPolicy`：

- 工具集：从 `agent.tools` 上限 ∩ 父允许开始，逐工具按 `action` 求值——`Deny` 移除，`Ask` 保留并进 `confirm_list`，`Allow` 进 `allow_list`。
- `action = subagent` 的规则单独求值，在 spawn 前判定父能否启动该子 id；`Deny`/无匹配 → 失败关闭。
- 子代理使用自己的 `RunPolicy` 运行，父级只负责"能否启动"。

实现：`ToolRegistry::tool_runtime_in` 扩展为 `tool_runtime_with_policy(allowed, workspace, RunPolicy)`，每次运行注入、不改共享注册表；`Ask` 继续走现有 `ApprovalGate`（`crates/agent/src/tools/approval.rs`）。

### 5.7 模型与步数

- `AgentDef.model`（provider/model/variant）优先；未配置则继承父会话模型。
- `model_tier` 保留：映射到设置里的 fast/strong 模型对；文件定义可直接给 `model`。
- `steps` 映射到 `ToolLoop` 的 `max_iterations`；与意图 `budget_cap` 取较小值。

### 5.8 与意图的关系

- `preferred_roles` 语义收敛：从"钉死执行角色"改为"默认子代理提示 / 允许集合"。
- 新增可选 `allowed_subagents: Vec<String>`（空 = 不额外限制，仍受父权限约束），对应 OpenCode 父级 `subagent` 网关。
- 旧意图的单一 `default_agent` 继续通过 `IntentRecord::preferred_roles()` 回落，但 routed config 改为走该方法（修 `router.rs:758` 绕过 effective 的不一致）。
- deep 路径 planner 给出的 `role` 通过 catalog 解析；未知 agent 告警并降级为无角色。

### 5.9 UI

- 设置页已有"Agent 配置"分区（`crates/desktop/frontend/src/components/settings/SettingsPage.tsx:238`）：本期展示 agent 列表、来源（内置/全局/项目）、mode、热加载状态；编辑仍在文件里，后续再加编辑器。
- 会话页：子会话以嵌套条目/徽标展示（`parent_session_id` 进入会话列表查询与 `PlanTimeline`）。

### 5.10 DB 迁移

- `sessions` 增加 `parent_session_id TEXT`、`agent_id TEXT`、`kind TEXT NOT NULL DEFAULT 'primary'`；加索引 `(parent_session_id)`。
- 迁移幂等：启动时检测列是否存在后 `ALTER TABLE`。不重建表。

### 5.11 分层与新增文件

| 层 | 文件 | 内容 |
|---|---|---|
| agent | `workers/agent_def.rs` | `AgentDef`/`ResolvedAgent`/`AgentCatalog`/权限规则 |
| agent | `tools/subagent.rs` | `subagent` 工具 + `SubagentRunner` trait |
| agent | `fast_loop.rs` / `tools/registry.rs` | 运行级 policy 覆盖 |
| features | `agents/`（新模块） | 文件发现、frontmatter 解析、合并、`notify` 监听 |
| api | `session.rs` 等 | 子会话生命周期、runner 实现、报告回投 |
| core | `db/repository.rs`、`db/models.rs` | 迁移与父子查询 |
| desktop | `frontend/src/.../SettingsPage.tsx`、会话视图 | 列表与嵌套展示 |

## 6. 分阶段交付

后台与三态权限均为首版内容，不后置。建议按依赖排序、每阶段可独立验证：

1. **数据与目录**：`AgentDef`/`ResolvedAgent`/`AgentCatalog` + 文件加载 + 合并 + 热加载 + 内置种子；设置页只读列表。
2. **权限内核**：三态 `PermissionRule` + glob + 最后匹配；`tool_runtime_with_policy`；单测覆盖 Deny/Ask/Allow 与 subagent 门。
3. **子会话与后台**：`sessions` 迁移 + `subagent` 工具 + `SubagentRunner` + `BackgroundRuns` + 完成/每轮报告回投。
4. **意图收敛**：`allowed_subagents`、`preferred_roles` 语义、修 `router.rs:758`。
5. **并发与 UI**：多子代理并行、子会话嵌套展示、agent 编辑（可选）。

## 7. 风险与缓解

- **`AgentProfile` owned 化改动面**：调用点集中在 `profile.rs`、`kernel.rs`、`executor.rs`、`intent_plan.rs`、`session.rs`。先引入 `ResolvedAgent` + catalog，内置转种子，逐步替换 `by_name`。
- **共享 `ToolRegistry` 的运行级权限**：`tool_runtime_in` 已是每次运行构造，扩参即可；避免全局变异。
- **Busy 锁 vs 后台子代理**：子会话独立 turn log；Phase 2 需定义父回合空闲判定。
- **热加载并发**：`ArcSwap`/`RwLock<Arc>` 原子替换；进行中的回合持有旧 catalog 快照。
- **目录约定偏离 OpenCode**：本项目 `.opencode/` gitignore，故用 `agents/`；需确认。

## 8. 已决定

1. **项目 agent 目录**：仓库根 `agents/`（可提交）；全局在 `~/.config/agent/agents/`。
2. **交付顺序**：首版即后台运行（不等同步版本先行）。
3. **权限首版**：首版即 allow/ask/deny 三态 + glob + 最后匹配生效。

## 9. 验收标准

- 在 `agents/` 放一个 `reviewer.md`，无需改代码、重启，模型即可通过 `subagent` 调用它；子会话独立落库、父会话收到报告。
- 无权限的子代理调用被拒绝；未知 agent 失败关闭并留日志。
- 现有意图计划与会话不回归；`cargo make ci` 通过。
