# 任务执行器拆分 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** todo 与 dag 各有独立执行器，共享节点执行；任务计划产出后执行器负责执行完。

**Architecture:** engine 层定义 `TaskExecutor` / `TaskNodeExecutor` / `TaskPlan` / `TaskRunOutcome`；api 层 `DagExecutor`（迁移现有 `dag_runner`）与 `TodoExecutor`（新增 `todo_runner`）实现；工具层 `todo_write` / `plan_dag` 只负责校验、落库、调用执行器。

**Tech Stack:** Rust（tokio / async_trait / rig Tool trait）、现有 `ToolLoop` 与 `TaskStateStore`。

**Spec:** `docs/superpowers/specs/2026-12-17-task-executor-split-design.md`

## Global Constraints

- 注释、文档用简体中文；标识符、错误 Display、事件名保持英文。
- 禁止 `unwrap` / `expect`（clippy `-D warnings`）；只用 `cargo make <task>`。
- 禁止 `git push`；每个任务结束本地 `commit`。
- DAG 调度行为（并发类、下游跳过、汇总截断）不得改变。
- 节点回合工具集不得包含 `todo_write` / `plan_dag`。

## Review Focus

1. `TodoExecutor` 顺序语义：一项失败即停，剩余项保持 pending，摘要正确。
2. DAG 回归：现有 `dag_runner` 测试全绿，行为无漂移。
3. 节点嵌套：节点回合拿不到任务工具。
4. `turn_harness`：不再因 pending todo 续跑；收尾提示保留未完成项。
5. 状态事件：每次状态变更都经 `TaskStateStore::save`。

---

### Task 0: 文档与变更记录

- [x] PRD / 卡片 / OpenSpec change / 设计 / 本计划已建。

### Task 1: engine 接口

**Files:**
- Create: `crates/agent/src/tools/task_executor.rs`
- Modify: `crates/agent/src/tools/mod.rs`

- [ ] **Step 1: 定义类型**

```rust
#[async_trait]
pub trait TaskExecutor: Send + Sync {
    async fn run(&self, plan: TaskPlan) -> Result<TaskRunOutcome, TaskExecError>;
}

#[async_trait]
pub trait TaskNodeExecutor: Send + Sync {
    async fn run_node(&self, node: TaskNode) -> Result<String, String>;
}

pub enum TaskPlan { Todo(Vec<TodoItem>), Dag(DagRequest) }
```

- [ ] **Step 2: `cargo make rust-check` 通过**

### Task 2: TodoExecutor（TDD）

**Files:**
- Create: `crates/api/src/todo_runner.rs`（`lib.rs` 加 `pub mod todo_runner;`）
- Test: 同文件 `#[cfg(test)]`

- [ ] **Step 1: 先写失败测试**（`MockNodeExecutor` 返回固定输出 / 指定项失败）：
  - 三项全部成功 → 顺序执行 3 次，状态全 completed，摘要 `3/3`
  - 第二项失败 → 只执行 2 次，第一项 completed、第二项 failed、第三项 pending
  - 空清单 → 不执行，摘要 0 项
- [ ] **Step 2: 跑测试确认失败**：`cargo make rust-test-one todo_runner`
- [ ] **Step 3: 实现**：取第一个 `pending`/`in_progress` → 标 `running` 落库 → `run_node` → 标 `completed`/`failed` 落库；摘要截断。
- [ ] **Step 4: 跑测试确认通过**

### Task 3: DAG 迁移

**Files:**
- Modify: `crates/api/src/dag_runner.rs`
- Modify: `crates/agent/src/tools/plan_dag.rs`

- [ ] **Step 1: `HarnessDagRunner` 实现 `TaskExecutor`**（`TaskPlan::Dag` → 现有 `run_dag`）；`HarnessNodeExecutor` 实现 `TaskNodeExecutor`（内部复用现有 `execute`）。
- [ ] **Step 2: `plan_dag` 工具字段改为 `Arc<dyn TaskExecutor>`**，`DagRunner` trait 删除；测试 `MockRunner` 改为实现 `TaskExecutor`。
- [ ] **Step 3: 节点工具集剔除任务工具**（`dag_runner` 解析 allowed tools 处过滤 `todo_write` / `plan_dag`）。
- [ ] **Step 4: 跑 DAG 相关测试确认全绿**：`cargo make rust-test-one dag`

### Task 4: 接入 todo_write 与 harness

**Files:**
- Modify: `crates/agent/src/tools/todo_write.rs`
- Modify: `crates/agent/src/tools/registry.rs`（注入执行器，同 `set_shell_processes`）
- Modify: `crates/api/src/session.rs`（`build_task_tool_entries` 构造执行器）
- Modify: `crates/api/src/turn_harness.rs`（删续跑判据）

- [ ] **Step 1: 先写失败测试**：`todo_write` 有执行器时返回执行摘要、无执行器时报「任务执行器未启用」。
- [ ] **Step 2: 实现**：保存后 `executor.run(TaskPlan::Todo(items))`，结果作为工具输出；`None` 保持原行为或明确报错（按测试）。
- [ ] **Step 3: harness 删除 pending todo 续跑**（保留收尾清单）；对应 harness 测试改为「不续跑」。
- [ ] **Step 4: 跑测试确认通过**

### Task 5: 验证与收尾

- [ ] **Step 1: 全量验证**

Run: `cargo make rust-clippy && cargo make rust-test && cargo make docs-check`
Expected: 全部通过（pre-existing 失败记录在案）。

- [ ] **Step 2: 勾选 change tasks.md、`cargo make board-check`、本地 commit**
