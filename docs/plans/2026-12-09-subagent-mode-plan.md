# 子代理模式（OpenCode 式）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把项目里编译期静态的角色升级为 OpenCode 式子代理：文件定义 agent、模型按 description 自选、独立子会话后台执行并回报、三态权限。

**Architecture:** 新增 owned `AgentDef`/`ResolvedAgent`/`AgentCatalog` 取代静态 `AgentProfile`；`features` 负责 Markdown 发现/解析/热加载；`agent` 负责三态权限与 `subagent` 工具；`core` 给会话加父子列；`api` 负责后台运行与报告回投。

**Tech Stack:** Rust（Tokio / rig / rusqlite / serde_yaml / notify 7）+ React 19 + TS + antd。

**Spec:** `docs/design/2026-12-09-subagent-mode-design.md`、`openspec/changes/subagent-mode/specs/agent-subagent/spec.md`

## Global Constraints

- 项目强制 TDD：先写失败测试，再写最小实现。
- 一律用 `cargo make <task>`；单测 `cargo make rust-test-one <name>`，前端 `cargo make ui-test-one <file>`。
- 禁止 `unwrap`/`expect`（`crates/desktop/clippy.toml`）；`-D warnings`。
- 注释/文档用简体中文；标识符、日志、错误 Display 用英文。
- 分层：`features → agent-engine` 允许；`agent` 不得依赖 `features`/`api`。
- 不做 `git push`；只本地 commit。

## Review Focus

- 异常 frontmatter（缺 `mode`、非法 `effect`、重复 id）→ 跳过 + 告警，不崩、不覆盖已加载项。
- 子代理并发完成指向同一父会话 → 报告串行投递，不丢、不交叉写入。
- 进程退出 / 回合取消 → `BackgroundRuns` 取消子任务，子会话标记失败，不留悬挂。
- 未知 agent id / 无 `subagent` 权限 → 失败关闭，不降级为扩权执行。
- 热加载发生在进行中的回合期间 → 该回合继续用旧 catalog 快照。

---

### Task 1: AgentDef 与 AgentCatalog

**Files:**
- Create: `crates/agent/src/workers/agent_def.rs`
- Modify: `crates/agent/src/workers/mod.rs`

**Interfaces:**
- Produces:
  - `pub enum AgentMode { Primary, Subagent, All }`（`serde(rename_all="snake_case")`）
  - `pub enum Effect { Allow, Ask, Deny }`
  - `pub enum AgentSource { Builtin, Global, Project(std::path::PathBuf) }`
  - `pub struct ModelSpec { pub provider: String, pub model: String, pub variant: Option<String> }`
  - `pub struct PermissionRule { pub action: String, pub resource: String, pub effect: Effect }`
  - `pub struct AgentDef { pub id: String, pub description: String, pub mode: AgentMode, pub model: Option<ModelSpec>, pub system: String, pub tools: Option<Vec<String>>, pub permissions: Vec<PermissionRule>, pub steps: Option<usize>, pub hidden: bool, pub color: Option<String>, pub source: AgentSource, pub disabled: bool }`
  - `pub struct ResolvedAgent { pub def: AgentDef }`
  - `pub struct AgentCatalog`
  - `impl AgentCatalog { pub fn from_defs(defs: Vec<AgentDef>) -> Self; pub fn get(&self, id: &str) -> Option<&ResolvedAgent>; pub fn visible_subagents(&self) -> Vec<(&str, &str)>; pub fn builtin_seeds() -> Vec<AgentDef>; }`

- [ ] **Step 1: 写失败测试 `agent_def.rs` 的 `#[cfg(test)]`**

断言：`AgentMode`/`Effect` 的 YAML 反序列化；同 id 后到覆盖先到；`visible_subagents` 排除 `primary` 与 `hidden`；内置种子含 `explorer/editor/runner/reviewer/planner/researcher`。

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one agent_def`
Expected: FAIL（类型/方法不存在）

- [ ] **Step 3: 实现类型与 `AgentCatalog`**

`builtin_seeds` 把现有 `profile.rs` 六个 `const AgentProfile` 转成 `AgentDef`（`system = profile.system_prompt`、`tools = profile.tools`、`steps = max_rounds`、`source = Builtin`）。`from_defs` 按 id 后到覆盖。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one agent_def`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/agent/src/workers/agent_def.rs crates/agent/src/workers/mod.rs
git commit -m "feat(agent): agent definition model and catalog"
```

---

### Task 2: 文件发现、合并、热加载

**Files:**
- Create: `crates/features/src/agents/{mod.rs,frontmatter.rs,discovery.rs,watch.rs}`
- Modify: `crates/features/src/lib.rs`、`crates/features/Cargo.toml`（已含 `serde_yaml`/`notify`）

**Interfaces:**
- Consumes: `agent_engine::workers::agent_def::{AgentCatalog, AgentDef, AgentSource}`（Task 1）
- Produces:
  - `pub fn parse_agent(text: &str, source: AgentSource) -> Result<AgentDef, String>`
  - `pub fn discover(project_root: &Path, global_root: &Path) -> Vec<AgentDef>`
  - `pub fn merge(global: Vec<AgentDef>, project: Vec<AgentDef>) -> Vec<AgentDef>`
  - `pub fn spawn_watcher(project_root: PathBuf, global_root: PathBuf, sink: Arc<dyn Fn(Arc<AgentCatalog>) + Send + Sync>) -> JoinHandle<()>`

- [ ] **Step 1: 写失败测试 `discovery.rs`**

断言：`agents/team/reviewer.md` → id `team/reviewer`；frontmatter `name` 覆盖路径 id；缺 `mode` 默认 `primary`；非法 `effect` 返回 `Err`；同 id 项目覆盖全局。

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one agents::discovery`
Expected: FAIL

- [ ] **Step 3: 实现 parse/discover/merge**

`frontmatter.rs` 复用 `skills::frontmatter` 的 `---` 切分，返回 `serde_yaml::Mapping` + body；`discovery.rs` 递归 `**/*.md`，坏文件 `log::warn` 后跳过。

- [ ] **Step 4: 写失败测试 `watch.rs`**

用临时目录：写文件后回调收到新 catalog；删除文件后回落到内置；回调里 `visible_subagents` 不含 `primary`。

- [ ] **Step 5: 运行确认失败，实现 `notify` 监听（防抖 + 整体重解析 + 原子替换）**

Run: `cargo make rust-test-one agents::watch`
Expected: 实现前 FAIL，实现后 PASS

- [ ] **Step 6: Commit**

```bash
git add crates/features/src/agents crates/features/src/lib.rs
git commit -m "feat(features): discover and hot-reload markdown agents"
```

---

### Task 3: RunPolicy 与三态权限

**Files:**
- Create: `crates/agent/src/tools/policy.rs`
- Modify: `crates/agent/src/tools/registry.rs`、`crates/agent/src/tools/mod.rs`、`crates/agent/src/fast_loop.rs`

**Interfaces:**
- Produces:
  - `pub struct RunPolicy { pub allow_list: Vec<String>, pub confirm_list: Vec<String>, pub denied: Vec<String>, pub subagent: Vec<PermissionRule> }`
  - `pub fn evaluate(rules: &[PermissionRule], action: &str, resource: &str) -> Effect`（最后匹配生效）
  - `pub fn compile_policy(def: &ResolvedAgent, ceiling: Option<&[String]>) -> RunPolicy`
  - `impl ToolRegistry { pub fn tool_runtime_with_policy(&self, allowed: Option<&[String]>, workspace: Option<&Path>, policy: &RunPolicy) -> ToolRuntime; }`

- [ ] **Step 1: 写失败测试 `policy.rs`**

断言：`*` 宽规则在前、具体 deny 在后 → deny；`Ask` 进 `confirm_list`；`Deny` 工具不在 runtime；父 `subagent/team/*=deny` 使 `team/x` 被拒；未知 action 不扩权。

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one tools::policy`
Expected: FAIL

- [ ] **Step 3: 实现 evaluate/compile_policy + `tool_runtime_with_policy`**

复用现有 `ToolRuntime`/`ToolPolicy`；`Ask` 映射到 `ApprovalGate` 的 confirm 路径。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one tools::policy`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/agent/src/tools/policy.rs crates/agent/src/tools/registry.rs crates/agent/src/tools/mod.rs crates/agent/src/fast_loop.rs
git commit -m "feat(agent): three-state run policy"
```

---

### Task 4: 会话父子迁移

**Files:**
- Modify: `crates/core/src/db/repository.rs`（`migrate_tables`）、`crates/core/src/db/models.rs`

**Interfaces:**
- Produces:
  - `sessions` 新列：`parent_session_id TEXT`、`agent_id TEXT`、`kind TEXT NOT NULL DEFAULT 'primary'`
  - `pub fn create_subagent_session(&self, parent: &str, agent_id: &str, title: &str, model_id: &str) -> Result<Session>`
  - `pub fn child_sessions(&self, parent: &str) -> Result<Vec<Session>>`

- [ ] **Step 1: 写迁移测试**

旧库升级后列存在；旧行 `kind='primary'`、`parent_session_id IS NULL`；重复迁移幂等。

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one migrate_subagent`
Expected: FAIL

- [ ] **Step 3: 实现幂等 `ALTER TABLE` + 索引 + 仓储方法**

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one migrate_subagent`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/db/repository.rs crates/core/src/db/models.rs
git commit -m "feat(core): parent-child session migration"
```

---

### Task 5: subagent 工具与后台运行

**Files:**
- Create: `crates/agent/src/tools/subagent.rs`
- Modify: `crates/agent/src/tools/registry.rs`、`crates/api/src/state.rs`、`crates/api/src/session.rs`、`crates/agent/src/orchestrator/runtime/executor.rs`

**Interfaces:**
- Produces:
  - `#[async_trait] pub trait SubagentRunner: Send + Sync { async fn run(&self, parent_session_id: &str, agent_id: &str, prompt: &str, task_id: Option<&str>) -> Result<SubagentSpawn>; }`
  - `pub struct SubagentSpawn { pub task_id: String, pub session_id: String }`
  - `impl ToolRegistry { pub fn set_subagent_runner(&mut self, runner: Arc<dyn SubagentRunner>); }`
  - `AppState` 持有 `BackgroundRuns`（`task_id -> JoinHandle + status`），退出时 abort。

- [ ] **Step 1: 写失败测试 `subagent.rs`**

断言：工具 schema 含 `agent`/`prompt`/`task_id`；description 列出可见 subagent；未知 agent 返回错误；无 `subagent` 权限失败关闭。

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one tools::subagent`
Expected: FAIL

- [ ] **Step 3: 实现工具 + runner 注入**

工具只持有 `Arc<dyn SubagentRunner>`；注册在 `ToolRegistry::new()`，`set_subagent_runner` 在 `AppState` 装配后调用（仿 `set_gate`）。

- [ ] **Step 4: 写失败测试（api）**

`run` 立即返回 `SubagentSpawn` 且父回合不阻塞；子任务完成后父会话收到一条报告；父忙时报告入队；`task_id` 续跑同一子会话。

- [ ] **Step 5: 实现 `BackgroundRuns` + 报告回投**

子任务消息写子 `session_id`；每次空闲经 `EventSink` 报告；父忙碌判断复用 `turn_logs.turn_for_session`；退出取消。

- [ ] **Step 6: 运行确认通过**

Run: `cargo make rust-test-one subagent`、`cargo make rust-test-one background_runs`
Expected: PASS

- [ ] **Step 7: Commit**

```bash
git add crates/agent/src/tools/subagent.rs crates/agent/src/tools/registry.rs crates/api/src/state.rs crates/api/src/session.rs crates/agent/src/orchestrator/runtime/executor.rs
git commit -m "feat: background subagent tool and report delivery"
```

---

### Task 6: 意图集成

**Files:**
- Modify: `crates/llm/src/intent/mod.rs`（`IntentConfig`）、`crates/llm/src/intent/router.rs:744-760`、`crates/api/src/intent_plan.rs:299-325`

**Interfaces:**
- Produces:
  - `IntentConfig.allowed_subagents: Vec<String>`（`serde(default)`）
  - `router::project` 使用 `record.preferred_roles()` 而非原始 `role_config.preferred_roles`
  - `single_step` 不再强制 `preferred_roles.first()`，改为 `allowed_subagents` 约束 + 可选默认提示

- [ ] **Step 1: 写失败测试**

旧意图 `default_agent="code_editor"` 投影得到 `editor`；`allowed_subagents=["explorer"]` 时 `single_step` 不钉角色；`preferred_roles` 为空时行为不变。

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one intent_plan`
Expected: FAIL

- [ ] **Step 3: 实现字段与投影修正**

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one intent_plan`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/llm/src/intent crates/api/src/intent_plan.rs
git commit -m "feat: intent allowed_subagents and role projection fix"
```

---

### Task 7: 前端展示

**Files:**
- Modify: `crates/desktop/frontend/src/components/settings/SettingsPage.tsx:238`
- Create: `crates/desktop/frontend/src/components/settings/AgentsPanel.tsx`
- Modify: 会话视图（`components/session/`）

**Interfaces:**
- Consumes: 新增 IPC `agents.list`（返回 id/description/mode/source/disabled）与 `sessions` 的 `parent_session_id`。

- [ ] **Step 1: 写失败测试 `AgentsPanel.test.tsx`**

渲染内置 + 文件 agent 列表，显示来源与 mode；热加载状态徽标；空列表不崩。

- [ ] **Step 2: 运行确认失败**

Run: `cargo make ui-test-one AgentsPanel`
Expected: FAIL

- [ ] **Step 3: 实现列表与徽标；会话页按 `parent_session_id` 嵌套展示**

- [ ] **Step 4: 运行确认通过**

Run: `cargo make ui-test-one AgentsPanel`
Expected: PASS

- [ ] **Step 5: 全量验证**

Run: `cargo make ci`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`
Expected: 全部 exit 0

- [ ] **Step 6: Commit**

```bash
git add crates/desktop/frontend/src
git commit -m "feat(ui): agent catalog panel and nested subagent sessions"
```
