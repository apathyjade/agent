# 任务执行器拆分设计（todo / dag 两个独立执行器）

日期：2026-12-17
状态：待批准
关联：`docs/prd/` 暂无（待建）、任务卡待建

## 意图

任务计划一旦产出（`todo_write` 的线性清单或 `plan_dag` 的依赖图），就由**对应的执行器**一步步执行完，而不是把执行权交回主模型、由它在主循环里自由发挥。todo 与 dag 是两种独立的任务执行逻辑，各自有执行器，共享执行基础设施。

## 现状（证据）

- `todo_write` 只落库（`crates/agent/src/tools/todo_write.rs:74`），没有执行器；执行其实靠 `turn_harness` 的续跑判据（`turn_harness.rs:266,356`：还有 pending 项且预算未耗尽就继续主循环）。
- `plan_dag` 已有独立执行器：`DagRunner` trait（`plan_dag.rs:69`）→ `HarnessDagRunner`（`crates/api/src/dag_runner.rs`），节点按依赖并发、每节点一个隔离 `ToolLoop` 回合、状态落库并推 `task_state_updated`，整图跑完把摘要返回主模型。
- 两者共用一把任务锁、同一张 `session_task_state` 表、同一个 `TaskStateStore`（`crates/api/src/task_runtime.rs`）。
- `TaskMode`（auto/todo/dag）+ `task_protocol` 提示词决定模型用哪种；DAG runner 只在 `Auto | Dag` 模式注入（`session.rs:2604`）。

## 目标 / 非目标

**目标**

- 抽出统一的任务执行器接口，`TodoExecutor` 与 `DagExecutor` 各自实现调度逻辑。
- 任务计划产出后由执行器执行到终态；执行期间主模型不介入逐项处理。
- 共享：节点回合执行、状态持久化、状态事件、失败/终态语义、摘要渲染。
- 分离：调度（线性顺序 vs 依赖图并发）。

**非目标**

- 不改 `intent_plan`（执行计划）的执行器，那是另一条链路。
- 不做节点输出的实时流式展示（仍靠 `task_state_updated` 刷新）。
- 不改 DAG 的并发类与依赖语义。
- 不改任务锁（仍是 todo/dag 互斥）。

## 方案

- **A（选用）**：在 engine 层定义 `TaskExecutor`，两个实现；turn harness / api 只按 `TaskMode` 选执行器。
- B：只给 todo 补执行器，DAG 不动。两个执行器接口不统一，后续还会漂移。
- C：只写边界文档，代码不动。不满足「按任务执行完」。

用户选择 A。

## 设计

### 接口（engine 层，如 `crates/agent/src/tools/task_executor.rs`）

```rust
/// 任务执行器：一次执行把任务载荷推进到终态，返回给主模型的摘要。
#[async_trait]
pub trait TaskExecutor: Send + Sync {
    async fn run(&self, request: TaskRunRequest) -> Result<TaskRunOutcome, TaskExecError>;
}

/// 任务载荷：两种任务类型。
pub enum TaskPlan {
    Todo(Vec<TodoItem>),
    Dag(DagRequest),
}

pub struct TaskRunOutcome {
    pub summary: String,
    pub completed: usize,
    pub failed: usize,
    pub skipped: usize,
}
```

### 单节点执行（共享）

```rust
/// 执行单个任务项：隔离回合、不写父会话消息。
#[async_trait]
pub trait TaskNodeExecutor: Send + Sync {
    async fn run_node(&self, node: TaskNode) -> Result<String, String>;
}
```

- DAG 的 `HarnessNodeExecutor` 迁移为实现该 trait；todo 复用同一实现（无 role 时用会话默认角色/模型）。
- 节点回合沿用现有隔离语义：`ToolLoop`、每节点 `max_iterations`、整图 `total_turns` 预算。

### 调度（分开）

- `TodoExecutor`：严格顺序。取第一个 `pending`（或已有 `in_progress`）项 → 标 `running` 落库 → `run_node` → 标 `completed` / `failed`。失败即停，剩余项保持 `pending`，摘要报告失败项。
- `DagExecutor`：现有 `run_dag` 的依赖调度（并发类、跳过下游、汇总截断）原样迁入，行为不变。

### 状态与事件

- 状态变更仍只经 `TaskStateStore::save` 落库并触发 `task_state_updated`；前端 `TaskPanel` 已渲染 todo/dag 的状态，预计无需改动。
- 执行结束时把摘要作为工具结果返回主模型（现有 DAG 模式）。

### 接入

- `build_task_tool_entries`（`session.rs:2628`）按 `TaskMode` 注入 executor：todo 模式注入 `TodoExecutor`，dag/auto 注入 `DagExecutor`。
- `todo_write` 工具调用从「只落库」改为「落库后交给 `TodoExecutor::run`」；`plan_dag` 保持「交给 `DagExecutor::run`」。
- `turn_harness` 删除 todo 续跑判据（执行器接管后不再需要主循环续跑）。

## 我的决定（可推翻）

- 执行器在工具调用内部同步跑完（与现有 DAG 一致），不由 harness 驱动。
- todo 项隔离执行（独立子回合），与 DAG 节点一致；不做主循环内执行。
- todo 项无 role，用会话当前角色与模型；不新增 per-item 配置。
- 失败即停（顺序语义），不做自动重试。

## 审视补充（2026-12-17）

- **硬约束：节点回合必须屏蔽任务工具**（`todo_write` / `plan_dag`）。节点与主回合共用工具注册表，不屏蔽会在执行器内部递归嵌套（现状 DAG 已可能发生，A 之后 todo 也会）。实现时从节点允许工具集中剔除。
- `turn_harness` 只删「还有 pending todo 就继续主循环」的判据；收尾提示里的未完成事项清单保留（失败时向用户展示）。
- todo 执行器与 DAG 共用 `RunContext` 的 `total_turns` 预算与每节点 `max_iterations`。
- 取消语义：执行器在工具调用内同步运行，用户中止回合时能否中断节点循环沿用现有 DAG 行为，不在本期改动。
- `TaskExecutor::run(&self, plan: TaskPlan)`：执行器实例在构造时携带存储与运行上下文（同 `HarnessDagRunner::new(store, context, executor)`），接口本身不依赖 api 层类型。


## 留给实现者

- 节点状态的持久化细节（payload JSON 结构是否统一 todo/dag）。
- `TaskNode` 的字段（id、role、instruction、intent_id、needs）。
- 测试面：TodoExecutor 顺序与失败停止、DagExecutor 迁移回归、共享节点执行、harness 不再续跑。
