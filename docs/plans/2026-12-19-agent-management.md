# Agent 管理编辑能力 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Agent 管理页从只读列表升级为完整管理：右侧抽屉表单 + 源码双模式编辑、新建、改名、复制内置覆盖、删除，保存写回磁盘 Markdown 并即时刷新目录。

**Architecture:** 纯文件存储不变（全局 `<config>/agents`、项目 `<workspace>/agents`）。`features::agents` 新增 `document`（字段校验 / Markdown 渲染解析）与 `store`（id 校验 / 文件读写删）；`api::agents` 提供 5 个操作并在写后调用 `AppState::reload_agents()` 原子替换目录；`protocol`/`server` 接线 5 个 RPC；前端新增 `AgentEditDrawer` 并接入 `AgentsPanel`。

**Tech Stack:** Rust（Tokio/reqwest 无关，serde / serde_yaml / notify 已有）、Tauri RPC（JSON-RPC）、React 19 + TypeScript + antd 6 + Vitest/Testing Library。

**Spec:** `docs/design/2026-12-19-agent-management-design.md`

## Global Constraints

- 注释/文档简体中文；标识符、字符串字面量、log 消息、错误 Display 全英文（前端 UI 文案中文）。
- 不写 `unwrap`/`expect`（新代码遵守 clippy）；SQL/日志不泄敏感值。
- 命令统一 `cargo make <task>`；前端依赖用 pnpm，不产生 `package-lock.json`。
- 所有写盘只允许落在 `agents_global_root` / `agents_project_root` 之下；id 拒绝 `..`、绝对路径、反斜杠、Windows 非法字符。
- 保存 / 删除后必须同步 `reload_agents()`；文件监听线程作兜底。
- 不执行 `git push`；只做本地 commit。
- 测试先行：每个任务先写失败测试，再写最小实现，再跑验证并 commit。

## Review Focus

这些输入/失败模式规格里提过但最容易伤到用户，各自绑定到对应任务的测试：

1. 非法 id（`../x`、`/abs`、`a/../b`、`a\b`、`C:x`、`.`/`..` 段、首尾点或空格、空段）→ 报错且不写盘。Task 2 `validate_id_rejects_bad_ids`。
2. 正文以空行开头 / 含 CRLF / BOM → 渲染与解析往返不丢内容、不漂移。Task 1 `render_normalizes_leading_blank_lines_and_round_trips`。
3. raw 模式 `name` 与目标 id 不一致或 YAML 非法 → 报错且原文件不变。Task 3 `save_raw_rejects_bad_name_and_keeps_file`。
4. 改名时旧文件不存在 / 目标已存在 → 报错、无残留新文件；删除项目覆盖后回退到同名全局定义。Task 3 `rename_rejects_missing_source_or_existing_target`、`delete_project_override_falls_back_to_global`。
5. 复制内置为全局/项目时目标已存在 → 报「已存在」，不覆盖已有覆盖文件。Task 3 `create_rejects_existing_id`。

---

### Task 0: 流程准备（任务卡 + OpenSpec change）

**Files:**
- Create: `docs/tasks/items/agent-management.md`
- Create: `openspec/changes/agent-management/proposal.md`
- Create: `openspec/changes/agent-management/design.md`
- Create: `openspec/changes/agent-management/tasks.md`

**Interfaces:**
- Consumes: 无
- Produces: 任务卡 frontmatter `status: 进行中` + `change: agent-management`；OpenSpec change 目录供 `cargo make flow-check` 校验。

- [ ] **Step 1: 写任务卡 `docs/tasks/items/agent-management.md`**

frontmatter 按现有卡片格式（参考 `docs/tasks/items/task-panel-height-collapse.md`）：

```markdown
---
type: task
status: 进行中
req: "[[prd/thinking-chain-and-multi-agent]]"
id: agent-management#1
change: agent-management
---
# Agent 管理编辑能力

Agent 管理页支持新建、编辑（表单/源码双模式）、改名、复制内置覆盖与删除 agent 定义。
```

- [ ] **Step 2: 写 OpenSpec change 三个文件**

- `proposal.md`：frontmatter `grade: small`；Why（现在只有只读列表）、What Changes（5 个 RPC + 抽屉 + 管理操作）、Impact（`crates/features/src/agents`、`crates/api/src/agents.rs`、`crates/protocol/src/methods.rs`、`crates/server/src/{dispatch.rs,methods/agents.rs}`、`crates/desktop/frontend/src/{api/agents.ts,types/index.ts,components/management/AgentsPanel.tsx,components/management/AgentEditDrawer.tsx}`）。
- `design.md`：链接 `docs/design/2026-12-19-agent-management-design.md` 并摘录关键决策（RPC 表、落盘规则、双模式切换）。
- `tasks.md`：与下方 Task 1–8 一一对应的勾选清单。

- [ ] **Step 3: 校验并提交**

Run: `cargo make board-check` 与 `cargo make flow-check`
Expected: 都通过。

```bash
git add docs/tasks/items/agent-management.md openspec/changes/agent-management docs/design/2026-12-19-agent-management-design.md
git commit -m "docs: add agent management task card and openspec change"
```

---

### Task 1: features — 字段模型、校验与 Markdown 渲染/解析

**Files:**
- Create: `crates/features/src/agents/document.rs`
- Modify: `crates/features/src/agents/mod.rs`（加 `pub mod document;`）
- Test: 同文件 `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: `agent_engine::agents_catalog::agent_def::{AgentDef, AgentMode, AgentSource, ModelSpec, PermissionRule}`、`super::discovery::parse_agent`
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
  pub struct AgentFields {
      pub description: String,
      pub mode: AgentMode,
      #[serde(default)] pub model: Option<ModelSpec>,
      #[serde(default)] pub tools: Vec<String>,
      #[serde(default)] pub skills: Vec<String>,
      #[serde(default)] pub mcp_servers: Vec<String>,
      #[serde(default)] pub permissions: Vec<PermissionRule>,
      #[serde(default)] pub steps: Option<usize>,
      #[serde(default)] pub hidden: bool,
      #[serde(default)] pub color: Option<String>,
      #[serde(default)] pub disabled: bool,
      #[serde(default)] pub system: String,
  }
  pub fn fields_from_def(def: &AgentDef) -> AgentFields;
  pub fn validate_fields(fields: &AgentFields) -> Result<(), String>;
  pub fn render_markdown(fields: &AgentFields) -> Result<String, String>;
  pub fn parse_markdown(raw: &str) -> Result<AgentFields, String>;
  pub fn validate_raw_for_id(raw: &str, id: &str) -> Result<(), String>;
  ```

- [ ] **Step 1: 写失败测试**（同一 `tests` 模块）

```rust
#[test]
fn render_then_parse_round_trips_fields() { /* 全字段填充，含 permissions + 多行 system；render_markdown → parse_markdown 结果 == 原 fields */ }

#[test]
fn render_omits_default_and_empty_fields() {
    /* 最小 fields render 后，raw 不含 "name:"、"skills:"、"hidden:"、"disabled:"、"steps:"、"model:"，且以 "---\n" 开头 */
}

#[test]
fn render_normalizes_leading_blank_lines_and_round_trips() {
    /* system = "\n\nBody\r\nline" → 渲染后 parse 回来的 system == "Body\nline"（去前导空行并归一化换行） */
}

#[test]
fn validate_fields_rejects_bad_input() {
    /* description 空白 → Err；steps = Some(0) → Err；model = Some(provider:"", model:"x") → Err；permission.action 空 → Err */
}

#[test]
fn parse_markdown_rejects_missing_frontmatter() {
    /* "# no frontmatter" → Err */
}

#[test]
fn validate_raw_for_id_rejects_conflicting_name() {
    /* "---\nname: other\ndescription: x\n---\nB" 配 id "target" → Err 且消息含 "other" 与 "target" */
}
```

- [ ] **Step 2: 运行验证失败**

Run: `cargo make rust-test-one agent_features`（或 `cargo test -p agent-features agents::document` 对应的 cargo make 任务名，按 `Makefile.toml` 的 `rust-test-one` 用法传 `document`）
Expected: FAIL（模块/函数不存在）。

- [ ] **Step 3: 实现 `document.rs`**

要点：
- `fields_from_def`：`tools/skills/mcp_servers` 的 `Option<Vec<_>>` 用 `unwrap_or_default()`。
- `validate_fields`（错误消息英文）：`description.trim().is_empty()` → `"description must not be empty"`；`steps == Some(0)` → `"steps must be at least 1"`；`model` 两端 `trim().is_empty()` → `"model provider and model must not be empty"`；权限 `action`/`resource` 空白 → `"permission action and resource must not be empty"`。
- `render_markdown`：先 `validate_fields`；用 `serde_yaml::Mapping` 手写键顺序 `description, mode, model, tools, skills, mcp_servers, permissions, steps, hidden, color, disabled`，只在非默认/非空时插入（`hidden`/`disabled` 仅 `true` 时；数组仅非空；`description` 总是写），**不写 `name`**；正文取 `fields.system.replace("\r\n", "\n").replace('\r', "\n").trim_start_matches('\n')`；输出 `format!("---\n{}---\n{}", serde_yaml::to_string(&Value::Mapping(map)).map_err(...)?, body)`。
- `parse_markdown`：`parse_agent(raw, "", AgentSource::Builtin)?` → `fields_from_def` → `validate_fields` 后返回。
- `validate_raw_for_id`：`let def = parse_agent(raw, id, AgentSource::Global)?;` 若 `def.id != id` 返回 `Err(format!("frontmatter name `{}` does not match target id `{}`", def.id, id))`。

- [ ] **Step 4: 运行验证通过**

Run: 同上测试命令（含 `agents::document` 测试）
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/features/src/agents/document.rs crates/features/src/agents/mod.rs
git commit -m "feat(features): add agent fields validation and markdown rendering"
```

---

### Task 2: features — id 校验与文件读写删

**Files:**
- Create: `crates/features/src/agents/store.rs`
- Modify: `crates/features/src/agents/mod.rs`（加 `pub mod store;`）
- Test: 同文件 tests

**Interfaces:**
- Consumes: `std::path::{Path, PathBuf}`、`std::fs`
- Produces:
  ```rust
  pub fn validate_id(id: &str) -> Result<(), String>;
  pub fn agent_file_path(root: &Path, id: &str) -> Result<PathBuf, String>;
  pub fn read_agent_file(root: &Path, id: &str) -> Result<String, String>;
  pub fn write_agent_file(root: &Path, id: &str, raw: &str) -> Result<PathBuf, String>;
  pub fn delete_agent_file(root: &Path, id: &str) -> Result<bool, String>;
  ```

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn validate_id_accepts_nested_ascii_ids() { /* "reviewer"、"team/reviewer"、"code-review_2" 均 Ok */ }

#[test]
fn validate_id_rejects_bad_ids() {
    /* 逐个断言 Err：""、"../x"、"/abs"、"a/../b"、"a\\b"、"C:x"、"."、".."、"a//b"、"a/"、"/a"、".hidden"、"trail."、"trail "、超过 200 字符 */
}

#[test]
fn write_creates_nested_dirs_and_overwrites() {
    /* 写 "team/reviewer" 生成 <root>/team/reviewer.md 且内容一致；再写同 id 覆盖成功，目录无临时残留文件 */
}

#[test]
fn read_and_delete_round_trip() {
    /* 读不存在文件 → Err；删除不存在文件 → Ok(false)；写入后删除 → Ok(true) 且文件消失 */
}
```

- [ ] **Step 2: 运行验证失败**

Expected: FAIL。

- [ ] **Step 3: 实现 `store.rs`**

规则：id 总长 ≤ 200；按 `/` 切段，段非空、`!= "."`、`!= ".."`、不以 `.` 或空格开头/结尾、不含 `\ : * ? " < > |` 及控制字符；`agent_file_path` 拼接 `root.join(seg...).with_extension("md")`，并断言结果以 `root` 为前缀。`write_agent_file`：`create_dir_all(parent)` → 写同目录临时文件 `.{name}.tmp-{pid}-{nanos}` → `fs::rename`；Windows 覆盖失败（目标已存在）时先 `remove_file(&path)` 再重试 rename；任何失败清理临时文件并返回错误字符串。`delete_agent_file`：`NotFound` 返回 `Ok(false)`，其他 IO 错误返回 `Err`。

- [ ] **Step 4: 运行验证通过**

Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/features/src/agents/store.rs crates/features/src/agents/mod.rs
git commit -m "feat(features): add agent file path validation and storage helpers"
```

---

### Task 3: api — 目录重载与 agents 管理操作

**Files:**
- Modify: `crates/api/src/state.rs`（新增 `reload_agents`）
- Modify: `crates/api/src/agents.rs`（新增 `AgentDetail`、`SaveAgentInput`、`get_agent`、`save_agent`、`delete_agent`、`render_agent`、`parse_agent_fields`）
- Test: `crates/api/tests/agent_management.rs`（新建，沿用 `crates/api/tests/agents_catalog.rs` 的 `AppState::new` + tempdir 装配方式）

**Interfaces:**
- Consumes: Task 1/2 的 `agent_features::agents::{document::*, store::*}`、`agent_core::error::AppError`（`InvalidInput(String)` / `NotFound(String)` / `Io`）
- Produces（`agent_api::agents`）:
  ```rust
  pub struct AgentDetail { /* 序列化结构：id, description, mode: String,
    model: Option<ModelSpec>, tools: Vec<String>, skills: Vec<String>, mcp_servers: Vec<String>,
    permissions: Vec<PermissionRule>, steps: Option<usize>, hidden: bool, color: Option<String>,
    disabled: bool, system: String, source: String, path: Option<String>, editable: bool, raw: String */ }
  pub struct SaveAgentInput { pub source: String, pub id: String, pub original_id: Option<String>,
    pub mode: String, pub fields: Option<AgentFields>, pub raw: Option<String> }
  pub fn get_agent(state: &AppState, id: &str) -> Result<AgentDetail, AppError>;
  pub fn save_agent(state: &AppState, input: SaveAgentInput) -> Result<AgentDetail, AppError>;
  pub fn delete_agent(state: &AppState, source: &str, id: &str) -> Result<bool, AppError>;
  pub fn render_agent(fields: &AgentFields) -> Result<String, AppError>;
  pub fn parse_agent_fields(raw: &str) -> Result<AgentFields, AppError>;
  ```
  以及 `AppState::reload_agents(&self) -> Arc<AgentCatalog>`。

- [ ] **Step 1: 写失败测试**（`crates/api/tests/agent_management.rs`，helper `fn tmp_state() -> (tempfile::TempDir, Arc<AppState>)`）

```rust
#[test]
fn save_fields_creates_file_and_reloads_catalog() { /* project + create，fields 全量；断言返回 detail：editable=true、source="project"、raw 可被 parse_markdown；随后 list_agents 含该 id 且 mode/description 正确；磁盘文件存在 */ }
#[test]
fn create_rejects_existing_id() { /* 先 create "reviewer"，再次 original_id=None 同 id → Err，原文件内容不变 */ }
#[test]
fn update_requires_existing_file() { /* original_id=Some("ghost") 且文件不存在 → Err，不产生文件 */ }
#[test]
fn rename_rejects_missing_source_or_existing_target() { /* 旧文件不存在 → Err；目标已存在 → Err 且旧文件仍在、目标未被覆盖 */ }
#[test]
fn rename_moves_file_and_removes_old() { /* 建 "old"，save original_id=Some("old"), id="team/new" → 旧文件消失、新文件存在、catalog 只有新 id */ }
#[test]
fn save_raw_preserves_unknown_frontmatter() { /* raw 含 custom_field: keep 与合法 frontmatter → 保存后文件原文逐字保留（含 custom_field） */ }
#[test]
fn save_raw_rejects_bad_name_and_keeps_file() { /* 先建文件，再 raw 里写 name: other 或坏 YAML → Err，磁盘原文未变 */ }
#[test]
fn delete_project_override_falls_back_to_global() { /* 全局+项目同名 reviewer，list 只见 project；delete project → Ok(true)；list 变成 global；删不存在 → Ok(false) */ }
#[test]
fn builtin_detail_is_readonly_and_can_be_overridden() { /* get_agent("planner") → source="builtin"、editable=false、path=None、raw 非空；save_agent global + parse_agent_fields(raw) → 成功创建文件且 detail.editable=true、source="global" */ }
#[test]
fn get_and_ops_reject_invalid_input() { /* get_agent("nope") → Err(NotFound)；save source="builtin" → Err(InvalidInput)；id="../x" → Err */ }
#[test]
fn render_and_parse_fields_round_trip() { /* render_agent(fields) → parse_agent_fields(raw) == fields */ }
```

- [ ] **Step 2: 运行验证失败**

Run: `cargo make rust-test-one agent_management`
Expected: FAIL（编译失败：符号缺失）。

- [ ] **Step 3: 实现**

- `state.rs::reload_agents` 仿照 `reload_prompts`（`load_catalog(&self.agents_project_root, &self.agents_global_root)`，写锁替换，poison 时 `log::warn!`），返回新 `Arc<AgentCatalog>`。
- `root_for(state, source)`：`"global" → state.agents_global_root.clone()`、`"project" → state.agents_project_root.clone()`、其余 `AppError::InvalidInput`。
- `get_agent`：从 `state.agents` 快照 `catalog.get(id)`（不存在 → `NotFound`）；`fields = fields_from_def(&def)`；`editable = !matches!(def.source, AgentSource::Builtin)`；`path` editable 时 `agent_file_path(root, &def.id)?` 的字符串；`raw` editable 时 `read_agent_file(root, &def.id)?`，builtin 时 `render_markdown(&fields).unwrap_or_default()`；`source` 字符串按 `builtin/global/project`；`model` 用 `fields.model` 结构化输出（不是 `provider/model` 扁平串）。
- `save_agent`：
  1. `root = root_for`；`agent_file_path(&root, &input.id)?` 校验 id。
  2. 按 `mode` 取 `raw_to_write`：`"fields"` → `fields.ok_or(InvalidInput)` → `render_markdown`；`"raw"` → `raw.ok_or(InvalidInput)` → `validate_raw_for_id(&raw, &input.id)`；其他值 `InvalidInput("mode must be \`fields\` or \`raw\`")`。映射 `String` 错误为 `AppError::InvalidInput`。
  3. 按 `original_id`：`None` → 若 `agent_file_path(&root, &id)?` 已存在则 `InvalidInput("agent already exists: {id}")`，然后写；`Some(orig)` 且 `orig == id` → 旧文件必须存在否则 `InvalidInput("agent does not exist: {orig}")`，然后写；`Some(orig)` 且 `orig != id` → 校验 `orig`/`id` 路径；旧文件必须存在、新文件必须不存在（错误消息同上风格），写新文件成功后 `delete_agent_file(&root, &orig)?`，删除旧失败则 `delete_agent_file(&root, &id)` 回滚并返回错误。
  4. 成功后 `state.reload_agents()`，返回 `get_agent(state, &input.id)`。
- `delete_agent`：`root_for` → `delete_agent_file` → 若 `true` 则 `reload_agents()` → 返回 bool；路径错误映射 `InvalidInput`。
- `render_agent` / `parse_agent_fields`：直接包装 `render_markdown` / `parse_markdown`，`String` 错误 → `AppError::InvalidInput`。

- [ ] **Step 4: 运行验证通过**

Run: `cargo make rust-test-one agent_management`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/agents.rs crates/api/src/state.rs crates/api/tests/agent_management.rs
git commit -m "feat(api): add agent management operations and catalog reload"
```

---

### Task 4: protocol + server — 5 个 RPC 接线

**Files:**
- Modify: `crates/protocol/src/methods.rs`（`AGENTS_LIST` 附近新增 5 个常量）
- Modify: `crates/server/src/methods/agents.rs`（5 个 handler）
- Modify: `crates/server/src/dispatch.rs`（`AGENTS_LIST` 分支附近新增 5 个 match 臂）

**Interfaces:**
- Consumes: Task 3 的 `agent_api::agents::{get_agent, save_agent, delete_agent, render_agent, parse_agent_fields, SaveAgentInput}`、`super::params::{required_str, optional_str, internal, invalid_params, serialization_failure}`
- Produces: 方法常量与 handler，与前端 `api/agents.ts` 的 5 个方法名一一对应：
  - `agents.get_agent`（`{ id }`）
  - `agents.save_agent`（`{ source, id, original_id?, mode, fields?, raw? }`）
  - `agents.delete_agent`（`{ source, id }`）
  - `agents.render_agent`（`{ fields }`）
  - `agents.parse_agent`（`{ raw }`）

- [ ] **Step 1: 写失败测试（协议常量）**：在 `crates/protocol/src/methods.rs` 保持现有风格（无测试模块时跳过单测，靠编译与 `cargo make rust-test` 覆盖）。
- [ ] **Step 2: 实现**

```rust
pub const AGENTS_GET: &str = "agents.get_agent";
pub const AGENTS_SAVE: &str = "agents.save_agent";
pub const AGENTS_DELETE: &str = "agents.delete_agent";
pub const AGENTS_RENDER: &str = "agents.render_agent";
pub const AGENTS_PARSE: &str = "agents.parse_agent";
```

server handler 签名统一 `pub async fn <name>(state: &AppState, params: &Value) -> Result<Value, RpcError>`：
- 本地 `fn map_error(error: AppError) -> RpcError`：`AppError::InvalidInput(_) | AppError::NotFound(_)` → `RpcError::new(codes::INVALID_PARAMS, error.to_string())`，其余 `internal(error)`。
- `save_agent` 参数：`source/id/mode` 用 `required_str`，`original_id/raw` 用 `optional_str`；`fields` 取 `params.get("fields")`，存在时 `serde_json::from_value::<AgentFields>(clone)` 失败 → `invalid_params("fields")`（注意 `null` 视为 None）。
- `delete_agent` 返回 `{ "removed": bool }`；`render_agent` 返回 `{ "raw": string }`；`parse_agent` 返回 `{ "fields": AgentFields }`；`get_agent` / `save_agent` 返回 `AgentDetail` 序列化。
- `dispatch.rs` 在 `methods::AGENTS_LIST` 之后加 5 个 `match` 臂。

- [ ] **Step 3: 验证**

Run: `cargo make rust-clippy`
Expected: PASS，无新增警告。

- [ ] **Step 4: Commit**

```bash
git add crates/protocol/src/methods.rs crates/server/src/methods/agents.rs crates/server/src/dispatch.rs
git commit -m "feat(server): wire agent management rpc methods"
```

---

### Task 5: 前端 — 类型与 API 封装

**Files:**
- Modify: `crates/desktop/frontend/src/types/index.ts`（`AgentSummary` 下方新增类型）
- Modify: `crates/desktop/frontend/src/api/agents.ts`

**Interfaces:**
- Consumes: `rpc`（`api/rpc.ts`）
- Produces:
  ```ts
  export interface AgentModelSpec { provider: string; model: string; variant?: string | null }
  export interface AgentPermissionRule { action: string; resource: string; effect: 'allow' | 'ask' | 'deny' }
  export interface AgentFields {
    description: string; mode: string; model: AgentModelSpec | null;
    tools: string[]; skills: string[]; mcp_servers: string[];
    permissions: AgentPermissionRule[]; steps: number | null;
    hidden: boolean; color: string | null; disabled: boolean; system: string;
  }
  export interface AgentDetail extends AgentFields {
    id: string; source: string; path?: string | null; editable: boolean; raw: string;
  }
  export type AgentSaveInput = {
    source: 'global' | 'project'; id: string; original_id?: string;
    mode: 'fields' | 'raw'; fields?: AgentFields; raw?: string;
  };
  // api/agents.ts
  export const getAgent = (id: string) => rpc<AgentDetail>('agents.get_agent', { id });
  export const saveAgent = (input: AgentSaveInput) => rpc<AgentDetail>('agents.save_agent', { ...explicit fields... });
  export const deleteAgent = (source: 'global' | 'project', id: string) => rpc<{ removed: boolean }>('agents.delete_agent', { source, id });
  export const renderAgent = (fields: AgentFields) => rpc<{ raw: string }>('agents.render_agent', { fields });
  export const parseAgent = (raw: string) => rpc<{ fields: AgentFields }>('agents.parse_agent', { raw });
  ```

- [ ] **Step 1: 实现类型与 API**（先加类型，供 Task 6/7 编译）。
- [ ] **Step 2: 验证**

Run: `cargo make ui-typecheck`
Expected: PASS。

- [ ] **Step 3: Commit**

```bash
git add crates/desktop/frontend/src/types/index.ts crates/desktop/frontend/src/api/agents.ts
git commit -m "feat(ui): add agent management types and api wrappers"
```

---

### Task 6: 前端 — AgentEditDrawer（表单 + 源码双模式）

**Files:**
- Create: `crates/desktop/frontend/src/components/management/AgentEditDrawer.tsx`
- Test: `crates/desktop/frontend/src/components/management/__tests__/AgentEditDrawer.test.tsx`

**Interfaces:**
- Consumes: Task 5 的 `AgentDetail`、`AgentFields`、`AgentSaveInput` 与 `renderAgent`、`parseAgent`、`saveAgent`、`message`(antd)
- Produces: `export function AgentEditDrawer(props: { open: boolean; mode: 'create' | 'edit'; detail: AgentDetail | null; onClose: () => void; onSaved: (detail: AgentDetail) => void })`

行为约定：
- 可选 `aria-label`：`agent-source`、`agent-id`、`agent-description`、`agent-mode`、`agent-model-provider`、`agent-model-model`、`agent-model-variant`、`agent-skills`、`agent-mcp-servers`、`agent-tools`、`agent-steps`、`agent-color`、`agent-system`、`agent-raw`；按钮文案「保存」「复制为全局」「复制为项目」「添加规则」；Segmented 文案「表单」「源码」。
- 打开时初始化：edit 用 `detail`（`source/id/originalId/fields/raw`、`plainDetail = detail`、`editable = detail.editable`）；create 用默认 `{source:'project', id:'', fields: 空字段, raw:'', plainDetail:null, editable:true}`，默认 `mode: 'subagent'`。
- 内置项（`plainDetail && !plainDetail.editable`）：表单全部禁用/只读，不显示保存，底部显示「复制为全局」「复制为项目」；点击时以 `detail` 转换出的 fields 调 `saveAgent({ source, id: detail.id, mode: 'fields', fields })`，成功后 `onSaved(saved)` 并把内部 `plainDetail` 更新为 saved、`editable = true`（保持抽屉打开，转为可编辑）。失败 `message.error`。
- 表单 ↔ 源码：切到源码调 `renderAgent(fields)`，成功后 `setRaw(res.raw); setView('source')`；切回表单调 `parseAgent(raw)`，成功 `setFields(res.fields); setView('form')`，失败 `message.error` 且留在源码模式。
- 保存：前端基础校验（ID 非空且不含 `\`、`..`、首尾 `/`；说明非空；model 若填了 provider 或 model 之一必须同时填）→ 构造 `AgentSaveInput`：`original_id` 在 create 时省略，edit 时传 `plainDetail.id`（即使未改名也要传，让后端走更新分支；改名时即为 `Some(oldId)`）；`mode: fields` 传 `fields`，`mode: raw` 传 `raw`。成功后 `message.success('已保存')`、`onSaved(saved)`、`onClose()`。

- [ ] **Step 1: 写失败测试**

```tsx
vi.mock('../../../api/agents', () => ({
  getAgent: vi.fn(), saveAgent: vi.fn(), deleteAgent: vi.fn(), renderAgent: vi.fn(), parseAgent: vi.fn(),
}));

const mkDetail = (over: Partial<AgentDetail> = {}): AgentDetail => ({ id: 'reviewer', source: 'project', editable: true, raw: '---\ndescription: x\n---\nBody', description: 'x', mode: 'subagent', model: null, tools: [], skills: [], mcp_servers: [], permissions: [], steps: null, hidden: false, color: null, disabled: false, system: 'Body', ...over });

it('新建表单保存时提交 project 来源与 fields', ...) // open + mode=create → 改 说明/ID → 点保存 → saveAgent 被调用且参数含 source:'project', mode:'fields', original_id undefined, fields.description
it('表单切源码调用 renderAgent 并展示原文', ...) // mock renderAgent resolved {raw:'---\n...'} → 点「源码」→ textarea[aria-label=agent-raw] 值等于 raw
it('源码切回表单调用 parseAgent，失败时留在源码模式', ...) // parseAgent rejected → 点「表单」→ message.error 被调用 / 仍在源码 textarea
it('编辑保存传 original_id 以支持改名', ...) // mode=edit detail=reviewer → 改 ID 为 team/reviewer → 保存 → original_id:'reviewer', id:'team/reviewer'
it('内置项只读并提供复制按钮', ...) // detail source builtin editable=false → 无「保存」，「复制为全局」存在；点击 → saveAgent({source:'global', id:'planner', mode:'fields', fields})
```

- [ ] **Step 2: 运行验证失败**

Run: `cargo make ui-test-one AgentEditDrawer`
Expected: FAIL（组件不存在）。

- [ ] **Step 3: 实现组件**

使用 antd `Drawer`（`width={720}`，`destroyOnClose`）、`Segmented`、`Input`、`Select`（模式与 tags 多选用 `mode="tags"`）、`InputNumber`、`Switch`、`Button`、`message`；权限规则用行内 Input/Select/删除按钮 + 「添加规则」。提示词与源码用等宽 `Input.TextArea`（`className="font-mono"`）。内部用受控 `useState`（不引 antd Form），`useEffect` 在 `open`/`detail` 变化时重置。

- [ ] **Step 4: 运行验证通过**

Run: `cargo make ui-test-one AgentEditDrawer`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/desktop/frontend/src/components/management/AgentEditDrawer.tsx crates/desktop/frontend/src/components/management/__tests__/AgentEditDrawer.test.tsx
git commit -m "feat(ui): add agent edit drawer with form and source modes"
```

---

### Task 7: 前端 — AgentsPanel 集成

**Files:**
- Modify: `crates/desktop/frontend/src/components/management/AgentsPanel.tsx`
- Test: `crates/desktop/frontend/src/components/management/__tests__/AgentsPanel.test.tsx`

**Interfaces:**
- Consumes: Task 5 的 `getAgent`、`deleteAgent`、`AgentDetail`；Task 6 的 `AgentEditDrawer`
- Produces: 无导出变更（页面组件）

交互：
- 把加载逻辑抽成 `load()`（首屏 `useEffect` 与保存/删除后共用）。
- `ManagerPageLayout` 的 `headerActions` 放「新建 Agent」按钮。
- 操作列：`编辑` 按钮（`e.stopPropagation()` → `openEdit(row.id)`）；`删除` 按钮仅 `row.source !== 'builtin'`，包 `Popconfirm title="确认删除该 agent 定义？"`，确认后 `deleteAgent(source, id)` → `message.success('已删除')` → `load()`。
- 行点击 / 编辑按钮：`setDetailLoading` + `getAgent(row.id)` → 打开抽屉 `{open:true, mode:'edit', detail}`；失败 `message.error`。
- 抽屉 `onSaved={() => load()}`、`onClose={() => setDrawerOpen(false)}`。删除项目覆盖后列表刷新会显示同名全局项。

- [ ] **Step 1: 写失败测试**

```tsx
vi.mock('../../../api/agents', () => ({ listAgents: vi.fn(), getAgent: vi.fn(), deleteAgent: vi.fn() }));
// mock antd message? 用 vi.mock('antd', async (importOriginal) => ... message.error/success 可断言）按需

it('渲染列表并在内置行隐藏删除按钮', ...) // listAgents → [builtin planner, project reviewer]；断言表格出现 planner/reviewer；builtin 行的删除按钮不存在
it('点击新建打开抽屉', ...) // 点「新建 Agent」→ 出现「新建 Agent」抽屉标题
it('点击行调用 getAgent 并打开编辑抽屉', ...) // getAgent resolved detail；点 reviewer 行 → getAgent('reviewer') 被调用
it('删除项目定义后刷新列表', ...) // deleteAgent resolved {removed:true}；触发删除确认 → deleteAgent('project','reviewer') 被调用且 listAgents 被调用两次
```

- [ ] **Step 2: 运行验证失败**

Run: `cargo make ui-test-one AgentsPanel`
Expected: FAIL。

- [ ] **Step 3: 实现 `AgentsPanel.tsx` 改造**

保留现有列（ID/说明/模式/来源/模型/技能/MCP/状态），新增「操作」列（fixed right，width 140）；`loading` 加载态保留。注意来源列的 `path` 显示仍可用 `row.path`。

- [ ] **Step 4: 运行验证通过**

Run: `cargo make ui-test-one AgentsPanel`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/desktop/frontend/src/components/management/AgentsPanel.tsx crates/desktop/frontend/src/components/management/__tests__/AgentsPanel.test.tsx
git commit -m "feat(ui): integrate agent editing into agents panel"
```

---

### Task 8: 收尾 — 文档、看板与全量校验

**Files:**
- Modify: `openspec/changes/agent-management/tasks.md`（勾选完成项）
- Modify: `docs/tasks/items/agent-management.md`（`status: 待验收` + `verified: <最终 commit sha>`）
- 归档：`cargo make change-archive agent-management`、`cargo make board-archive`

- [ ] **Step 1: 跑全量相关验证**

Run: `cargo make rust-test` → `cargo make ui-test` → `cargo make ui-typecheck` → `cargo make ui-lint` → `cargo make rust-clippy` → `cargo make docs-check`
Expected: 全部 PASS。

- [ ] **Step 2: 更新文档与看板，归档 change**

`cargo make flow-check`、`cargo make board-check` 通过后，执行归档命令；提交：

```bash
git add docs/tasks openspec docs/design
git commit -m "docs: archive agent management change"
```

- [ ] **Step 3: 报告最终状态**

告知用户：本地 commit 已就绪、当前分支与待推送 commit 数，由用户自行 `git push`。
