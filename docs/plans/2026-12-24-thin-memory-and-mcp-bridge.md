# 薄文件记忆 + 可插拔外部记忆（MCP 桥）实现计划

> 设计文档：`docs/design/2026-12-24-thin-memory-and-mcp-bridge-design.md`
> PRD：`docs/prd/thin-memory-and-mcp-bridge.md` · Change：`openspec/changes/thin-memory-and-mcp-bridge/` · 看板卡：`docs/tasks/items/thin-memory-and-mcp-bridge.md`
> 分支：当前工作分支；**只做本地 commit，禁止 `git push`**。

## Goal

把内置记忆从「SQLite + FTS5 + embedding 向量检索 + 种子 + 650 行管理页」换成**薄文件记忆**
（工作区 Markdown，每轮整篇注入，`remember` 追加），并加一个**通用 MCP 桥 provider**：
配置已连接的 MCP 记忆服务器与工具/参数映射，召回与写入都经它转发。任何外部记忆系统
（mem0、Letta、basic-memory…）只需提供 MCP server，不写厂商代码。

## Architecture

最终形态（每块归属，\|表示并行无依赖）：

```
core:  tool_names::REMEMBER；db 删 memories/persona_memories DDL 与仓储；repository::legacy_memory_contents
  ↓
agent-engine: tools/remember.rs（MemoryWriter trait 注入）+ ToolRegistry::set_memory_writer + bind_entry
features: memory/{config,provider,file,mcp,service}.rs —— MemoryService(tools, config_dir, resolver)
  ↓
api: AppConfig.memory；AppState.memory: MemoryService；StateMemoryWriter；prompt load_memory_prompt(10s 超时)
     api/memory.rs（配置/文件 RPC 逻辑 + 旧数据一次性导出）
  ↓
protocol/server: MEMORY_GET_CONFIG/UPDATE_CONFIG/READ_FILE/WRITE_FILE；删除旧 memory.* 与 persona 记忆关联
  ↓
desktop/frontend: MemoryManagerPage 重写（provider 配置 + 文件编辑）；PersonaManagerPage 删记忆关联
```

被删除：`features/memory/{seeds,vector_index}.rs` 与 `MemoryManager`；`llm/embedding.rs`；
`core/db/memory_repo.rs` 与 `MemoryRecord`；`memories`/`memories_fts`/`persona_memories` 建表语句；
`app state` 的 embedding 构造；旧 6 个 `memory.*` RPC；3 个 persona 记忆关联 RPC；
前端旧 CRUD/搜索 UI。旧库中已存在的 `memories` 表**不 DROP**，数据先导出到全局 `MEMORY.md`。

## Tech Stack

Rust（`agent-core` / `agent-engine` / `agent-features` / `agent-api` / `agent-server` / `agent-protocol`）
+ `async-trait`（features 新增正式依赖）+ `rig 0.46`（`Tool` trait）+ React 19 / TypeScript / Zustand / antd 6。
命令唯一入口：`cargo make <task>`（`rust-test-one`、`ui-test-one`、`rust-clippy`、`ci`、`docs-check`、
`flow-check`、`board-check`、`change-archive`、`board-archive`）。

## Global Constraints

- crate 分层：`agent-engine` 不依赖 `features`，`remember` 只能通过 trait 注入；`features` 可持有
  `Arc<tokio::sync::Mutex<ToolRegistry>>` 与 `Arc<dyn ToolResolver>`。
- 禁止 `unwrap`/`expect`（`clippy.toml`）；禁止按字节截断字符串（字符边界切片）；禁止 `as any`/`@ts-ignore`。
- 注释/文档简体中文，标识符/日志/错误 Display/工具描述英文；`cargo make docs-check` 必须通过。
- 每个任务严格 TDD：先写失败测试 → 跑出红 → 最小实现 → 跑绿 → 本地 commit。
- 配置结构化字段进 `AppConfig`（`config.save()`），零散键值进 `settings` 表。
- 旧数据导出幂等；表不存在不报错。
- 任务卡在开工时置 `status: 进行中`（已挂 `change:`），完成并验证后走 `待验收`/`已完成`/归档流程。
- PRD `status: approved` 仅在用户确认开始执行本计划后写入（即 Task 0 开工前需已获执行确认）。

## Review Focus

1. **召回注入方向**：`FileMemoryProvider::recall` 必须**保尾**（最新 4000 字符），`remember` 追加在末尾，
   旧数据导出按时间升序；三者方向一致。测试必须含中文截断不 panic。
2. **MCP 桥锁纪律**：`McpMemoryProvider` 查工具后释放 `ToolRegistry` 锁再 `resolver.resolve().await`，
   禁止持锁跨 await；参数映射只做名称/形状替换，响应 `render()` 文本透传，不解析 JSON。
3. **注入降级**：`load_memory_prompt` 每轮调用一次，10s 超时，任何 Err/超时 → `log::warn!` + `None`，
   不阻塞回合、不缓存。
4. **迁移幂等**：`legacy_memory_exported` setting 只写一次；无 `memories` 表时 `legacy_memory_contents` 返回空。
5. **旧链路彻底性**：最后 `rg "MemoryManager|EmbeddingService|link_memory_to_persona|MEMORIES_FTS|memory\.create_memory"` 无残留。
6. 每个 commit 都能独立编译、测试通过（切换期 `memory_service` 临时字段与旧 `memory` 并存，Task 8 收口）。

---

## Task 0：流程产物（PRD · OpenSpec change · 看板卡）

**Files**
- Create `docs/prd/thin-memory-and-mcp-bridge.md`
- Create `openspec/changes/thin-memory-and-mcp-bridge/proposal.md`
- Create `openspec/changes/thin-memory-and-mcp-bridge/specs/memory/spec.md`
- Create `openspec/changes/thin-memory-and-mcp-bridge/tasks.md`
- Create `docs/tasks/items/thin-memory-and-mcp-bridge.md`

**Interfaces**
- Consumes: 设计文档 `docs/design/2026-12-24-thin-memory-and-mcp-bridge-design.md`；用户执行确认。
- Produces: PRD frontmatter `status: approved` + `date: 2026-12-24`；proposal frontmatter 仅 `grade: standard`；
  spec 描述目标/行为/非目标；tasks.md 与下文 Task 1–10 一一对应；卡面：
  ```md
  ---
  type: task
  status: 待办
  req: "[[prd/thin-memory-and-mcp-bridge]]"
  id: thin-memory-and-mcp-bridge#1
  change: thin-memory-and-mcp-bridge
  ---
  # 薄文件记忆 + MCP 桥切换
  ```

**Steps**
- [ ] 写 PRD：概述/目标/非目标/验收（引用设计文档与最终测试命令）。
- [ ] 写 `proposal.md`（`grade: standard`，问题/变更/非目标/影响/测试）、`specs/memory/spec.md`
  （`MemoryProvider` 两方法、file/mcp provider 行为、RPC 表、注入语义、迁移）、`tasks.md`（Task 1–10 清单，逐项 `- [ ]`）。
- [ ] 写看板卡（如上）。
- [ ] 验证：`cargo make flow-check` 与 `cargo make board-check` 通过（此时卡 `待办` 也必须满足字段校验）。
- [ ] 提交（不得 push）。

```bash
git add docs/prd/thin-memory-and-mcp-bridge.md openspec/changes/thin-memory-and-mcp-bridge docs/tasks/items/thin-memory-and-mcp-bridge.md
git commit -m "docs: 建立薄记忆与 MCP 桥的 PRD、change 与看板卡"
```

## Task 1：`MemoryConfig` 配置类型与校验

**Files**
- Modify `crates/features/Cargo.toml`（`async-trait = "0.1"` 从 `[dev-dependencies]` 移到 `[dependencies]`）
- Create `crates/features/src/memory/config.rs`
- Modify `crates/features/src/memory/mod.rs`（仅加 `pub mod config;`；旧代码保留到 Task 8）

**Interfaces**
- Consumes: `agent_core::error::{AppError, Result}`（`InvalidInput(String)`）。
- Produces（`crates/features/src/memory/config.rs`，全部 `Serialize/Deserialize/PartialEq`）：
  - `pub enum MemoryProviderKind { File, Mcp }`（`#[serde(rename_all = "snake_case")]`，默认 `File`）
  - `pub struct MemoryConfig { pub provider: MemoryProviderKind, pub mcp: Option<McpMemoryConfig> }`（默认 `File/None`）
  - `pub struct McpMemoryConfig { pub server: String, pub recall: McpRecallConfig, pub remember: McpRememberConfig }`
  - `pub struct McpRecallConfig { pub tool: String, pub query_arg: String, pub limit_arg: Option<String>, pub extra_args: BTreeMap<String, serde_json::Value> }`
  - `pub struct McpRememberConfig { pub tool: String, pub content_arg: String, pub content_shape: ContentShape, pub extra_args: BTreeMap<String, serde_json::Value> }`
  - `pub enum ContentShape { Text, Messages }`（`snake_case`，默认 `Text`）
  - 所有结构体 `#[serde(default)]` + `Default`；`McpRecallConfig` 的 `query_arg` 默认 `"query"`，`McpRememberConfig` 的 `content_arg` 默认 `"content"`。
  - `impl McpMemoryConfig { pub fn recall_tool_name(&self) -> String; pub fn remember_tool_name(&self) -> String }`→ `format!("{}__{}", self.server, self.*.tool)`
  - `impl MemoryConfig { pub fn validate(&self) -> Result<()> }`：`File` → `Ok(())`；`Mcp` 时 `mcp Some` 且 `server`/`recall.tool`/`recall.query_arg`/`remember.tool`/`remember.content_arg` 全非空，否则 `Err(AppError::InvalidInput(...))`。

**Steps**
- [ ] 写失败测试（`config.rs` 内 `#[cfg(test)]`）：
  `default_memory_config_is_file`、`memory_config_round_trips_json`、
  `validate_rejects_mcp_without_config`、`validate_rejects_empty_mcp_field`、
  `validate_accepts_minimal_mcp_config`。
- [ ] 运行 `cargo make rust-test-one memory::config` → 编译失败/测试失败。
- [ ] 实现上述类型、默认值与 `validate`。
- [ ] 运行 `cargo make rust-test-one memory::config` → 全绿。
- [ ] 提交：`git commit -m "feat(memory): 新增 MemoryConfig 与 MCP 映射配置校验"`

## Task 2：`MemoryProvider` trait 与 `FileMemoryProvider`

**Files**
- Create `crates/features/src/memory/provider.rs`
- Create `crates/features/src/memory/file.rs`
- Modify `crates/features/src/memory/mod.rs`（加 `mod file; mod provider;` 与 `pub use file::*; pub use provider::MemoryProvider;`）

**Interfaces**
- Consumes: `agent_core::error::Result`；`async_trait::async_trait`；`tempfile`（dev）。
- Produces（`provider.rs`）：
  ```rust
  #[async_trait]
  pub trait MemoryProvider: Send + Sync {
      async fn recall(&self, query: &str, limit: usize, workspace: Option<&Path>) -> Result<Option<String>>;
      async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;
  }
  ```
- Produces（`file.rs`）：
  - `pub const FILE_MEMORY_MAX_CHARS: usize = 4000;`、`pub const MEMORY_DIR: &str = "memory";`、`pub const MEMORY_FILE_NAME: &str = "MEMORY.md";`
  - `pub fn memory_file_path(base: &Path) -> PathBuf`（`base.join(MEMORY_DIR).join(MEMORY_FILE_NAME)`）
  - `pub struct FileMemoryProvider { global_config_dir: PathBuf }`，`pub fn new(global_config_dir: PathBuf) -> Self`，
    `pub fn global_path(&self) -> PathBuf`，`pub fn project_path(&self, workspace: &Path) -> PathBuf`
  - `pub fn read_memory_file(path: &Path) -> Result<String>`（NotFound → 空串）
  - `pub fn write_memory_file(path: &Path, content: &str) -> Result<()>`（建父目录后写）
  - `pub fn append_memory_entry(path: &Path, content: &str) -> Result<()>`：逐行 trim；首行 `- {line}`，续行 `  {line}`；
    原文件非空且不以 `\n` 结尾先补 `\n`；末尾补 `\n`；建父目录。
  - `fn tail_chars(s: &str, max_chars: usize) -> &str`：按 `char_indices().rev().nth(max_chars-1)` 取字符边界，短串原样返回。
  - `impl MemoryProvider for FileMemoryProvider`：
    - `recall`：读全局 +（有 workspace 时）项目文件，各自 trim 非空则收集，`join("\n\n")`；空 → `Ok(None)`；
      否则 `Ok(Some(tail_chars(&combined, FILE_MEMORY_MAX_CHARS).to_string()))`。忽略 `query`/`limit`。
    - `remember`：`workspace Some(w)` → 写项目文件；`None` → 写全局文件；`append_memory_entry`。

**Steps**
- [ ] 写失败测试（`file.rs` 内，`tempfile::tempdir()`）：
  `recall_reads_global_then_project`、`recall_returns_none_when_empty`、
  `recall_keeps_newest_chars_on_overflow`（中文，断言旧头部被裁、尾部保留、不 panic）、
  `remember_appends_list_item_and_creates_dirs`、`remember_without_workspace_writes_global`、
  `remember_indents_multiline_content`、`read_missing_file_is_empty`。
- [ ] 运行 `cargo make rust-test-one memory::file` → 失败。
- [ ] 实现 `provider.rs` 与 `file.rs`。
- [ ] 运行 `cargo make rust-test-one memory::file` → 全绿。
- [ ] 提交：`git commit -m "feat(memory): 新增 MemoryProvider 与文件记忆实现"`

## Task 3：`McpMemoryProvider`（通用 MCP 桥）

**Files**
- Create `crates/features/src/memory/mcp.rs`
- Modify `crates/features/src/memory/mod.rs`（加 `mod mcp; pub use mcp::McpMemoryProvider;`）

**Interfaces**
- Consumes: `agent_engine::tools::registry::{ToolRegistry, ToolResolver}`、`agent_engine::tools::convert::ToolEntry`、
  `tokio::sync::Mutex`、`serde_json::{json, Value}`；`ToolRegistry::get(&str) -> Result<ToolEntry>`（`aliases.rs:52`）、
  `ToolEntry.tool.run(Value).await -> Result<_, _>` 后 `.render() -> String`（`dispatch.rs:166-172`）。
- Produces：
  - `pub struct McpMemoryProvider { tools: Arc<Mutex<ToolRegistry>>, resolver: Option<Arc<dyn ToolResolver>>, config: McpMemoryConfig }`
  - `pub fn new(tools: Arc<Mutex<ToolRegistry>>, resolver: Option<Arc<dyn ToolResolver>>, config: McpMemoryConfig) -> Self`
  - `pub fn build_recall_args(cfg: &McpRecallConfig, query: &str, limit: usize) -> Value`：
    `Value::Object` ← 先插 `extra_args`，再插 `query_arg: query`，`limit_arg Some` 时插 `limit_arg: limit`（后者覆盖前者）。
  - `pub fn build_remember_args(cfg: &McpRememberConfig, content: &str) -> Value`：
    先插 `extra_args`；`Text` → `content_arg: content`；`Messages` → `content_arg: [{"role":"user","content":content}]`。
  - 私有 `async fn resolve_entry(&self, full_name: &str) -> Result<ToolEntry>`：
    `{ let guard = self.tools.lock().await; guard.get(full_name) }`；失败且 `resolver Some` → 放锁后
    `resolver.resolve(full_name).await`；为 true 再锁查一次；最终失败 `Err(AppError::Tool(...))`。
  - `impl MemoryProvider for McpMemoryProvider`：
    - `recall`：`resolve_entry(&config.recall_tool_name())` → `entry.tool.run(build_recall_args(...)).await` → `render()`；
      trim 空 → `Ok(None)`；否则 `Ok(Some(text))`（不解析 JSON）。
    - `remember`：同理用 `remember_tool_name` 与 `build_remember_args`，成功 `Ok(())`。
    - 不使用 `execute_*` 审批路径（显式配置即授权）。

**Steps**
- [ ] 写失败测试（`mcp.rs` 内）：
  `recall_args_merges_extra_and_overrides_query`、`recall_args_omits_limit_when_unset`、
  `remember_args_text_shape`、`remember_args_messages_shape`、`remember_extra_args_merged`、
  `recall_errors_when_tool_missing`（`ToolRegistry::new()` + server `"mem"` + 缺失工具 → `Err`）。
- [ ] 运行 `cargo make rust-test-one memory::mcp` → 失败。
- [ ] 实现 `mcp.rs`（注释中文，遵守锁纪律：任何 `.await` 前释放 `tools` 锁）。
- [ ] 运行 `cargo make rust-test-one memory::mcp` → 全绿。
- [ ] 提交：`git commit -m "feat(memory): 新增通用 MCP 记忆桥 provider"`

## Task 4：`MemoryService` 与 `wrap_context_prompt`

**Files**
- Create `crates/features/src/memory/service.rs`
- Modify `crates/features/src/memory/mod.rs`（加 `mod service; pub use service::MemoryService;` 与 `wrap_context_prompt`；旧代码仍保留）

**Interfaces**
- Consumes: `MemoryProvider`、`FileMemoryProvider`、`McpMemoryProvider`、`MemoryConfig`。
- Produces：
  - `#[derive(Clone)] pub struct MemoryService { tools: Arc<Mutex<ToolRegistry>>, resolver: Option<Arc<dyn ToolResolver>>, global_config_dir: PathBuf }`
  - `pub fn new(tools: Arc<Mutex<ToolRegistry>>, global_config_dir: PathBuf, resolver: Option<Arc<dyn ToolResolver>>) -> Self`
  - `pub fn global_config_dir(&self) -> &Path`
  - `pub fn provider(&self, cfg: &MemoryConfig) -> Result<Box<dyn MemoryProvider>>`：`File` → `FileMemoryProvider::new(self.global_config_dir.clone())`；
    `Mcp` → `cfg.mcp` 缺失 `Err(AppError::InvalidInput("mcp memory config missing"))`，否则 `McpMemoryProvider::new(...)`（`cfg.validate()` 可并做）。
  - `pub async fn recall(&self, cfg: &MemoryConfig, query: &str, limit: usize, workspace: Option<&Path>) -> Result<Option<String>>`
  - `pub async fn remember(&self, cfg: &MemoryConfig, content: &str, workspace: Option<&Path>) -> Result<()>`
  - `mod.rs`：`pub fn wrap_context_prompt(text: &str) -> String` → `format!("<remembered_context>\n{text}\n</remembered_context>")`

**Steps**
- [ ] 写失败测试：
  - `service.rs`：`file_provider_recall_reads_project_file`（临时配置目录 + 临时工作区写 `memory/MEMORY.md` 后 `MemoryService::recall` 返回内容）、
    `mcp_provider_without_config_errors`、`file_config_remember_writes_project_file`。
  - `mod.rs` 测试：`wrap_context_prompt_wraps_text`。
- [ ] 运行 `cargo make rust-test-one memory::` → 失败。
- [ ] 实现 `service.rs` 与 `mod.rs` 新增段。
- [ ] 运行 `cargo make rust-test-one memory::` → 全绿。
- [ ] 提交：`git commit -m "feat(memory): 新增 MemoryService 与上下文标签包装"`

## Task 5：`remember` 工具（agent-engine）

**Files**
- Modify `crates/core/src/tool_names.rs`（加 `pub const REMEMBER: &str = "remember";`，中文 `///` 注释）
- Create `crates/agent/src/tools/remember.rs`
- Modify `crates/agent/src/tools/mod.rs`（加 `pub mod remember;`）
- Modify `crates/agent/src/tools/registry/mod.rs`（字段 + setter + 注册）
- Modify `crates/agent/src/tools/registry/runtime.rs`（`bind_entry` 分支）

**Interfaces**
- Consumes: `rig::tool::{Tool, ToolContext, ToolExecutionError}`、`rig::completion::ToolAnnotations`、`schemars::JsonSchema`、
  `agent_core::{error::Result, tool_names}`、`agent_core::error::AppError`。
- Produces：
  ```rust
  #[derive(Clone, Debug, Deserialize, JsonSchema)]
  #[serde(deny_unknown_fields)]
  pub struct RememberArgs { pub content: String }

  #[async_trait::async_trait]
  pub trait MemoryWriter: Send + Sync {
      async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;
  }

  #[derive(Clone, Default)]
  pub struct Remember {
      pub writer: Option<Arc<dyn MemoryWriter>>,
      pub workspace_root: Option<PathBuf>,
  }
  impl Remember { pub fn unbound() -> Self }
  ```
  `impl Tool for Remember`：`const NAME = tool_names::REMEMBER`；`type Args = RememberArgs`；`type Output = String`；
  `type Error = ToolExecutionError`；`description` 英文（如 `"Append a durable memory entry for future sessions"`）；
  `parameters()` 用 `rig::__core::tool::args_schema::<RememberArgs>()`；`annotations` 非只读、非破坏、非开放世界；
  `call(&self, _context: &mut ToolContext, args: RememberArgs)`：无 writer → `Err(ToolExecutionError::new("memory service is not ready"))`（按实际构造器 API）；
  否则 `writer.remember(&args.content, self.workspace_root.as_deref()).await`，成功返回确认文本，失败转 `ToolExecutionError`。
- `ToolRegistry`：`memory_writer: Option<Arc<dyn crate::tools::remember::MemoryWriter>>`；
  `pub fn set_memory_writer(&mut self, writer: Arc<dyn crate::tools::remember::MemoryWriter>)`；
  `ToolRegistry::new()` 注册 `tool_names::REMEMBER` → `into_dynamic(crate::tools::remember::Remember::unbound())`（`enabled: true`）；
  `bind_entry` 增加：
  ```rust
  tool_names::REMEMBER => into_dynamic(crate::tools::remember::Remember {
      writer: self.memory_writer.clone(),
      workspace_root: base.map(Path::to_path_buf),
  }),
  ```

**Steps**
- [ ] 写失败测试（`remember.rs`）：`unbound_writer_errors`、`writer_receives_content_and_workspace`（测试用 RecordingWriter）。
- [ ] 运行 `cargo make rust-test-one tools::remember` → 失败。
- [ ] 实现上述改动。
- [ ] 运行 `cargo make rust-test-one tools::remember` 与 `cargo make rust-test-one tools::registry` → 全绿。
- [ ] 提交：`git commit -m "feat(agent): 新增 remember 工具与 MemoryWriter 注入"`

## Task 6：api 新链路接入（配置 · 状态 · 注入 · 旧数据导出）

**Files**
- Modify `crates/api/src/config.rs`（`AppConfig` 加 `#[serde(default)] pub memory: agent_features::memory::MemoryConfig`，`Default` 补 `MemoryConfig::default()`）
- Modify `crates/core/src/db/repository.rs`（`legacy_memory_contents` + `#[cfg(any(test, feature = "test-util"))] insert_legacy_memory_for_test`）
- Modify `crates/api/src/memory.rs`（新增 `StateMemoryWriter`、`export_legacy_memories`；旧 CRUD 函数保留到 Task 8）
- Modify `crates/api/src/state.rs`（新字段 `memory_service`、构造、`set_memory_writer`；旧 `memory` 保留到 Task 8）
- Modify `crates/api/src/session/prompt.rs`（`load_memory_prompt` 签名 + 超时 + 调用点）
- Modify `crates/api/src/bootstrap.rs`（替换 `seed_defaults` 为导出）

**Interfaces**
- Consumes: `MemoryService`、`MemoryConfig`、`MemoryWriter`、`Db::get_setting/set_setting`（`session_repo.rs:455-461`）、
  `Database::open_at`/`new_test`、`agent_features::memory::{append_memory_entry, memory_file_path, wrap_context_prompt}`。
- Produces：
  - `Database::legacy_memory_contents(&self) -> Result<Vec<String>>`：先查 `sqlite_master` 是否有 `memories` 表，
    无 → `Ok(vec![])`；有 → `SELECT content FROM memories ORDER BY created_at ASC, id ASC`。
  - `#[cfg(any(test, feature = "test-util"))] pub fn insert_legacy_memory_for_test(&self, content: &str) -> Result<()>`：
    `CREATE TABLE IF NOT EXISTS memories (id TEXT PRIMARY KEY, content TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT '')`
    后插一行（`id` 用 `uuid::Uuid::new_v4()` 或时间计数；若 core 无 uuid 依赖则用内容哈希/时间戳字符串）。
  - `crates/api/src/memory.rs`：
    - `pub struct StateMemoryWriter { pub config: Arc<Mutex<AppConfig>>, pub memory: MemoryService }` + `impl MemoryWriter`
      （锁 config 取 `memory` clone → `self.memory.remember(&cfg, content, workspace).await`）。
    - `pub async fn export_legacy_memories(db: &Database, global_config_dir: &Path) -> Result<bool>`：
      `db.get_setting("legacy_memory_exported")? == Some("1")` → `Ok(false)`；
      `contents = db.legacy_memory_contents()?`；非空则对每条 `append_memory_entry(&memory_file_path(global_config_dir), content)?`；
      写 `set_setting("legacy_memory_exported", "1")?`；返回 `Ok(!contents.is_empty())`。
  - `prompt.rs`：
    - `const MEMORY_RECALL_TIMEOUT_SECS: u64 = 10;`（放 `crates/api/src/memory.rs`，`pub(crate)`）。
    - `pub(crate) async fn load_memory_prompt(state: &AppState, content: &str, workspace: Option<&Path>) -> Option<String>`：
      `let cfg = state.config.lock().await.memory.clone();`
      `match tokio::time::timeout(Duration::from_secs(MEMORY_RECALL_TIMEOUT_SECS), state.memory_service.recall(&cfg, content, MEMORY_PROMPT_LIMIT as usize, workspace)).await {`
      `Ok(Ok(Some(text))) => Some(wrap_context_prompt(&text))`、`Ok(Ok(None)) => None`、
      `Ok(Err(error)) => { log::warn!("memory recall failed: {error}"); None }`、
      `Err(_) => { log::warn!("memory recall timed out"); None } }`。
    - 调用点 `prompt.rs:206` 改 `load_memory_prompt(state, content, workspace.as_deref()).await`。
  - `state.rs`：在 `tool_resolver` 构造后 `let memory_service = MemoryService::new(tools.clone(), paths.config_dir.clone(), Some(tool_resolver.clone()));`
    （按实际变量名）；`AppState` 加 `pub memory_service: MemoryService` 并初始化；`config` 包成 `Arc<Mutex<_>>` 之后：
    `tools.lock().await.set_memory_writer(Arc::new(StateMemoryWriter { config: config.clone(), memory: memory_service.clone() }));`
    同步 `state.rs` 测试里手工 `AppState { ... }` 构造处补字段（约 1116 行附近）。
  - `bootstrap.rs:17` 替换为：
    ```rust
    if let Err(e) = crate::memory::export_legacy_memories(&state.db, state.memory_service.global_config_dir()).await {
        log::warn!("legacy memory export failed: {e}");
    }
    ```
    （若 `state.db` 不是 `&Database` 可解引用，按实际类型取引用。）

**Steps**
- [ ] 写失败测试：
  - `crates/api/src/config.rs`：`memory_config_defaults_to_file_when_absent`（从缺 `memory` 字段的 JSON 反序列化）。
  - `crates/core/src/db/repository.rs`：`legacy_memory_contents_returns_empty_without_table`、
    `legacy_memory_contents_reads_rows_in_ascending_order`（用 `insert_legacy_memory_for_test`）。
  - `crates/api/src/memory.rs`：`export_legacy_memories_is_idempotent`（`Database::new_test()` + 临时目录：
    插入一条 → 首次 `Ok(true)` 且全局文件含条目 → 再次 `Ok(false)` 且文件不重复 → setting 为 `"1"`）。
- [ ] 运行 `cargo make rust-test-one legacy_memory`（或 `memory::config`）→ 失败。
- [ ] 实现上述全部改动。
- [ ] 运行 `cargo make rust-test-one legacy_memory`、`cargo make rust-test-one memory_config`、`cargo make rust-check` → 全绿/通过。
- [ ] 提交：`git commit -m "feat(api): 接入薄记忆服务、注入超时与旧记忆导出"`

## Task 7：新 `memory.*` RPC（protocol · server · api · 协议测试）

**Files**
- Modify `crates/protocol/src/methods.rs`（新增 4 常量；旧常量保留到 Task 8）
- Modify `crates/api/src/memory.rs`（新增 4 个业务函数 + 视图/枚举类型）
- Modify `crates/server/src/methods/memory.rs`（新增 4 个 handler；旧 handler 保留到 Task 8）
- Modify `crates/server/src/dispatch.rs`（新增 4 个分支）
- Modify `crates/server/tests/domain_content.rs`（新增 memory 新方法测试）

**Interfaces**
- Consumes: `MemoryConfig`、`MemoryService`、`AppConfig::save()`、`MemoryService::global_config_dir()`、`memory_file_path`、`read_memory_file`、`write_memory_file`。
- Produces：
  - protocol：`MEMORY_GET_CONFIG = "memory.get_memory_config"`、`MEMORY_UPDATE_CONFIG = "memory.update_memory_config"`、
    `MEMORY_READ_FILE = "memory.read_memory_file"`、`MEMORY_WRITE_FILE = "memory.write_memory_file"`。
  - api：
    ```rust
    #[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "snake_case")]
    pub enum MemoryFileScope { Project, Global }

    #[derive(Clone, Debug, Serialize)]
    pub struct MemoryFilesView {
        pub global_path: String,
        pub global_content: String,
        pub project_path: Option<String>,
        pub project_content: Option<String>,
    }

    pub async fn get_memory_config(state: &AppState) -> MemoryConfig;
    pub async fn update_memory_config(state: &AppState, config: MemoryConfig) -> Result<MemoryConfig>;
    // validate → 替换 guard.memory → guard.save()；save 失败回滚旧值并返回 Err
    pub fn resolve_memory_workspace(state: &AppState, workspace: Option<String>) -> Option<PathBuf>;
    // workspace 参数为存在目录 → 它；否则 state.db.get_setting("default_workspace") 存在目录 → 它；否则 None
    pub async fn read_memory_files(state: &AppState, workspace: Option<String>) -> Result<MemoryFilesView>;
    pub async fn write_memory_file(state: &AppState, scope: MemoryFileScope, workspace: Option<String>, content: String) -> Result<String>;
    // Global → memory_file_path(state.memory_service.global_config_dir())；Project → 需 resolve 出 workspace，无则 Err(InvalidInput)
    ```
  - server handlers（`crates/server/src/methods/memory.rs`）：
    - `get_memory_config(state, _params)` → `serde_json::to_value`；
    - `update_memory_config(state, params)`：`params.get("config").cloned().and_then(|v| serde_json::from_value::<MemoryConfig>(v).ok()).ok_or_else(|| invalid_params("config"))?`；
      调 api，`AppError::InvalidInput(_)` 映射为 `invalid_params("config")`（或 `RpcError::new(codes::INVALID_PARAMS, err.to_string())`），其余 `internal`；
    - `read_memory_file(state, params)`：`optional_str(params, "workspace")?` → api → `to_value`；
    - `write_memory_file(state, params)`：`required_str(params, "scope")?` 用 `serde_json::from_value::<MemoryFileScope>(Value::String(scope))` 校验，非法 `invalid_params("scope")`；
      `optional_str(params, "workspace")?`、`required_str(params, "content")?` → api → `json!({ "path": path })`。
  - dispatch：`methods::MEMORY_GET_CONFIG => memory_methods::get_memory_config(...)` 等 4 条。
  - `domain_content.rs` 新测试：`memory_config_round_trips`（get 默认 `file`；update 合法 MCP 配置后 get 返回一致）、
    `update_memory_config_rejects_incomplete_mcp`（`-32602`）、`memory_file_write_and_read_round_trip`（写 global → 读回内容与路径）、
    `write_memory_file_rejects_unknown_scope`（`-32602`）。

**Steps**
- [ ] 写失败测试（`crates/server/tests/domain_content.rs` 追加/替换 memory 段；参考同文件现有 dispatch 测试写法）。
- [ ] 运行 `cargo make rust-test-one memory_config_round_trips`（server 集成测试若 `rust-test-one` 不覆盖，用 `cargo make server-test`）→ 失败。
- [ ] 实现 protocol 常量、api 函数、server handlers、dispatch 分支。
- [ ] 运行对应测试 → 全绿；`cargo make rust-check`。
- [ ] 提交：`git commit -m "feat(memory): 新增记忆配置与文件读写 RPC"`

## Task 8：删除旧记忆链路、embedding 与 persona 记忆关联

**Files**
- Delete `crates/features/src/memory/seeds.rs`、`crates/features/src/memory/vector_index.rs`
- Modify `crates/features/src/memory/mod.rs`（删 `MemoryManager`/`MemoryInfo`/`CreateMemoryParams`/`UpdateMemoryParams`/`seed_defaults`/旧测试；保留新模块 + `wrap_context_prompt`）
- Delete `crates/llm/src/embedding.rs`；Modify `crates/llm/src/lib.rs`（去 `pub mod embedding`）
- Delete `crates/core/src/db/memory_repo.rs`；Modify `crates/core/src/db/mod.rs`（去 `pub mod memory_repo`）
- Modify `crates/core/src/db/models.rs`（删 `MemoryRecord`）
- Modify `crates/core/src/db/repository.rs`（删 `memories`、索引、`persona_memories`、`memories_fts` 与触发器、v5 FTS 迁移；**保留** `legacy_memory_contents` 与测试辅助）
- Modify `crates/core/src/db/persona_repo.rs`（删 `link_memory_to_persona`/`unlink_memory_from_persona`/`get_persona_memory_ids` 与测试）
- Modify `crates/features/src/persona/mod.rs`（删 `link_memory`/`unlink_memory`/`get_linked_memory_ids` 与测试）
- Modify `crates/api/src/persona.rs`（删 3 个记忆关联函数与 `MemoryInfo` import）
- Modify `crates/api/src/memory.rs`（删旧 CRUD 函数；模块文档改为薄记忆说明）
- Modify `crates/server/src/methods/persona.rs`（删 `link_memory_to_persona`/`unlink_memory_from_persona`/`get_persona_memories`）
- Modify `crates/server/src/methods/memory.rs`（删旧 6 个 handler 与 `struct_param`/旧类型 import）
- Modify `crates/server/src/dispatch.rs`（删旧 6 个 memory 分支 + 3 个 persona 记忆分支）
- Modify `crates/protocol/src/methods.rs`（删 6 个旧 `MEMORY_*` + 3 个 `PERSONA_*_MEMORY`）
- Modify `crates/server/tests/domain_content.rs`（删旧 memory CRUD 与 persona 记忆关联测试）
- Modify `crates/api/src/state.rs`（`memory_service` 改名 `memory`；删 `build_embedding_service`/`embedding_api_key`/embedding 构造与测试、`EmbeddingService` import）
- Modify `crates/api/src/config.rs`（删 `embedding_model_id` 字段及相关测试/迁移；`rg embedding crates/api/src/config.rs` 清空）
- Modify `crates/api/src/session/prompt.rs`（引用改名 `state.memory`）
- Modify `crates/api/src/bootstrap.rs`、`crates/api/src/memory.rs`（引用改名 `state.memory`）
- Modify `docs/agents/architecture.md`（记忆系统一节 143-161 行、表格 81/96/113 行改为薄记忆 + MCP 桥描述）、`docs/agents/business.md:13`

**Interfaces**
- Consumes: Task 6/7 已接入的新链路；`legacy_memory_contents` 在删 DDL 后仍能处理无表库。
- Produces: 全仓库无旧记忆符号残留。

**Steps**
- [ ] 先删实现并同步引用（按上列文件顺序），再 `cargo make rust-check` 修到编译通过（期间可能涉及 `crates/api/src/state.rs` 测试构造与 `crates/llm/Cargo.toml` 未用依赖保持不动）。
- [ ] 验证残留：`rg -n "MemoryManager|MemoryInfo|CreateMemoryParams|UpdateMemoryParams|EmbeddingService|embedding_model_id|link_memory_to_persona|get_persona_memories|memories_fts|persona_memories|MEMORY_CREATE|PERSONA_LINK_MEMORY" crates docs/agents --glob "*.rs" --glob "*.md"` 仅允许命中：`repository.rs` 测试辅助/历史注释（若命中业务代码则继续删）。
- [ ] 运行 `cargo make rust-test` 与 `cargo make rust-clippy` → 全绿/无告警。
- [ ] 提交：`git commit -m "refactor: 移除 SQLite 记忆、embedding 与 persona 记忆关联"`

## Task 9：前端重写（类型 · API · store · 页面）

**Files**
- Modify `crates/desktop/frontend/src/types/index.ts`（删 `MemoryInfo`/`CreateMemoryParams`/`UpdateMemoryParams`；加下方类型）
- Modify `crates/desktop/frontend/src/api/management.ts`（删旧 6 个 memory 函数 + 3 个 persona 记忆函数；加 4 个新函数）
- Rewrite `crates/desktop/frontend/src/store/memorySlice.ts`
- Rewrite `crates/desktop/frontend/src/components/management/MemoryManagerPage.tsx`
- Modify `crates/desktop/frontend/src/components/management/PersonaManagerPage.tsx`（删 `LinkMemoryDialog` 与相关状态/按钮/import，约 271-432、594 行）
- Modify/Create 测试：`components/management/__tests__/PersonaManagerPage.test.tsx`（删记忆关联断言）、新 `components/management/__tests__/MemoryManagerPage.test.tsx`

**Interfaces**
- Consumes: `listMcpConnections()`（`management.ts:188`，返回连接列表，字段按现有类型取 `name`）、`rpc` 帮助函数。
- Produces（`types/index.ts`）：
  ```ts
  export type MemoryProviderKind = 'file' | 'mcp';
  export type MemoryContentShape = 'text' | 'messages';
  export interface McpRecallConfig { tool: string; query_arg: string; limit_arg: string | null; extra_args: Record<string, unknown>; }
  export interface McpRememberConfig { tool: string; content_arg: string; content_shape: MemoryContentShape; extra_args: Record<string, unknown>; }
  export interface McpMemoryConfig { server: string; recall: McpRecallConfig; remember: McpRememberConfig; }
  export interface MemoryConfig { provider: MemoryProviderKind; mcp: McpMemoryConfig | null; }
  export interface MemoryFilesView { global_path: string; global_content: string; project_path: string | null; project_content: string | null; }
  ```
  `management.ts`：
  ```ts
  export async function getMemoryConfig(): Promise<MemoryConfig> { return rpc('memory.get_memory_config'); }
  export async function updateMemoryConfig(config: MemoryConfig): Promise<MemoryConfig> { return rpc('memory.update_memory_config', { config }); }
  export async function readMemoryFile(workspace?: string): Promise<MemoryFilesView> { return rpc('memory.read_memory_file', workspace ? { workspace } : {}); }
  export async function writeMemoryFile(scope: 'project' | 'global', content: string, workspace?: string): Promise<{ path: string }> {
    return rpc('memory.write_memory_file', { scope, content, ...(workspace ? { workspace } : {}) });
  }
  ```
  `memorySlice.ts`：`memoryConfig: MemoryConfig | null`、`memoryFiles: MemoryFilesView | null`、`memoryLoading`、`memorySaving`、`memoryError` +
  `fetchMemoryConfig()`、`saveMemoryConfig(config)`、`fetchMemoryFiles()`、`saveMemoryFile(scope, content)`（成功后刷新 `memoryFiles`）。
  `MemoryManagerPage.tsx`：两块卡片——① Provider 设置（`file`/`mcp` 单选；`mcp` 时 server 下拉 + 工具名/参数名输入 + `content_shape` 下拉 + `extra_args` JSON 文本框，保存前 `JSON.parse` 校验为对象）；② 记忆文件（全局 + 项目路径与 textarea，分别保存）。loading/error 用 antd `Spin`/`Alert`/`message`。严禁 `as any`。

**Steps**
- [ ] 写失败测试 `MemoryManagerPage.test.tsx`（mock `../../api/management`，贴合 `McpManagerPage.test.tsx` 写法）：
  渲染后调用 `getMemoryConfig`/`readMemoryFile`，展示全局文件内容；切到 `mcp` 并保存时 `updateMemoryConfig` 收到 `{ provider: 'mcp', mcp: {...} }`。
- [ ] 运行 `cargo make ui-test-one MemoryManagerPage` → 失败。
- [ ] 实现类型、management API、slice、页面与 `PersonaManagerPage` 清理。
- [ ] 运行 `cargo make ui-typecheck`、`cargo make ui-lint`、`cargo make ui-test` → 全绿。
- [ ] 提交：`git commit -m "feat(ui): 重写记忆管理页为 provider 配置与文件编辑"`

## Task 10：全量验证、归档与看板收口

**Files**
- Modify `openspec/changes/thin-memory-and-mcp-bridge/tasks.md`（逐项勾选）
- Modify `docs/tasks/items/thin-memory-and-mcp-bridge.md`（`status` 推进、`verified: <sha>`）
- Move（命令自动）`openspec/changes/thin-memory-and-mcp-bridge/` → `openspec/changes/archive/thin-memory-and-mcp-bridge/`；
  `docs/tasks/items/thin-memory-and-mcp-bridge.md` → `docs/tasks/archive/2026-12/thin-memory-and-mcp-bridge.md`

**Steps**
- [ ] `cargo make docs-check`（评论语言 + ipc-docs + prompt-literals + board-check + flow-check）通过。
- [ ] `cargo make ci`（fmt + clippy + tsc + eslint + vitest + workspace rust test + ui build）通过。
- [ ] `tasks.md` 全部勾选，提交实现验收提交，记下 `git rev-parse --short HEAD`。
- [ ] 看板推进：`status: 待验收` + `verified: <sha>` → `cargo make board-check` → 改 `status: 已完成` → `cargo make board-check`。
- [ ] `cargo make change-archive thin-memory-and-mcp-bridge` → `cargo make board-archive`。
- [ ] 最终提交：`git commit -m "chore: 归档薄记忆与 MCP 桥 change"`；`git status` 干净；报告未推送状态（本分支 ahead 数），不执行 `git push`。

---

## Self-Review

- **Spec 覆盖**：设计文档 §5.1–§5.9 每一项都落在 Task 1–9：
  file provider（Task 2）、MCP 桥（Task 3）、trait/service（Task 1/4/2）、`remember` 工具（Task 5）、
  AppConfig/注入/超时/导出（Task 6）、4 个新 RPC 与旧 RPC 删除（Task 7/8）、删除清单与 embedding/persona（Task 8）、前端（Task 9）、
  builder-check 三个问题（保尾、10s 超时每轮必调、PRD 批准时机）已写入设计文档与 Review Focus。
- **步骤扫描**：每个实现步骤都含文件路径、签名/字段、测试名与 cargo make 命令；无「类似地」跳跃。
- **类型一致性**：`MemoryProvider::{recall, remember}` 与 `MemoryService`、`MemoryWriter`、`StateMemoryWriter` 签名一致；
  `MemoryConfig` 的 serde 命名与 TS 类型一致；`MemoryFileScope` snake_case 与前端 `'project' | 'global'` 一致。
- **切换期绿色提交**：Task 1–5 只新增不破坏；Task 6 用临时 `memory_service` 字段与原 `memory` 并存；Task 7 只加新 RPC；
  Task 8 一次性收口改名与删除；Task 9 前端跟随。
- **比例**：10 个任务，每任务一个本地 commit；无任务范围外重构。

## 执行方式

- **Subagent-driven（推荐）**：每个 Task 派一个 fresh 子代理按本计划实现并本地提交，我在任务间审查与验收，最后统一跑全量门禁。
- **Native**：在当前会话按 Task 顺序逐项实现、每步跑测试与本地提交。

选择哪种方式？
