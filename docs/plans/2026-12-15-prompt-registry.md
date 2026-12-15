# 提示词统一管理实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把发给模型的提示词正文从 Rust 字面量搬到 Markdown 文件，按「内置 < 全局 < 项目」分层覆盖、热加载、可在 Settings 查看编辑并一键恢复默认。

**Architecture:** `core` 提供纯解析与注册表（`PromptCatalog`、`PromptStore`）；`features` 提供 notify 监听；`api` 拥有唯一 store 并暴露 `prompt.*` RPC；`agent-engine` 与 `llm` 通过构造器注入 store，运行时读快照。内置正文用 `include_str!` 编译进二进制，用户层不可删除，恢复默认 = 删除覆盖文件。

**Tech Stack:** Rust（core/features/api/server/agent-engine/llm）、React 19 + TypeScript + Zustand + antd（Settings）、`notify` crate（热加载）。

**Spec:** `docs/design/2026-12-15-prompt-registry-design.md`

## Global Constraints

- 注释/文档用简体中文；提示词正文本身保持英文，不改写语义。
- 不新增前端依赖；不引入 `tokio::sync` 锁到同步读取点（用 `std::sync::RwLock` + `Arc` 快照）。
- crate 分层不得反向：注册表只在 `core`；`llm` / `agent-engine` 不依赖 `api`/`features`。
- 覆盖文件正文为空白视为无效并回退，不静默清空提示词；解析失败保留上一份快照。
- 每个 `PromptId` 必须有内置文件；新增 id 必须同时加文件与覆盖测试。
- 一律用 `cargo make <task>`；AI 不 `git push`。
- 开工前按仓库规范建 OpenSpec change（`openspec/changes/prompt-registry/`，`grade: standard`，含 `specs/prompt-registry/spec.md`）与任务卡 `docs/tasks/items/prompt-registry.md`；每个任务完成即 commit 并推进卡状态。

## Review Focus

- 用户在 Settings 把某个关键提示词改成空白：保存必须被拒绝并提示恢复默认，而不是写入空覆盖。
- 覆盖文件被外部改坏（缺 `id`、frontmatter 断裂）：生效值回到上一层来源，UI 标记「覆盖无效」，不能出现空提示词。
- 全局与项目同时有同 id 覆盖：项目赢；删除项目覆盖后立刻回到全局正文（同一回合内热加载生效）。
- 删除内置文件的误操作：内置来自编译期常量，删掉磁盘上的 `prompts/` 不能影响默认值。
- 热加载期间正在跑的回合：已开始的回合可以继续用旧快照，不得 panic 或读到半份目录。

---

### Task 1: core 提示词注册表 + 任务协议内置文件

**Files:**
- Create: `crates/core/src/prompts/mod.rs`、`crates/core/src/prompts/frontmatter.rs`、`crates/core/src/prompts/ids.rs`
- Create: `crates/core/src/prompts/builtin/task_protocol/{common,auto,todo,dag}.md`
- Modify: `crates/core/src/lib.rs`（`pub mod prompts;`）
- Test: `crates/core/tests/prompt_catalog.rs`

**Interfaces:**
- Consumes: 无。
- Produces:
  - `pub struct PromptDoc { pub id: String, pub title: String, pub category: PromptCategory, pub description: String, pub body: String, pub source: PromptSource }`
  - `pub enum PromptCategory { TaskProtocol, Role, Planner, Routing, Clarification, Workflow, Tool }`，`PromptCategory::as_str(&self) -> &'static str`，`from_str(&str) -> Option<Self>`
  - `pub enum PromptSource { Builtin, Global(std::path::PathBuf), Project(std::path::PathBuf) }`
  - `PromptCatalog::load(global_root: Option<&Path>, project_root: Option<&Path>) -> PromptCatalog`
  - `PromptCatalog::get(&self, id: &str) -> &str`（内置兜底，内置缺失返回 `""` 且 `log::warn!`）
  - `PromptCatalog::doc(&self, id: &str) -> Option<&PromptDoc>`、`docs(&self) -> Vec<&PromptDoc>`（按 category、id 排序）
  - `pub type PromptStore = Arc<RwLock<Arc<PromptCatalog>>>`；`pub fn new_store(global_root: Option<&Path>, project_root: Option<&Path>) -> PromptStore`；`pub fn snapshot(store: &PromptStore) -> Arc<PromptCatalog>`；`pub fn builtin_catalog() -> Arc<PromptCatalog>`；`pub fn builtin_store() -> PromptStore`
  - `pub fn is_placeholder_body(body: &str) -> bool`（空/全空白/仅剩 `{{...}}` 占位返回 true）
  - `pub fn save_override(global_root: &Path, project_root: &Path, id: &str, body: &str, scope: OverrideScope) -> Result<PathBuf, PromptError>`、`pub fn reset_override(...) -> bool`、`pub fn reset_all(...) -> usize`、`pub enum OverrideScope { Global, Project }`
  - `ids::TASK_PROTOCOL_COMMON: &str = "task_protocol.common"`、`TASK_PROTOCOL_AUTO/TODO/DAG`；`ids::ALL: &[&str]`
  - `PromptError` 至少覆盖 `UnknownId`、`EmptyBody`、`Io`、`ForbidCritical`。

- [ ] **Step 1: 写失败测试** `crates/core/tests/prompt_catalog.rs`

断言：内置目录能解析出 4 个任务协议文档且正文非空；`load(None,None).get("task_protocol.auto")` 含 `todo_write`；`is_placeholder_body("  \n")` 与 `is_placeholder_body("{{x}}")` 为 true、`is_placeholder_body("[Task protocol: auto]\n...")` 为 false；项目覆盖同 id 时 `source` 为 `Project` 且正文来自项目目录；全局与项目同时覆盖时项目赢；删除磁盘上全部 `prompts/` 后 `get` 仍返回内置正文；`ids::ALL` 里每个 id 在内置目录都有文件。

- [ ] **Step 2: 跑测试确认失败**：`cargo make rust-test-one-pkg agent-core prompt_catalog` → FAIL（模块不存在）。

- [ ] **Step 3: 实现解析与注册表**

`frontmatter.rs`：`pub fn parse(text: &str) -> Option<(BTreeMap<String,String>, String)>`，只认 `---` 包围的 `key: value` 行；正文是剩余部分 trim 后返回。
`mod.rs`：实现上述 API。内置文档用 `include_str!("builtin/task_protocol/common.md")` 等逐条列出（`const BUILTIN_FILES: &[&str] = &[...]`，加载时解析 frontmatter 取 `id/title/category/description`）。`get` 先 effective 再 builtin。`save_override` / `reset_override` / `reset_all` 只读写 `<scope>/prompts/<category>/<id>.md`，category 由该 id 的生效文档决定（未知 id 报 `UnknownId`）。关键类别（TaskProtocol/Role/Planner/Routing/Clarification）在 `is_placeholder_body` 为 true 时返回 `EmptyBody`。

- [ ] **Step 4: 从原有字面量抄出 4 个内置文件**

正文逐字复制 `crates/api/src/task_protocol.rs` 的 `TASK_PROTOCOL_COMMON` 与三模式片段；frontmatter 的 `id` 与文件名一致。

- [ ] **Step 5: 跑测试至通过**：`cargo make rust-test-one-pkg agent-core prompt` → PASS。

- [ ] **Step 6: Commit**：`feat(core): add prompt catalog with layered overrides`

---

### Task 2: features 提示词热加载

**Files:**
- Create: `crates/features/src/prompts/mod.rs`、`crates/features/src/prompts/watch.rs`
- Modify: `crates/features/src/lib.rs`
- Test: `crates/features/tests/prompts_watch.rs`

**Interfaces:**
- Consumes: `agent_core::prompts::{PromptCatalog, new_store, save_override, OverrideScope}`。
- Produces: `pub fn spawn_prompts_watcher(project_root: PathBuf, global_root: PathBuf, sink: Arc<dyn Fn(Arc<PromptCatalog>) + Send + Sync>) -> std::thread::JoinHandle<()>`。

- [ ] **Step 1: 写失败测试**：临时目录建 `global/prompts/task_protocol/auto.md`，spawn watcher，写入覆盖文件后 2s 内 sink 至少回调一次且新目录 `get("task_protocol.auto")` 为覆盖正文。用 `std::sync::mpsc` 收回调，超时即失败；回调前 clone 出的旧 `Arc<PromptCatalog>` 在替换后仍返回旧正文（快照不可变）。
- [ ] **Step 2: 跑失败**：`cargo make rust-test-one-pkg agent-features prompts_watch` → FAIL。
- [ ] **Step 3: 实现**：照 `crates/features/src/agents/watch.rs` 的结构（notify 递归监听两个根、去抖后 `PromptCatalog::load` 并回调）。根目录不存在时仍启动，仅记 warn。
- [ ] **Step 4: 跑通过** 同上命令。
- [ ] **Step 5: Commit**：`feat(features): watch prompt override directories`

---

### Task 3: api 状态 + RPC + server 转发

**Files:**
- Modify: `crates/api/src/state.rs`（字段、启动加载、`spawn_prompts_watcher`）
- Create: `crates/api/src/prompt_registry.rs`；Modify `crates/api/src/lib.rs`
- Modify: `crates/server/src/methods/prompt.rs`、`crates/protocol/src/methods.rs`、`crates/server/src/dispatch.rs`
- Test: `crates/api/tests/prompt_registry.rs`

**Interfaces:**
- Consumes: Task 1 的 `PromptCatalog`/`PromptStore`/`save_override`/`reset_*`；Task 2 的 `spawn_prompts_watcher`。
- Produces:
  - `AppState { prompts: PromptStore, prompts_global_root: PathBuf, prompts_project_root: PathBuf }`，`AppState::prompt_catalog(&self) -> Arc<PromptCatalog>`
  - `api::prompt_registry::{list_catalog, save_override, reset_override, reset_all_overrides}`（入参含 `scope: OverrideScope` 与 `workspace: Option<PathBuf>`）
  - RPC：`prompt.list_catalog`（无参）→ `{ items: [{ id, title, category, description, source, path, body, invalid }] }`；`prompt.save_override` `{ id, body, scope }` → `{ path }`；`prompt.reset_override` `{ id, scope }` → `{ removed: bool }`；`prompt.reset_all_overrides` `{ scope }` → `{ removed: usize }`；事件 `prompt_catalog_updated`（`{}`）。
  - 协议常量：`PROMPT_LIST_CATALOG`、`PROMPT_SAVE_OVERRIDE`、`PROMPT_RESET_OVERRIDE`、`PROMPT_RESET_ALL_OVERRIDES`。

- [ ] **Step 1: 写失败测试** `crates/api/tests/prompt_registry.rs`：构造 AppState（沿用 `agents_catalog.rs` 的测试夹具），断言 `list_catalog` 含 4 个任务协议 id 且 `source == "builtin"`；`save_override(id,"X","global")` 后 `list_catalog` 的 source 为 `global`、body 为 `X`；`save_override(id,"   ","global")` 返回错误且目录不变；全局与项目同时覆盖时项目生效，`reset_override(project)` 后立刻回到全局正文；手写一份缺 `id` 的坏覆盖文件后该项 `invalid == true` 且 source 回落上一层；`reset_all_overrides` 清空全局覆盖并返回数量。
- [ ] **Step 2: 跑失败**：`cargo make rust-test-one-pkg agent-api prompt_registry` → FAIL。
- [ ] **Step 3: 实现 state 与 api 函数**：`<config_dir>/prompts` 与 `<workspace>/prompts` 两个根；启动时 `PromptCatalog::load`；`spawn_prompts_watcher` 在回调里替换 store 并广播 `prompt_catalog_updated`。`workspace` 为 `None` 时 `scope=project` 直接返回错误（无项目根）。
- [ ] **Step 4: 加 server 方法与协议常量**：每个方法小于 10 行，仅参数转发与 JSON 序列化；`dispatch.rs` 注册四条新方法。
- [ ] **Step 5: 跑测试与编译**：`cargo make rust-test-one-pkg agent-api prompt_registry`、`cargo make rust-check` → PASS/0 warning。
- [ ] **Step 6: Commit**：`feat(api): expose prompt catalog over rpc`

---

### Task 4: 迁移 api 内提示词调用点

**Files:**
- Modify: `crates/api/src/task_protocol.rs`、`crates/api/src/session.rs`（`resolve_system_prompt`、推理脚手架、`build_deep_context`、`system_fragments` 的协议片段）、`crates/api/src/clarification.rs`
- Create: `crates/core/src/prompts/builtin/session/default.md`、`crates/core/src/prompts/builtin/session/scaffold.md`、`crates/core/src/prompts/builtin/clarification/question.md`
- Test: `crates/api/tests/turn_intent_flow.rs`（既有断言改为读 catalog）、`crates/api/src/task_protocol.rs` 单测

**Interfaces:**
- Consumes: Task 3 的 `AppState::prompt_catalog`。
- Produces:
  - `task_protocol::task_protocol_text(catalog: &PromptCatalog, mode: TaskMode) -> String`（common + 模式片段，用 `\n\n` 连接），`allowed_task_tools(mode)` 不变。
  - `ids::SESSION_DEFAULT`、`ids::SESSION_SCAFFOLD`、`ids::CLARIFICATION_QUESTION`。

- [ ] **Step 1: 写失败测试**：`task_protocol_text(&catalog, TaskMode::Auto)` 在覆盖 `task_protocol.common` 后包含覆盖正文；`resolve_system_prompt` 在无会话提示时返回 `catalog.get(ids::SESSION_DEFAULT)`。
- [ ] **Step 2: 跑失败**：`cargo make rust-test-one-pkg agent-api task_protocol` → FAIL。
- [ ] **Step 3: 改调用点**：`PreparedTurn::system_fragments` 的 `task_protocol` 片段改用 `task_protocol_text`（`PreparedTurn` 增加 `pub prompt_catalog: Arc<PromptCatalog>` 字段，由 `prepare_turn` 从 state 取快照）；脚手架与默认会话提示、澄清 preamble 改为 `catalog.get(id)`。删除 `crates/api/src/task_protocol.rs` 里的正文常量；三个内置 `.md` 由本任务创建。
- [ ] **Step 4: 跑测试**：`cargo make rust-test-one-pkg agent-api prompt` + `cargo make rust-test-one task_protocol` → PASS。
- [ ] **Step 5: Commit**：`refactor(api): read session prompts from the catalog`

---

### Task 5: 迁移 agent-engine 角色与子任务提示

**Files:**
- Modify: `crates/agent/src/workers/profile.rs`（`system_prompt: &'static str` → `prompt_id: &'static str`）、`crates/agent/src/workers/thinker.rs`、`crates/agent/src/critic/agent.rs`、`crates/agent/src/workers/mcp_bridge.rs`、`crates/agent/src/tools/subagent.rs`、`crates/agent/src/orchestrator/runtime.rs`（`with_prompts`）、`crates/agent/src/orchestrator/runtime/executor.rs`
- Create: `crates/core/src/prompts/builtin/role/{runner,explorer,editor,reviewer,planner,researcher,thinker.default,critic,mcp_bridge,subagent.description}.md`
- Test: `crates/agent/src/workers/profile.rs` 单测、`crates/agent/src/orchestrator/runtime.rs` 单测

**Interfaces:**
- Consumes: `core::prompts::{PromptStore, snapshot, ids}`。
- Produces:
  - `ExecutionRuntime::with_prompts(self, store: PromptStore) -> Self`（默认 `core::prompts::builtin_store()`）。
  - `pub fn role_prompt(catalog: &PromptCatalog, profile: &AgentProfile) -> String`（catalog 取 `prompt_id`，缺失回落内置）。
  - `AgentProfile { prompt_id, ... }`；`ids::ROLE_RUNNER` 等常量。

- [ ] **Step 1: 写失败测试**：`role_prompt(&builtin_catalog, &RUNNER)` 等于内置 `role/runner.md` 正文；把 store 的 `role.runner` 覆盖为 `"CUSTOM"` 后 `ExecutionRuntime::with_prompts(store)` 构造的消息里 system 为 `"CUSTOM"`；`agent_task_messages_with` 在无角色时用 `ids::ROLE_DEFAULT` 正文。
- [ ] **Step 2: 跑失败**：`cargo make rust-test-one role_prompt` → FAIL。
- [ ] **Step 3: 改 profile 与执行器**：profile 常量改成 `prompt_id: ids::ROLE_RUNNER` 等；`execute_agent_task` 用 `role_prompt(&snapshot(&self.prompts), profile)`；`agent_def`（Markdown 角色）仍优先自己的 `system`，没有时才用 `prompt_id`；thinker/critic/mcp_bridge/subagent 的说明改为 `snapshot(&store).get(id)`（在这些模块里通过参数传入 catalog，避免全局单例）。
- [ ] **Step 4: 跑测试**：`cargo make rust-test-one role_` + `cargo make rust-test-one profile::` → PASS。
- [ ] **Step 5: Commit**：`refactor(agent): resolve role prompts from the catalog`

---

### Task 6: 迁移 planner 提示

**Files:**
- Modify: `crates/agent/src/orchestrator/planner.rs`（`build_planner_prompt`）、`crates/api/src/intent_plan.rs`
- Create: `crates/core/src/prompts/builtin/planner/{system,decompose}.md`
- Test: `crates/agent/src/orchestrator/planner.rs` 单测（`test_prompt_*` 三个）

**Interfaces:**
- Consumes: `PromptCatalog::get`。
- Produces: `build_planner_prompt(catalog: &PromptCatalog, tool_lines: &[String], tools_enabled: bool) -> String`；`ids::PLANNER_SYSTEM`、`ids::PLANNER_DECOMPOSE`。

- [ ] **Step 1: 改测试**：既有 `test_prompt_without_tools_forbids_tool_calls` 等改为先 `let catalog = builtin_catalog();` 再断言正文片段（断言内容不变）。
- [ ] **Step 2: 跑失败**：签名不匹配 → FAIL。
- [ ] **Step 3: 实现**：模板正文迁到 `planner/system.md`，变量（工具清单、`tools_enabled` 分支）继续在代码里拼接；`Planner` 持有 `PromptStore`，`build_planner_prompt(&snapshot(&self.prompts), ...)`；`intent_plan.rs` 的 planner 提示同样改用 catalog。
- [ ] **Step 4: 跑通过**：`cargo make rust-test-one test_prompt_` → PASS。
- [ ] **Step 5: Commit**：`refactor(planner): move planner prompt into the catalog`

---

### Task 7: 迁移 llm 意图路由/分解/澄清提示

**Files:**
- Modify: `crates/llm/src/intent/{router,classifier,scope}.rs`
- Modify: `crates/api/src/state.rs`（`build_intent_router` 注入 store）
- Create: `crates/core/src/prompts/builtin/routing/{rerank,decompose,clarify,scope}.md`
- Test: `crates/llm/src/intent/classifier.rs`、`scope.rs` 既有单测

**Interfaces:**
- Consumes: `PromptStore`。
- Produces: `IntentRouter::with_prompts(self, store: PromptStore) -> Self`；`build_rerank_prompt(candidates: &[IntentRecord], catalog: &PromptCatalog) -> String`、`build_decompose_prompt(candidates: &[IntentRecord], catalog: &PromptCatalog) -> String`、`build_scope_prompt(resources: &[CatalogTool], catalog: &PromptCatalog) -> String`；`ids::ROUTING_{RERANK,DECOMPOSE,CLARIFY,SCOPE}`。

- [ ] **Step 1: 改测试**：`rerank_prompt_lists_candidates_and_none_option`、`decompose_prompt_*`、`scope_prompt_tests` 改为传 `&builtin_catalog()`，断言不变。
- [ ] **Step 2: 跑失败**：`cargo make rust-test-one-pkg agent-llm prompt` → FAIL（签名）。
- [ ] **Step 3: 实现**：把常量与内嵌 preamble 迁到内置文件；`IntentRouter` 新增 `prompts: PromptStore` 字段（`Default` 用内置 store），构造器注入；`state.rs` 的 `build_intent_router` 传入 `state.prompts.clone()`。热加载后 router 下次调用自动读到新快照，无需重建。
- [ ] **Step 4: 跑通过** 同命令 + `cargo make rust-check`。
- [ ] **Step 5: Commit**：`refactor(llm): resolve intent prompts from the catalog`

---

### Task 8: Settings「提示词」页

**Files:**
- Modify: `crates/desktop/frontend/src/components/settings/SettingsPage.tsx`（`renderPromptsTab` 改造）
- Create: `crates/desktop/frontend/src/store/promptSlice.ts`（并入 `store/index.ts` 类型）
- Modify: `crates/desktop/frontend/src/api/tauri.ts`、`crates/desktop/src/app/commands/`（四个新命令）、`crates/desktop/src/main.rs`（`generate_handler!`）
- Test: `crates/desktop/frontend/src/components/settings/__tests__/PromptCatalogSection.test.tsx`

**Interfaces:**
- Consumes: Task 3 的 RPC。
- Produces:
  - store：`promptCatalog: PromptCatalogItem[]`、`fetchPromptCatalog()`、`savePromptOverride(id, body, scope)`、`resetPromptOverride(id, scope)`、`resetAllPromptOverrides(scope)`
  - `interface PromptCatalogItem { id: string; title: string; category: string; description: string; source: 'builtin'|'global'|'project'; path?: string; body: string; invalid: boolean }`

- [ ] **Step 1: 写失败测试**：渲染组件后按分类分组显示 4 个任务协议项；点「恢复默认」先弹确认框再调 `resetPromptOverride('task_protocol.auto','global')`；`source === 'builtin'` 时恢复按钮禁用；`invalid` 为 true 时展示「覆盖无效」徽标。
- [ ] **Step 2: 跑失败**：`cargo make ui-test-one PromptCatalogSection` → FAIL。
- [ ] **Step 3: 实现 store 与 IPC**：四个 `#[tauri::command]` 带中文 `///` 文档（`docs-check` 要求），转发到 server 的 `prompt.*`。
- [ ] **Step 4: 实现 UI**：现有 DB 提示词库区块标题改「会话系统提示词」；新增「内置提示词」区块（分类分组列表 + 右侧正文编辑 + 保存范围单选 + 恢复默认 + 恢复全部），顶部风险提示；监听 `prompt_catalog_updated` 刷新。
- [ ] **Step 5: 跑通**：`cargo make ui-test-one PromptCatalogSection`、`cargo make ui-typecheck`。
- [ ] **Step 6: Commit**：`feat(ui): manage built-in prompts in settings`

---

### Task 9: 清尾与守卫

**Files:**
- Create: `scripts/check-prompt-literals.mjs`
- Modify: `Makefile.toml`（新增 `prompt-check`，并入 `docs-check`）
- Test: 脚本自测（`node scripts/check-prompt-literals.mjs` 在含违规样例时 exit 1）

**Interfaces:**
- Consumes: 前面全部任务完成。
- Produces: `cargo make prompt-check`。

- [ ] **Step 1: 写失败检查**：脚本扫描 `crates/**/*.rs`，命中 `"You are `、`"You must`、`你是一个`、`[Task protocol:` 等标记且不在 `crates/core/src/prompts/builtin`、不在 `#[cfg(test)]`/`tests/` 时输出 `file:line` 并 exit 1；先用仓库现状跑一次，把残留字面量清单当待办。
- [ ] **Step 2: 清理残留**：按清单把剩余提示词迁到内置文件或删除已迁移的常量；不得用注释/字符串拼接绕过检查。
- [ ] **Step 3: 全量验证**：`cargo make prompt-check`、`cargo make docs-check`、`cargo make ci`、`cargo make ui-test` → 全部 exit 0。
- [ ] **Step 4: 归档**：`cargo make change-archive prompt-registry`、`cargo make board-archive`，任务卡补 `verified: <sha>`。
- [x] **Step 5: Commit**：`chore: guard prompt literals and archive prompt registry`

---

## 实施结果（2026-12-15）

计划已全部执行，验证提交 `6b6fe87`；归档提交见 `docs/tasks/archive/2026-12/`。Step 复选框保留为过程记录，以下表为准。

| Task | 提交 | 实际落地 |
|---|---|---|
| 1 | `26faeba` | `core::prompts`（`PromptCatalog` / `PromptStore` / `save_override` / `reset_*` / `is_placeholder_body`）+ 4 个任务协议内置文件 |
| 2 | `e4352b2` | `features::prompts::watch`（notify 热加载） |
| 3 | `c1f8846` | `AppState.prompts` + `prompt.{list_catalog,save_override,reset_override,reset_all_overrides}` RPC + server/protocol 接线 |
| 4 | `4343bf5` | api 调用点迁移：`task_protocol_text`、`session.default`、`session.scaffold` |
| 5 | Task 5 提交 | agent-engine：`AgentProfile.prompt_id`、`role_system_prompt(&catalog, profile)`、executor 默认提示、thinker/critic/mcp_bridge/subagent 走目录 |
| 6 | `6607ba5` | planner：`planner.system` / `planner.decompose`，占位替换，删除 `COT_STEPS` 常量 |
| 7 | `f68a258` | llm：`routing.{rerank,decompose,clarify,scope}`、`LlmReranker::with_prompts`、`build_intent_router` 注入 |
| 8 | `7cb6d05` | Settings：`PromptCatalogSection` + `promptSlice` + `api/prompts.ts`，4 个 UI 测试 |
| 9 | `6b6fe87` | `scripts/check-prompt-literals.mjs` + `cargo make prompt-check`（并入 `docs-check`）+ `workflow.generate` 迁移 |

偏离说明：
- Task 8 不再新增四个 `#[tauri::command]`：桌面端只有通用 `rpc` 代理，业务方法由 daemon 暴露，故只加前端 api/store/UI。
- Task 7 未给 `IntentRouter` 加 `with_prompts`：提示词全部在 `LlmReranker`（拆解器实现）内构造，往 router 加转发方法会引入无法下转型的死参数，故注入点在 `LlmReranker`。
- `crates/api/src/clarification.rs` 只有面向用户的模板文案，没有发给模型的提示，未建文件。

验证：`cargo make ci`、`cargo make ui-test`（29 文件 / 161 测试）、`cargo make docs-check`、`cargo make board-check` 全部通过；`prompt-check` 正反两向验证过（探针文件命中即 exit 1）。

后续修订（2026-12-15）：内置提示词正文全量中文化（`crates/core/src/prompts/builtin/`，frontmatter 未动），并同步中文化代码侧拼入提示的英文片段（planner 工具清单 / 无工具分支 / `## 近期对话`、intent 拆解头部）与工具审批 / 拒绝反馈文案（`agent` 的 `tools/registry.rs`、`tools/subagent.rs`，`llm` 的 `tool_policy.rs`）；`{{占位符}}`、工具名等契约字面量原样保留，测试断言同步更新。验证：`cargo test --workspace` 除 `agent-server` 的 `tests/domain_config.rs` 外全绿（该集成测试引用已不存在的 `model.add_model` 方法，属既有失败，与本次改动无关）；`cargo make ui-test`（29 文件 / 164 测试）、`cargo make docs-check`、`rust-fmt`、`rust-clippy` 全部通过。
