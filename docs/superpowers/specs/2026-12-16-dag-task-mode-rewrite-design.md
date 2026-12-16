# DAG 任务模式重写设计（基于 TurnHarness）

> 日期：2026-12-16
> 状态：已批准
> 关联：`docs/superpowers/specs/2026-12-15-unified-turn-harness-design.md`、`docs/design/2026-12-11-session-task-modes-design.md`

## 1. 背景

2026-12-15 的 `unified-turn-harness` 重构在收敛任务模式时一并删除了 DAG 任务模式（`TaskMode::Dag`、`plan_dag` 工具、`TurnDagRunner`、DAG 调度执行、`task_protocol.dag.md` 与前端 DAG 视图；提交 `6c0d0f6`、`40a6f3a`、`86862e5`）。这次删除超出了“统一执行链路”的必要范围。

本设计把 DAG 任务模式按原产品语义重新加回，**不恢复**已删除的 `ExecutionRuntime` / `orchestrator` / `workers` / `TaskGraph` / `TurnDagRunner` 链路，节点执行改基于当前 `TurnHarness` 重写。

## 2. 目标 / 非目标

**目标**

- 恢复三档会话任务模式 `auto / todo / dag`，手动 `dag` 与 `auto` 下由模型选择 DAG。
- 恢复 `plan_dag` 工具及草稿参数结构：`rationale`、`nodes[{id, role, instruction, needs}]`、`edges[{from, to}]`，校验规则与原先一致。
- `plan_dag` 作为模型工具调用同步执行整张图，并把完成/失败摘要作为工具结果回给主模型；保持“首轮主模型决定清单或 DAG”的产品流程。
- 重写 DAG 调度器：依赖就绪、只读角色并发、写角色串行、角色工具收窄、上游结论注入、失败阻断下游、支持取消。
- 恢复前端三档切换与 DAG 面板；补齐节点运行状态/结果落库与实时推送（旧实现丢弃进度事件）。

**非目标**

- 不恢复 `crates/agent/src/orchestrator/*` 旧运行时、`workers/*`、`TaskGraph`、`ExecutionRuntime`、`TurnDagRunner`。
- 不做工作区分区、DAG 并发度配置项（沿用旧非目标：读写隔离靠写角色串行）。
- 不改 `task_state_updated` / `task_mode_chosen` 等既有事件契约名与语义，不改会话/provider 数据结构。
- 不引入外部 agent/工作流框架。
- 不新增用户可见的“停止/取消回合”按钮或取消 RPC：当前产品没有回合级取消通道，本次只做内部尽力而为的 abort（父 future 被 drop 或进程退出时中止运行中的节点任务）。

**实现者已定的调用（设计阶段决定）**

- 节点执行**静默**：不向父会话推送 `stream_chunk` / `execution_log`，不把节点消息写入父会话或会话列表；节点进展只通过 `task_state_updated` 展示。实现上新增内部非流式节点回合入口，复用 `TurnHarness` / `ToolLoop` 与工具体系，不复用会推流的 `send_message_stream`。
- 节点**不创建子会话记录**：每次节点运行是绑定父会话 id（用于工作目录、工具、审批、预算）的临时内存回合，角色提示 + 节点消息构成独立消息列表；因此不涉及 `kind` 过滤或 agent `AgentMode` 对子会话的限制。
- 角色解析：沿用现有角色解析口径（运行时 agent 目录定义优先，回退内置 `AgentProfile::by_name`）；若命中 `AgentMode::Primary` 的目录项或未知角色，记录 warn、按默认角色执行并强制串行。

## 3. 方案取舍

- **A. 新 `DagRunner` + 每节点独立 `TurnHarness` 回合（选定）**：保留旧 DAG 的并发/角色/依赖语义，基于当前链路重写。代价是新增节点调度、隔离执行、取消与进度持久化。
- **B. 单回合内串行推进 DAG**：改动小，但无角色隔离与并发，DAG 退化为图状清单，不满足“相同功能”。
- **C. 只恢复声明与展示**：`plan_dag` 只保存图不执行，差距最大。

选择 A。用户确认的口径：产品层流程与旧行为一致，内部实现重写。

## 4. 产品层契约（与旧实现保持一致）

1. **首轮选型**：用户消息首轮主模型可见 `task_protocol.common + task_protocol.<mode>` 与对应任务工具：
   - `auto`：暴露 `todo_write` 与 `plan_dag`；`auto.md` 保留旧阈值（可独立推进子任务 ≥2、涉及 ≥3 文件、可并发角色 ≥2 选 `plan_dag`，拿不准用 `todo_write`）。
   - `todo`：只暴露 `todo_write`；`dag`：只暴露 `plan_dag`。
2. **回合锁定**：`TaskTurn` 每回合共享；首次调用任一任务工具锁定本轮模式，随后调用另一种报 `任务模式已锁定为 '<mode>'，请继续使用该表示方式`。手动模式构造时预置锁定。切换只影响下一回合。
3. **同步阻塞工具语义**：`plan_dag` 在一次工具调用内完成校验 → 锁定 → 写入 `kind:"dag"` 初始状态 → 调度执行 → 返回摘要字符串（旧文案形如 `dag completed: X of Y steps`，重写后附各节点结果概要并按 `core::util::truncate_chars` 截断）；失败返回错误摘要。主模型拿到工具结果后继续本回合收尾。
4. **图校验**（沿用旧规则）：节点非空；`id` 非空且唯一；`needs` 引用存在且非自身；`edges` 两端存在且非自环；Kahn 拓扑检测依赖环；失败关闭且不落库、不锁定。
5. **调度语义**：
   - 就绪 = 所有上游（`needs` ∪ `edges`）节点已完成。
   - 就绪节点中，角色为 `ConcurrencyClass::ReadParallel` 且有效工具全为只读的节点可并发（同一批 `join_all`）；其余（`WriteSerial` / `Exclusive` / 未知角色）串行独占执行；并发批结束后才轮到写节点。
   - 角色解析：优先当前 agent 目录同名定义，回退内置 `AgentProfile::by_name`；未知角色记录 warn，按默认角色执行并强制串行。
   - 节点上下文：角色提示 + 节点 `instruction` + 整图 `rationale` + 直接上游节点结果摘要；不继承父会话消息历史。
6. **前端展示**：`TaskModeSwitch` 恢复「自动 / 清单 / DAG」；`TaskPanel` 按 `task.kind` 渲染，DAG 显示节点（role、instruction、状态、依赖，`needs` 与 `edges` 合并去重推导）与进展。

## 5. 架构设计

### 5.1 core：模式与提示词

- `crates/core/src/task_mode.rs`：`TaskMode` 恢复 `Dag` 变体；`as_str() -> "dag"`；`parse("dag") -> Some(TaskMode::Dag)`，移除“历史值降级为 todo”的兼容分支（库中 `dag` 旧记录恢复为 dag 模式）。
- `crates/core/src/prompts/ids.rs`：新增 `TASK_PROTOCOL_DAG`，加入 `ALL`。
- `crates/core/src/prompts/builtin/task_protocol/dag.md`：重写回中文提示片段（强制先用 `plan_dag` 拆图；edges 只表达真实依赖、无环；只读并行/写串行；每节点写清 role、instruction、需要的上游结论；节点失败才重规划，每轮不重建图）。
- `crates/core/src/prompts/builtin/task_protocol/auto.md`：补回 `todo_write` / `plan_dag` 选型阈值与“只用一种、首次锁定、拿不准用 todo_write”。
- `crates/api/src/task_protocol.rs`：`task_protocol_text` 按模式取对应片段；`allowed_task_tools` 恢复 `Auto => [todo_write, plan_dag]`、`Todo => [todo_write]`、`Dag => [plan_dag]`。

### 5.2 agent：`plan_dag` 工具重写

新建 `crates/agent/src/tools/plan_dag.rs`（不复制旧执行实现，只保留工具契约）：

- 参数 `PlanDagArgs { rationale, nodes: Vec<DagNode>, edges: Vec<DagEdge> }`，`DagNode { id, role, instruction, #[serde(default)] needs }`，`DagEdge { from, to }`，均 `deny_unknown_fields`，实现 `JsonSchema`/`Deserialize`/`Serialize`。
- 校验函数与旧规则等价并单测覆盖。
- `DagRunner` trait（定义在 agent 层，`api` 实现）：
  ```rust
  #[async_trait]
  pub trait DagRunner: Send + Sync {
      async fn run(&self, session_id: &str, request: DagRequest) -> Result<String, String>;
  }
  ```
- `PlanDag` 持有共享 `Arc<TaskTurn>` 与 `Arc<dyn DagRunner>`；执行顺序：`validate` → `turn.claim(TaskMode::Dag)`（失败即返回，不执行）→ 由 runner 内部负责初始落库与调度（或工具先落初始 payload 再调 runner；实现须保证初始 `pending` 状态在首个节点启动前已落库）→ 返回 runner 结果。
- 工具元数据：名 `plan_dag`；描述说明“把目标拆成依赖图并执行”；单测覆盖与 `todo_write` 共用锁的双向互斥。

### 5.3 api：任务工具注入

- `crates/api/src/session.rs`：`task_tool_entries`（现约 2981-3009 行）按 `allowed_task_tools(mode)` 构造 tool extras：
  - 每个回合只建一个 `TaskTurn`：`auto` 用 `TaskTurn::new`（未锁定），`todo`/`dag` 用 `TaskTurn::pinned`。
  - `todo_write` 与 `plan_dag` 共享同一个 `Arc<TaskTurn>`；`plan_dag` 注入 api 层实现的 `DagRunner`。
  - `auto` 两工具都注入；`todo`/`dag` 仅注入对应工具；子代理或工具关闭时不注入。
- 提示词注入点（现约 1652-1666 行）继续用 `task_protocol_text`，`Dag` 分支补齐。
- RPC `update_session_task_mode` 接受 `dag`；会话创建/读取/持久化不破坏 `auto|todo|dag` 文本值。

### 5.4 api：`DagRunner` 重写（核心）

新建 `crates/api/src/dag_runner.rs`（或并入 `task_runtime.rs`，实现阶段取更小改动），实现 `DagRunner`：

- **调度状态机**：
  - 节点状态：`pending / running / completed / failed / skipped`。
  - 主循环：计算就绪集合 → 分类为可并发只读批/串行写节点 → 执行 → 回写状态/事件 → 直到全部完成或失败/取消。
  - 初始 payload：`{kind:"dag", rationale, nodes:[{id,role,instruction,needs,status:"pending"}], edges}`。
- **并发与隔离**：
  - 同批只读节点用 `futures::future::join_all` 并发，无并发上限（同旧实现）；写节点逐个串行，执行期间不调度其他节点。
  - 每个节点是一次临时内存回合：绑定父会话 id（供工作目录、工具、审批与预算使用），消息列表只含角色系统提示 + 节点输入（不继承父会话历史），不创建子会话记录、不推流（见第 2 节已定调用）。工具集 = 角色边界 ∩ 会话/意图工具上限（复用 `effective_tools_for_role` 或等价逻辑），执行走当前 `TurnHarness`/`ToolLoop` 非流式入口与同一审批/权限策略。
  - 节点执行入口为 api 内新增的内部非流式回合函数，复用 `TurnHarness` 段循环与 `ToolLoop` 工具执行；不复用会推 `stream_chunk` 的 `send_message_stream` 与 `subagent_runner` 的异步后台路径。
  - 角色解析：运行时 agent 目录定义优先、回退内置 `AgentProfile::by_name`；命中 `AgentMode::Primary` 的目录项或未知角色时记录 warn，以默认角色执行且强制串行。
- **输入拼接**：节点用户消息 = 图 `rationale` + 本节点 `instruction` + 直接上游节点结果摘要（每个上游结果按 `truncate_chars` 限长）。仅直接上游，不传全图。
- **失败与重规划**：
  - 节点失败：标记 `failed` 并记录错误摘要；不再调度新节点，未开始的下游标记 `skipped`（已在跑的节点等待结束或取消）；返回 `Err` 给 `plan_dag` 工具（转成工具错误/结果交给主模型）。
  - 同一回合允许再次调用 `plan_dag` 重规划（`TaskTurn::claim(Dag)` 幂等通过），新图覆盖旧 payload 并重新调度。
- **取消与预算**：
  - 不新增用户可见取消通道；节点任务持有可协作中止的句柄，父回合 future 被 drop（含外层任务 abort / 进程退出）时中止尚在运行的节点任务，剩余节点标记 `skipped`；工具调用返回中止错误摘要。
  - 节点自身复用 `TurnHarness` 默认预算配置；整图受父回合 wall-time 约束，不新增调参入口。
- **状态与事件**：
  - 每次节点状态变化（初始 pending、running、completed/failed/skipped 及结果）经 `TaskStateStore`（`DbTaskStateStore`）写 `session_task_state` 并触发 `task_state_updated`；`task_mode_chosen` 沿用现有仅一次语义。
  - 前端重连/切换会话通过 `getSessionTaskState` 恢复最新图状态。
  - 持久化结果文本必须截断（统一 `core::util::truncate_chars`），不得按字节切片；payload 为合法 JSON。

### 5.5 前端

- `crates/desktop/frontend/src/types/index.ts`：`TaskMode` 加 `'dag'`；新增 `DagNode`/`DagEdge`/节点状态；`TaskState` 改为判别联合（`kind:'todo'` 带 `todos`；`kind:'dag'` 带 `rationale/nodes/edges`）。兼容后端旧文本 payload 的兜底解析。
- `TaskModeSwitch.tsx`：三档「自动 / 清单 / DAG」，沿用 pending 模式（无会话时切换待生效）。
- `TaskPanel.tsx`：`task.kind === 'dag'` 时渲染任务图：标题「任务图」+ 节点数 + `rationale`；节点显示 `id`、role 徽标、`instruction`、依赖（`needs` 与 `edges` 合并去重）、状态标记（pending/running/completed/failed/skipped），可选展示结果/错误摘要；`todo` 分支保持现状。
- `sessionSlice.ts` / `App.tsx`：`setTaskMode` 支持 dag 并清空/更新 `taskState`；`task_state_updated` 已通用，无需改名。

## 6. 改动范围

| 层 | 文件 |
|---|---|
| core | `crates/core/src/task_mode.rs`、`prompts/ids.rs`、`prompts/builtin/task_protocol/{auto,dag}.md`、测试 |
| agent | 新增 `crates/agent/src/tools/plan_dag.rs`、`tools/mod.rs` 导出、锁/校验单测 |
| api | `task_protocol.rs`、`session.rs`（task_tool_entries / 提示词 / 模式 RPC）、新增 `dag_runner.rs`（或 `task_runtime.rs` 内实现）、`lib.rs`、测试 |
| protocol/server | 无接口改名；如需新事件字段仅扩展 `task_state_updated` payload |
| 前端 | `types/index.ts`、`TaskModeSwitch.tsx`、`TaskPanel.tsx`、`sessionSlice.ts`、测试 |
| 文档 | PRD、OpenSpec change、任务卡、提示词文档同步 |

## 7. 验证

- Rust 单测：
  - `task_mode` 三档解析与持久化往返（含原 `dag` 会话不再降级）。
  - `task_protocol` 各模式提示词与工具名单；提示词目录包含 dag 片段。
  - `plan_dag` 校验（空图/空 id/重复 id/未知依赖/自依赖/自环/环）、锁定、与 `todo_write` 双向互斥。
  - `DagRunner`：依赖顺序、只读并发/写串行分区、上游结论只注入直接上游、未知角色/主角色串行回退、失败阻断下游并回报、父 future drop 时中止节点、同一回合重规划、payload 状态与 `task_state_updated` 推送次数/内容、结果截断、节点不产生子会话且不推流。
  - 会话层：`auto` 同时注入两工具、手动模式只注入一个、`update_session_task_mode("dag")` 生效。
- 前端测试：三档模式切换与 pending 模式；`TaskPanel` 对 dag payload 的节点/依赖/状态渲染；会话恢复 dag 状态。
- 命令：`cargo make rust-test`、`cargo make ui-test`、`cargo make ui-typecheck`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`（必要时 `rust-clippy`）。
