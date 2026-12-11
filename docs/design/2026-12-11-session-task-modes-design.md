# 会话任务模式（auto / TodoWrite / DAG）设计

状态：已批准 · 2026-12-11
关联：`docs/prd/thinking-chain-and-multi-agent.md`（本设计修订其 FR-6 的控制语义：由后端自动选路改为会话显式模式）
关联：`docs/design/2026-12-09-subagent-mode-design.md`（子代理基础设施）

## 1. 背景与动机

现状每轮消息由意图路由在后端选 `Fast / Deep / Orchestrate`，用户不可控；`orchestrate` 默认关闭，靠应用级开关灰度（`crates/llm/src/intent/mod.rs:17-28`、`three-tier-routing` 卡）。会话没有任务清单，前端只有 `chat / autonomous` 两种 mode（`crates/desktop/frontend/src/types/index.ts:614`）。

目标：把“任务表示 + 调度方式”变成会话显式模式，默认 `auto` 由 LLM 决定用线性清单还是 DAG；任务内容全部由 LLM 生成；用户可随时手动切换。

## 2. 目标 / 非目标 / 反目标

### 目标
1. 会话字段 `task_mode ∈ {auto, todo, dag}`，默认 `auto`。
2. `auto` 下模型通过调用 `todo_write` 或 `plan_dag` 自行选择，不增加额外路由调用。
3. 两种任务表示都由 LLM 生成；状态可持久化、可观测、可刷新恢复。
4. 手动选择优先：`todo` / `dag` 只暴露对应工具。
5. 任务状态与选择结果通过事件推给前端，渲染清单或 DAG 图。

### 非目标
- 不删除 `Fast / Deep / Orchestrate` 底层路径；本期只把任务表示的控制权前移到会话。
- 不做跨会话/分布式任务持久化。
- 不改审批模型与权限规则。

### 反目标
- 不维护两套完整 system prompt（避免漂移）。
- 不允许同一回合内模式振荡（不得先 todo 后 dag 反复切换）。
- 不允许静默丢任务或把未验证项标成完成。

## 3. 方案对比

| 方案 | 内容 | 取舍 |
|---|---|---|
| A | 双主 agent（todo / dag）+ 会话绑定 | 身份清晰、可按 agent 配模型；但两套提示需同步，中途切模式等于换 agent，状态迁移复杂 |
| B（已选） | 单主 agent + 模式门控工具 | auto 的决策即工具选择，零额外调用；与 `tool_runtime_in` 的按运行注入一致；提示只换一个片段 |
| C | 前置 LLM 判定器 | 决策显式可 trace；但每回合多一次 LLM 往返，与意图路由重复 |

选 B 的理由：改动面最小、无额外成本、提示不漂移。后续若需按模式配不同模型/步数，可把“模式片段”替换为两个薄 agent，公共提示与工具 schema 原样复用。

## 4. 详细设计

### 4.1 数据模型

- `Session.task_mode: String`，合法 `auto | todo | dag`，默认 `auto`（`crates/core/src/db/models.rs`）。
- 迁移 v14：`ALTER TABLE sessions ADD COLUMN task_mode TEXT NOT NULL DEFAULT 'auto';`（`crates/core/src/db/repository.rs` 迁移段）。
- 新表 `session_task_state(session_id TEXT PRIMARY KEY, mode TEXT NOT NULL, payload TEXT NOT NULL, updated_at TEXT NOT NULL)`：保存当前生效模式与任务载荷，供刷新恢复。
- 载荷：
  ```jsonc
  // todo_write
  { "kind": "todo", "todos": [ { "id": "t1", "content": "...", "status": "pending|in_progress|completed" } ] }
  // plan_dag
  { "kind": "dag", "rationale": "...", "nodes": [ { "id": "n1", "role": "explorer", "instruction": "...", "needs": ["n0"] } ], "edges": [ { "from": "n0", "to": "n1" } ] }
  ```

### 4.2 提示词三层

**不变层**：现有会话系统提示、人设、意图片段、记忆，顺序不变（`crates/api/src/session.rs:2551` `assemble_fast_messages`）。新增常量 `TASK_PROTOCOL_COMMON`：

```
[Task protocol: common]
- 先声明目标与完成标准，再开始任务。
- 任务状态必须真实：没有验证证据不得标记完成。
- 工具失败要如实上报；同一失败不要静默重试超过一次。
- 写操作遵守审批与工作区约束。
```

**模式片段**（唯一随模式变化，约 80–150 token，插在意图片段之后）：

```
[Task protocol: todo]
用 todo_write 维护任务清单：
- 每次调用重写整张表；同一时刻只有一个 in_progress。
- 完成一项立即标 completed；可增删项，但不得静默丢弃未完成项。
```

```
[Task protocol: dag]
动手前用 plan_dag 把目标拆成图：
- edges 只表达真实的数据/顺序依赖，无环。
- 只读节点可并行，写节点串行（除非按工作区分区）。
- 每个节点写清 role、instruction、需要哪些上游结论。
- 节点失败才重规划，不要每轮重建图。
```

```
[Task protocol: auto]
为本轮用户任务选择一种任务表示：
- todo_write：单线推进、可边做边改、独立子任务 < 2。
- plan_dag：≥ 2 个可独立推进的子任务，或 ≥ 3 个文件，或 ≥ 2 类角色可并发。
规则：只用一种；首次任务工具调用后本轮锁定；拿不准用 todo_write。
```

**工具 schema 层**承载格式契约（模型读工具 description）：
```jsonc
// todo_write
{ "todos": [ { "id": "t1", "content": "...", "status": "pending|in_progress|completed" } ] }

// plan_dag
{ "rationale": "...", "nodes": [ { "id": "n1", "role": "explorer", "instruction": "...", "needs": ["n0"] } ], "edges": [ { "from": "n0", "to": "n1" } ] }
```
`todo_write` 说明“整表重写、单一 in_progress”；`plan_dag` 说明“无环、只读可并行、写串行”。

### 4.3 工具与门控

- 两个工具在每次运行按回合构造（仿 `subagent_entry`）：绑定 `session_id`、`Arc<Mutex<Option<TaskMode>>>` 与持久化/执行服务。
- `ToolRegistry` 增加 `task_entries(turn)` 与 `tool_runtime_with_extras(allowed, base, extras, session_id)`（复数临时工具）。
- `prepare_turn` 按 `task_mode` 收窄 `allowed_tools`：`todo` → 仅 `todo_write`；`dag` → 仅 `plan_dag`；`auto` → 两者。
- 手动模式同时注入“另一模式不可用”的片段；模型硬调未暴露工具走现有 unknown-tool 拒绝。

### 4.4 auto 锁定

- 回合级 `Arc<Mutex<Option<TaskMode>>>`；首次调用任一任务工具即写入选择。
- 之后调用另一个工具返回错误：“本轮已选择 dag，请继续完成图/清单”。
- 选择与产物写入 `session_task_state`，并发事件 `task_mode_chosen` + `task_state_updated`。

### 4.5 执行语义

- `todo_write` 只维护清单，不执行任务；主 agent 继续用普通工具（read/edit/shell）逐个推进。
- `plan_dag` 把 `nodes/edges` 转成 `ExecutionPlan`，复用 `ExecutionRuntime::run` 的依赖感知调度（读角色并行、写角色串行），同步执行并把进度事件沿用 `plan_progress`；返回汇总文本给主 agent。

### 4.6 手动切换

- `set_session_task_mode(session_id, mode)` 写会话字段；下一回合快照生效，正在跑的回合不打断。
- 已有任务状态保留在 `session_task_state`；新回合用新表示，旧载荷不自动迁移。
- 切换后清空锁：auto 的锁定只作用于单回合。

### 4.7 前端

- 输入框下方三档切换（auto / TodoWrite / DAG），当前生效模式来自会话字段或 `task_mode_chosen`；无会话时选择的是待生效模式，建会话后应用。
- 任务面板二选一渲染：清单（状态勾选）或 DAG 图（节点状态 + 边）。
- 新事件走现有 event sink；刷新时通过 RPC 读 `session_task_state`。

## 5. 兼容与迁移

- 旧会话 `task_mode` 默认 `auto`；不调用任务工具时行为等价于现有工具循环，无任务面板。
- `orchestrate` 应用级开关保留，不冲突：DAG 模式直接进入 `plan_dag`，不依赖路由。
- 旧 `mode = autonomous` 保持读取兼容，不参与本设计。

## 6. 测试

- core：迁移幂等、`task_mode` 往返、`session_task_state` upsert/load。
- api：模式片段选择、工具白名单门控、auto 锁定与异种调用拒绝。
- agent：`todo_write` 状态校验与持久化；`plan_dag` 去重/引用/环校验；DAG 执行复用既有测试。
- 前端：模式切换、清单/DAG 渲染、事件更新。
- `cargo make ci` 全绿。

## 7. 风险

- 模型不调用任务工具：不强制，行为退化为普通循环；长任务靠 common 片段提示。
- DAG 工具同步执行会占用回合：沿用现有 runtime 的进度事件与预算，后续可改后台。
- 同一回合两工具混用：靠锁定拒绝，错误信息明确指引。
- SQL 列表多处重复：迁移后用集成测试固定往返，避免漏列。
