# 会话任务模式实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 给会话加 `task_mode ∈ {auto, todo, dag}`，默认 auto；LLM 通过 `todo_write` / `plan_dag` 生成任务并选择表示；手动模式收窄工具；状态可持久化与展示。

**Architecture:** 单主 agent + 模式门控工具（方案 B）。提示词只替换一个 `task_protocol` 片段；两个任务工具绑定回合级锁定状态与持久化/执行服务；DAG 工具把图交给现有 `ExecutionRuntime`。

**Tech Stack:** Rust（core / agent / api / desktop Tauri）、rusqlite、Rig Tool、React 19 + TypeScript + Zustand。

**Spec:** `docs/design/2026-12-11-session-task-modes-design.md`

## Global Constraints

- 注释与文档用简体中文；标识符、`log::`、错误 Display 用英文。
- 禁止 `unwrap` / `expect`（`crates/desktop/clippy.toml`）；`cargo make ci` 必须绿。
- 不新增 PowerShell/Bash/Python 脚本；命令一律 `cargo make <task>`。
- 数据库 SQL 全部参数化；迁移必须幂等，旧库可读。
- 后端任务工具在 `agent` crate，不能反向依赖 `api`；通过 trait 注入实现。

## Review Focus

- 旧库没有 `task_mode` 列时启动不能崩，读取回落到 `auto`。
- `auto` 回合先调 `todo_write` 再调 `plan_dag` 时必须失败关闭，不能两条任务线并存。
- 手动 `todo` / `dag` 模式下另一个工具必须不可见，模型调用返回 unknown-tool 错误。
- `plan_dag` 输入含未知节点引用、重复 id 或环时必须拒绝且不执行任何节点。
- 任务状态刷新后必须与最后一次工具调用一致（不能只存在前端内存）。
- 无任务工具调用的普通聊天不能被任务片段干扰。

---

### Task 1: 数据模型与迁移

**Files:**
- Modify: `crates/core/src/db/models.rs:49-101`
- Modify: `crates/core/src/db/repository.rs:690-760`（迁移段）、建表段
- Modify: `crates/core/src/db/session_repo.rs`（INSERT / 三处 SELECT / 新方法）
- Test: `crates/core/src/db/repository.rs` 测试模块、`crates/core/src/db/session_repo.rs` 测试

**Interfaces:**
- Produces:
  - `Session.task_mode: String`（serde default `"auto"`）
  - `pub fn default_task_mode() -> String`
  - `RusqliteRepository::update_session_task_mode(&self, id: &str, mode: &str) -> Result<()>`
  - `SessionTaskState { session_id, mode, payload, updated_at }`
  - `upsert_session_task_state(&self, state: &SessionTaskState) -> Result<()>`
  - `load_session_task_state(&self, session_id: &str) -> Result<Option<SessionTaskState>>`

- [ ] **Step 1: 写失败测试**：新建临时库 → 创建带 `task_mode: "dag"` 的会话 → 读回断言 `dag`；调用 `update_session_task_mode` 改 `todo` 再读；upsert 任务状态后 load 断言 payload 一致。
- [ ] **Step 2: 运行** `cargo make rust-test-one <test_name>`，期望编译失败 / 方法不存在。
- [ ] **Step 3: 实现**：加字段与默认值；迁移 v14 用 `pragma_table_info` 判重后 `ALTER TABLE`；建 `session_task_state` 表；更新 INSERT 与全部 SELECT 列表及 `row.get` 索引；实现两个状态方法。
- [ ] **Step 4: 运行测试**，期望 PASS。
- [ ] **Step 5: 提交** `feat(core): add session task mode and task state persistence`。

### Task 2: 任务协议片段

**Files:**
- Create: `crates/api/src/task_protocol.rs`
- Modify: `crates/api/src/lib.rs` 或 `mod.rs` 声明
- Modify: `crates/api/src/session.rs:990-1010`（`system_fragments`）
- Test: `crates/api/src/task_protocol.rs` 测试模块

**Interfaces:**
- Consumes: `agent_core::task_mode::TaskMode`（Task 1 可同文件补枚举，或放 `crates/core/src/task_mode.rs`）
- Produces:
  - `pub enum TaskMode { Auto, Todo, Dag }`，`as_str() -> &'static str`，`parse(&str) -> Option<TaskMode>`
  - `pub const TASK_PROTOCOL_COMMON: &str`
  - `pub fn task_protocol_fragment(mode: TaskMode) -> &'static str`

- [ ] **Step 1: 写失败测试**：断言三个模式片段各自包含 `todo_write` / `plan_dag` / 判定规则；common 包含“不得标记完成”；`TaskMode::parse("auto")` 返回 `Auto`，非法值返回 `None`。
- [ ] **Step 2: 运行**，期望失败。
- [ ] **Step 3: 实现** 常量与解析；在 `system_fragments` 中把 `task_protocol` 作为 `Fragment::new("task_protocol", PRIORITY_INTENT, ...)`（required、位于意图片段之后）。
- [ ] **Step 4: 运行测试** PASS。
- [ ] **Step 5: 提交** `feat(api): add task protocol prompt fragments`。

### Task 3: todo_write 工具

**Files:**
- Create: `crates/agent/src/tools/todo_write.rs`
- Modify: `crates/agent/src/tools/mod.rs`
- Test: 同文件测试模块

**Interfaces:**
- Produces:
  - `pub struct TodoWrite { session_id, chosen: Arc<Mutex<Option<TaskMode>>>, store: Arc<dyn TaskStateStore> }`
  - `pub trait TaskStateStore { async fn save(&self, session_id: &str, mode: TaskMode, payload: &str) -> Result<(), String>; }`
  - `TodoWriteArgs { todos: Vec<TodoItem> }`，`TodoItem { id, content, status }`
  - 工具名 `"todo_write"`

- [ ] **Step 1: 写失败测试**：两次 `in_progress` → 返回错误；`chosen` 已为 `Dag` → 返回错误；合法清单 → store 收到 `kind=todo` 载荷且 `chosen` 变 `Todo`。
- [ ] **Step 2: 运行**，期望失败。
- [ ] **Step 3: 实现** schema/description/校验/锁定/持久化；正文说明整表重写与单一 in_progress。
- [ ] **Step 4: 运行测试** PASS。
- [ ] **Step 5: 提交** `feat(agent): add todo_write task tool`。

### Task 4: plan_dag 工具

**Files:**
- Create: `crates/agent/src/tools/plan_dag.rs`
- Modify: `crates/agent/src/tools/mod.rs`
- Test: 同文件测试模块

**Interfaces:**
- Consumes: `TaskStateStore`、`TodoWrite` 的 `Arc<Mutex<Option<TaskMode>>>`
- Produces:
  - `pub trait DagRunner { async fn run(&self, session_id: &str, request: DagRequest) -> Result<String, String>; }`
  - `DagRequest { rationale, nodes: Vec<DagNode>, edges: Vec<DagEdge> }`，`DagNode { id, role, instruction, needs }`，`DagEdge { from, to }`
  - 工具名 `"plan_dag"`

- [ ] **Step 1: 写失败测试**：重复 id、未知引用、自环/成环分别返回错误且不调用 `DagRunner`；合法图调用一次 runner 并把 `kind=dag` 载荷写 store。
- [ ] **Step 2: 运行**，期望失败。
- [ ] **Step 3: 实现** 校验（id 唯一、边引用存在、DFS 判环）、锁定、持久化、runner 调用。
- [ ] **Step 4: 运行测试** PASS。
- [ ] **Step 5: 提交** `feat(agent): add plan_dag graph tool`。

### Task 5: 运行时接线（门控、自动锁定、IPC）

**Files:**
- Modify: `crates/agent/src/tools/registry.rs:282-306`（新增复数 extras）
- Modify: `crates/api/src/session.rs`（`PreparedTurn`、`prepare_turn`、`run_turn*`、模式白名单）
- Create: `crates/api/src/task_runtime.rs`（`TaskStateStore` / `DagRunner` 的 DB + ExecutionRuntime 实现）
- Modify: `crates/desktop/src/app/commands/session.rs`、`crates/desktop/src/main.rs`
- Test: `crates/api/src/session.rs` 测试 + `crates/api/tests/`

**Interfaces:**
- Consumes: Task 1–4 全部产物
- Produces:
  - `ToolRegistry::tool_runtime_with_extras(allowed, base, extras: Vec<ToolEntry>, session_id)`
  - `PreparedTurn.task_mode: TaskMode`
  - `set_session_task_mode(state, session_id, mode) -> Result<()>`
  - IPC `set_session_task_mode`

- [ ] **Step 1: 写失败测试**：`prepare_turn` 在 `todo` 模式下白名单不含 `plan_dag` 且含 `todo_write`；`dag` 相反；`auto` 两者都有；模式片段与模式一致。
- [ ] **Step 2: 运行**，期望失败。
- [ ] **Step 3: 实现** 白名单收窄、回合构造 `TaskTurn`、复数 extras、DB 实现 trait、IPC 注册；事件 `task_mode_chosen` / `task_state_updated`。
- [ ] **Step 4: 运行** `cargo make rust-test`，期望 PASS。
- [ ] **Step 5: 提交** `feat(api): wire session task modes and tools`。

### Task 6: 前端模式切换与任务面板

**Files:**
- Modify: `crates/desktop/frontend/src/types/index.ts`
- Modify: `crates/desktop/frontend/src/api/session.ts`
- Modify: `crates/desktop/frontend/src/store/sessionSlice.ts`
- Create: `crates/desktop/frontend/src/components/session/TaskModeSwitch.tsx`
- Create: `crates/desktop/frontend/src/components/session/TaskPanel.tsx`
- Test: 同目录 `__tests__`

**Interfaces:**
- Consumes: IPC `set_session_task_mode`、事件 `task_mode_chosen` / `task_state_updated`
- Produces: `task_mode` 类型 `'auto' | 'todo' | 'dag'`；切换控件；清单/DAG 二选一渲染

- [ ] **Step 1: 写失败测试**：切换控件默认显示 auto、点击调用 IPC；`TaskPanel` 收到 todo 载荷渲染复选框列表、dag 载荷渲染节点与依赖边。
- [ ] **Step 2: 运行** `cargo make ui-test-one <file>`，期望失败。
- [ ] **Step 3: 实现** 类型、API、slice、组件、会话头接入与事件订阅。
- [ ] **Step 4: 运行** `cargo make ui-test` + `cargo make ui-typecheck`，期望 PASS。
- [ ] **Step 5: 提交** `feat(ui): session task mode switch and task panel`。

### Task 7: 全量验证与收尾

**Files:**
- Modify: `docs/tasks/items/session-task-modes.md`（状态、verified）
- Modify: `openspec/changes/session-task-modes/tasks.md`（勾选）

- [ ] **Step 1:** `cargo make ci`，记录 exit 0 与测试计数。
- [ ] **Step 2:** `cargo make docs-check`、`cargo make flow-check`、`cargo make board-check`，全部 exit 0。
- [ ] **Step 3:** 提交验证证据；卡转 `待验收` 并填 `verified: <sha>`；不推送远端。
