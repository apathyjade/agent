# 意图管理模块优化实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把意图模型收敛为「标签 + 可解析能力包」，统一解析入口并接通工具三态权限、Skill 收窄、默认执行子 agent，同时清理遗留字段与死代码。

**Architecture:** 存储层新增 `tool_permissions`（JSON 三态表）与 `default_subagent` 列，复用 `system_prompt_appendix` / `model_id` / `max_iterations` / `resource_scopes`；在 `crates/api` 新增唯一 resolver，把 `intent_id` 解析为 `ResolvedIntent` 快照，DAG、todo、子代理三条执行路径共用；旧 `llm/intent` 路由栈与配置开关整体下线。

**Tech Stack:** Rust（rusqlite / Tokio / Rig 0.46）+ React 19 / TypeScript / antd 6；命令一律走 `cargo make`。

**Spec:** `docs/design/2026-12-19-intent-capability-package-design.md`

## Global Constraints

- 一律用 `cargo make <task>`，禁止裸 `cargo` / `pnpm` / `npx`。
- 禁止 `unwrap`/`expect`（`clippy.toml`）；禁止 `as any`、`@ts-ignore`、`@ts-expect-error`。
- 注释/文档用简体中文；`crates/desktop/src/app/commands/` 下 `#[tauri::command]` 必须在属性上方有 `///` 文档；提交前跑 `cargo make docs-check`。
- AI 只做到本地 `commit`，禁止 `git push`。
- 开工前在 `docs/tasks/items/` 按 Task 建卡，推进状态按看板流程走。
- 工作流相关不动（设计文档 §9 待定）；仅从意图中移除 `workflow` 字段与文案。

## Review Focus

- 未配置工具权限时必须完全跟随系统默认，不能被误判成拒绝或允许。
- 系统/角色硬拒绝（Deny）在意图配置 `允许` 时仍必须拒绝。
- 意图引用的 skill / MCP / 子 agent 不存在时告警并跳过，不能阻断任务或 panic。
- 意图被删除或禁用后，历史落点里的 `intent_id` 不能导致任务失败。
- 旧数据 `allowed_tools` 迁移后语义不能丢；未迁移列不能被新代码读取。

---

### Task 1: 能力包存储模型与迁移

**Files:**
- Modify: `crates/core/src/db/models.rs`（`IntentRecord`）
- Modify: `crates/core/src/db/repository.rs`（建表 ~217 行、迁移 ~726 行附近）
- Modify: `crates/core/src/db/intent_repo.rs`
- Test: `crates/core/src/db/intent_repo.rs` 内 `#[cfg(test)]`

**Interfaces:**
- Produces: `pub enum ToolPermission { Allow, Ask, Deny }`（serde snake_case）；`IntentRecord.tool_permissions: BTreeMap<String, ToolPermission>`、`IntentRecord.default_subagent: Option<String>`；字段 `model_override` 映射列 `model_id`，`max_turns` 映射列 `max_iterations`，`prompt_appendix` 映射列 `system_prompt_appendix`。

- [ ] **Step 1: 写失败测试**：旧行 `allowed_tools = '["read","grep"]'` 迁移后 `tool_permissions == {"read":"allow","grep":"allow"}`；旧行 `allowed_tools` 为空 → `{}`；未设 `default_subagent` 的旧行为 `None`。
- [ ] **Step 2: 运行失败测试**：`cargo make rust-test-one intent_repo` 确认编译/断言失败。
- [ ] **Step 3: 实现**：建表/迁移新增 `tool_permissions TEXT NOT NULL DEFAULT '{}'`、`default_subagent TEXT NOT NULL DEFAULT ''`；迁移时把非空 `allowed_tools` 转成 Allow 表；`IntentRecord` 去掉 `path`/`confidence_threshold`/`fallback_intent`/`auto_escalate`/`workflow`/`default_agent`/`scope`/`role_config` 的读写（旧列保留但不再使用）。
- [ ] **Step 4: 运行测试通过**：`cargo make rust-test-one intent_repo`。
- [ ] **Step 5: Commit**：`feat(core): add intent tool permission storage and migration`。

### Task 2: 意图 API DTO、CRUD、导入导出与级联清理

**Files:**
- Modify: `crates/api/src/intent.rs`（`IntentInfo` ~56、`IntentInput` ~286、CRUD ~951–1062、导入导出 ~1070–1122）
- Modify: `crates/core/src/db/scope_repo.rs` / `intent_repo.rs`（级联删除）
- Test: `crates/api/src/intent.rs` 内测试 + `crates/api/tests/`（如已有意图测试文件则扩展）

**Interfaces:**
- Consumes: Task 1 的 `IntentRecord`、`ToolPermission`。
- Produces: `IntentInfo` / `IntentInput` 新字段：`tool_permissions: BTreeMap<String, ToolPermission>`、`skills: Vec<String>`、`mcp_servers: Vec<String>`、`prompt_appendix: Option<String>`、`default_subagent: Option<String>`、`model_override: Option<String>`、`max_turns: Option<usize>`；移除 `allowed_tools` 及全部遗留路由字段；导出 JSON 含 skills/MCP 绑定。

- [ ] **Step 1: 写失败测试**：(a) 创建意图带三态权限与 `default_subagent`，读回一致；(b) 导出再导入后 skill/MCP 绑定不丢；(c) `delete_intent` 后 `resource_scopes` 无残留行；(d) 删除意图删除对应领域/绑定。
- [ ] **Step 2: 运行失败测试**：`cargo make rust-test-one intent`。
- [ ] **Step 3: 实现 DTO/CRUD 字段映射与资源绑定读写；导出/导入改为包含绑定；删除时清理 `resource_scopes`。**
- [ ] **Step 4: 运行通过**。
- [ ] **Step 5: Commit**：`feat(api): align intent DTO and bindings with capability package`。

### Task 3: 统一 resolver 与工具权限叠加

**Files:**
- Create: `crates/api/src/intent_resolver.rs`
- Modify: `crates/api/src/lib.rs`（导出模块）
- Test: `crates/api/src/intent_resolver.rs` 内测试

**Interfaces:**
- Consumes: `IntentRecord`、`Database`、agent 目录、skill 列表。
- Produces:
  - `pub struct ResolvedIntent { intent_id: String, name: String, tool_permissions: BTreeMap<String, ToolPermission>, skills: Vec<String>, mcp_servers: Vec<String>, prompt_appendix: Option<String>, default_subagent: Option<String>, model_override: Option<String>, max_turns: Option<usize>, warnings: Vec<String> }`
  - `pub fn resolve_intent(db: &Database, intent_id: &str) -> Option<ResolvedIntent>`
  - `pub fn effective_tool_permission(system: ToolPermission, intent: Option<ToolPermission>, system_hard_deny: bool) -> ToolPermission`
- 规则：`system_hard_deny` → `Deny`；意图 `Deny` > 意图 `Allow` > 意图 `Ask` > 系统默认；`None` 返回系统默认。

- [ ] **Step 1: 写失败测试**：优先级矩阵（硬拒绝压倒 Allow；意图 Allow 提权系统 Ask；意图 Deny 压系统 Allow；None 跟随系统）；意图不存在/禁用返回 `None`；悬空 skill/MCP 进 `warnings` 且不失败。
- [ ] **Step 2: 运行失败测试**：`cargo make rust-test-one intent_resolver`。
- [ ] **Step 3: 实现 resolver 与纯函数。**
- [ ] **Step 4: 运行通过**。
- [ ] **Step 5: Commit**：`feat(api): add unified intent capability resolver`。

### Task 4: 接入 DAG / todo / 子代理执行链

**Files:**
- Modify: `crates/api/src/dag_runner.rs`（`HarnessNodeExecutor::execute` ~153–204）
- Modify: `crates/api/src/todo_runner.rs`（`TodoExecutor::run` ~83–119）
- Modify: `crates/api/src/session.rs`（子代理 `source_intent_id` 路径 ~1973–2020、任务 brief；`skill_appendix: None` ~1596）
- Modify: `crates/agent/src/tools/policy.rs` / `RunPolicy` 构造处（按需把三态表编译进 `PermissionRule`）
- Test: 上述文件内测试 + `crates/api/tests/`

**Interfaces:**
- Consumes: `resolve_intent`、`effective_tool_permission`。
- Produces: 三条路径统一调用 resolver：`default_subagent` 覆盖节点角色（留空沿用）；`model_override` / `max_turns` 覆盖；`prompt_appendix` 与绑定 skill 按「角色提示 → 附录 → `[skill: 名字]` → 任务指令」注入；解析快照写入任务状态与 `turn_logs.intent_json`。

- [ ] **Step 1: 写失败测试**：DAG 节点带 `intent_id` 时角色/工具权限/模型/轮数按包生效；todo 条目同样生效；子代理 `source_intent_id` 生效；无能力包字段时行为与现状一致；意图缺失不阻断。
- [ ] **Step 2: 运行失败测试**。
- [ ] **Step 3: 实现三条路径接入与快照记录。**
- [ ] **Step 4: 运行通过**：`cargo make rust-test-one dag_runner`、`todo_runner`、`session`。
- [ ] **Step 5: Commit**：`feat(api): apply resolved intent capabilities in execution paths`。

### Task 5: 识别面提示词与 Skill 收窄

**Files:**
- Modify: `crates/api/src/session.rs`（`build_turn_intent_context` ~1211–1604，提示词构造 ~1310）
- Modify: `crates/api/src/skills.rs`（`render_skill_appendix` ~64，接入调用）
- Test: `crates/api/src/session.rs` 内测试

**Interfaces:**
- Consumes: `ResolvedIntent`、`render_skill_appendix`。
- Produces: 候选意图提示词含 `name/description/examples`，不含 `task_appendix`；命中后按绑定 skill 收窄并注入。

- [ ] **Step 1: 写失败测试**：候选清单包含 examples、不含附录；绑定 skill 的意图执行提示只含勾选 skill 且带 `[skill: 名字]`；未绑定 skill 时维持默认；`turn_logs.intent_json` 的 `tasks` 写入命中记录（非空）。
- [ ] **Step 2: 运行失败测试**。
- [ ] **Step 3: 实现提示词与 skill 注入修复；清理废弃的 `parse_turn_intents`/`TurnTaskEntry` 或补齐使用。**
- [ ] **Step 4: 运行通过**：`cargo make rust-test-one session`。
- [ ] **Step 5: Commit**：`fix(api): surface intent examples and narrow bound skills`。

### Task 6: 前端意图编辑器、列表与任务面板

**Files:**
- Modify: `crates/desktop/frontend/src/components/management/IntentManagerPage.tsx`（编辑器 ~355–900）
- Modify: `crates/desktop/frontend/src/components/session/TaskPanel.tsx`（意图显示）
- Modify: `crates/desktop/frontend/src/api/intent.ts`、`crates/desktop/frontend/src/types/index.ts`

**Interfaces:**
- Consumes: Task 2 的 DTO（`tool_permissions`、`default_subagent`、`model_override`、`max_turns`、`prompt_appendix`、skills/MCP）。
- Produces: 编辑器分「识别」「能力包」两区；工具权限每工具三态选择（默认不配置 = 跟随系统）；默认执行子 agent 单选（来自 agent 目录）；列表卡片展示绑定摘要与悬空提示；任务面板显示意图名称（解析不到回退 id）。

- [ ] **Step 1: 改类型与 API 层，删 `as any`/遗留字段引用。**
- [ ] **Step 2: 实现编辑器两区与能力包控件，移除过时文案与「仅存储字段」展示。**
- [ ] **Step 3: 实现摘要/悬空提示与任务面板意图名显示。**
- [ ] **Step 4: 验证**：`cargo make ui-typecheck`、`cargo make ui-test`。
- [ ] **Step 5: Commit**：`feat(ui): rework intent editor into label and capability package`。

### Task 7: 遗留字段、路由栈与种子清理

**Files:**
- Modify: `crates/features/src/intent_management/seeds.rs`
- Modify: `crates/api/src/intent.rs`（routing config DTO ~137–224、`decide_session_intent_change` ~613）
- Modify/Delete: `crates/llm/src/intent/{router,classifier,probe,metrics,index}.rs`
- Modify: `docs/agents/business.md` §意图管理、`docs/design/2026-12-16-intent-task-binding-refactor-design.md` 标注被取代
- Test: 相关 crate 测试

**Interfaces:**
- Confirms no callers before deletion（grep + `cargo make rust-check`）。

- [ ] **Step 1: grep 确认 `llm/intent` 路由栈与 `config.intent` 路由字段无执行调用方。**
- [ ] **Step 2: 删除死代码与配置开关，种子意图去掉遗留字段、按需填新字段。**
- [ ] **Step 3: 更新 `docs/agents/business.md` 意图管理描述为最终语义。**
- [ ] **Step 4: 验证**：`cargo make rust-check`、`cargo make rust-clippy`、`cargo make rust-test`。
- [ ] **Step 5: Commit**：`refactor: remove legacy intent routing and dead fields`。

### Task 8: 全量验证

- [ ] **Step 1**: `cargo make ci`（fmt + clippy + tsc + rust test + ui build）通过。
- [ ] **Step 2**: `cargo make docs-check`、`cargo make board-check`（若看板已更新）通过。
- [ ] **Step 3**: 按 Review Focus 逐条确认测试覆盖，记录结果；更新任务卡为待验收并填 `verified: <sha>`。
