# 薄文件记忆 + 可插拔外部记忆（MCP 桥）设计

- 日期：2026-12-24
- 状态：待批准（用户已口头接受方案三：薄文件内置 + 通用 MCP 桥）
- 相关：`docs/plans/2026-12-24-thin-memory-and-mcp-bridge.md`

## 1. 意图与缘由

现在的内置记忆是一套完整的小系统：SQLite `memories` 表 + FTS5 索引 + 可选 Rig
embedding 与 `InMemoryVectorIndex` 余弦检索 + 17 条种子记忆 + 650 行前端管理页 +
persona↔memory 关联。维护面大、效果一般。

用户的判断（本次对话原话）：**内置记忆做薄，更多场景是使用外部记忆对接；内置这部分
实现基本功能就好，不要做得太厚重太繁琐**。外部开源记忆系统（mem0、Letta、
Cognee、Graphiti/Zep、basic-memory 等）各自承担存储、抽取、embedding、图谱等
"重"的部分，且几乎都提供 MCP server，因此本项目用一个可配置的 **MCP 桥**
把任意已连接的 MCP 记忆服务器包装成统一记忆源。

## 2. 目标 / 非目标 / 反目标

### 目标

- 内置 `file` provider：工作区 Markdown 文件，无数据库、无 embedding、无向量检索；
  每轮把记忆文件整篇注入上下文；提供 `remember` 工具追加条目。
- 定义极薄的 `MemoryProvider` 接口（`recall` / `remember`），配置选择 provider。
- `mcp` provider（MCP 桥）：指向任意已连接的 MCP 记忆服务器，按配置映射
  "召回工具 / 写入工具"及其参数；自动召回注入与 `remember` 工具都经它。
- 删除：SQLite `memories` 表读写、FTS5、`InMemoryVectorIndex`、`EmbeddingService`
  依赖、17 条种子、persona↔memory 关联、旧 `memory.*` CRUD RPC 与 650 行管理页。
- 旧 SQLite 记忆在首次启动时一次性导出为 Markdown，不丢用户数据。

### 非目标

- 不实现外部记忆服务器，不做内置 embedding / 向量库 / 关键词检索 / 自动抽取 /
  图谱 / 时间衰减 / 自动每轮 add 对话。
- 不写任何厂商原生适配器（mem0 REST、Letta、Zep…）。`MemoryProvider` 接口留着，
  以后需要时加一个实现即可。
- 不改造 MCP 客户端（`features/mcp`）；不自动拉起 MCP 进程。
- 不做按项目多文件管理、搜索、标签、分页等 UI。

### 反目标

- 内置记忆重新引入任何数据库表、embedding 调用或检索索引。
- 在桥里解析/适配各家 JSON 响应格式（只做参数名/参数形状映射，响应按纯文本透传）。
- 删除旧 `memories` 表数据（只停止读写，表保留作备份）。

## 3. 约束

- crate 分层：`features → agent-engine`（`features::memory` 可持有
  `Arc<Mutex<ToolRegistry>>`）；`agent-engine` 不能依赖 `features`，所以
  `remember` 工具通过 trait 注入，仿 `ProjectOverviewProvider`
  （`crates/agent/src/tools/registry/mod.rs:198`、`runtime.rs:187`）。
- MCP 工具注册名为 `{server}__{tool}`（`crates/features/src/mcp/manager.rs:476`）；
  程序化调用走 `ToolRegistry::get(name)?.tool.run(Value)` 后 `.render()`
  （同 `crates/agent/src/tools/registry/dispatch.rs:167-180` 的路径）。
- 结构化配置进 `AppConfig`（`crates/api/src/config.rs`，`config.save()`）；
  `settings` 表只放零散键值（如 `default_workspace`）。
- 禁止按字节截断，截断用 `agent_core::util::truncate_chars`。
- 注释/文档简体中文；`clippy.toml` 禁 `unwrap`/`expect`；提示词/工具描述保持英文。
- 仓库流程：流程产物由实现计划 Task 0 建立；PRD 在用户批准本计划（确认开始执行）
  时即视为书面批准，直接写 `status: approved`。PRD（`docs/prd/`，`status: approved`）+ OpenSpec change
  （`openspec/changes/thin-memory-and-mcp-bridge/`，`grade: standard`，含
  `proposal.md`、`specs/memory/spec.md`、`tasks.md`）+ 看板卡
  （`docs/tasks/items/thin-memory-and-mcp-bridge.md`）；验收跑
  `cargo make ci`、`cargo make docs-check`、`cargo make flow-check`、
  `cargo make board-check`。

## 4. 方案选择

讨论过三种外部接入方式：

1. 只走 MCP、应用不设记忆接口 —— 最省，但丢掉"每轮自动召回注入"和统一入口。
2. 统一接口 + 每厂商写原生适配器 —— 保留自动召回，但每家一份代码、语义映射不齐
   （mem0 的 add 是喂对话抽事实），偏厚。
3. **统一接口 + 一个通用 MCP 桥（选定）** —— `MemoryProvider` 只有
   `recall` / `remember`；内置 `file` 实现；外部只写一个 `mcp` 实现，指向任意
   已连接 MCP 记忆服务器并按配置映射工具名与参数；不写厂商代码；以后真需要
   mem0 原生再接一个实现。

## 5. 设计

### 5.1 内置文件记忆（provider = `file`，默认）

- 项目级文件：`<workspace>/memory/MEMORY.md`（与工作区既有的 `agents/`、`prompts/`
  目录约定一致，见 `crates/api/src/state.rs:143-155`）。
- 全局级文件：`<config_dir>/memory/MEMORY.md`（`paths.config_dir`）。
- `workspace` 来源沿用 `resolve_workspace()`（`crates/api/src/session/prompt.rs:513`）：
  会话所属项目 `projects.path` → 全局 `default_workspace` → 兜底目录。无工作区时
  只有全局文件。
- 文件格式：普通 Markdown，无 frontmatter；建议每条一行 `- ...`，允许多人手编辑。
- 召回：读全局 + 项目两个文件（项目在后，直接拼接）；trim 后为空 → `None`；否则
  **保留尾部**最新内容到 `FILE_MEMORY_MAX_CHARS = 4000` 字符（`file.rs` 内私有
  `tail_chars`，按字符边界切片，避免中文 panic）。之所以保尾不保头：`remember` 追加在
  文件末尾、旧数据导出按时间升序写，最新记忆在尾部；保头会让新记忆永远进不了注入窗口。
  忽略 `query` 与 `limit`（接口参数保留给其它 provider 用）。
- 写入：`remember(content)` 追加一个 Markdown 列表项（`- ` 前缀，续行缩进两个空格）
  到项目文件；无 workspace 时写全局文件。目录/文件不存在自动创建。
- 注入：召回文本包进
  `<remembered_context>\n{text}\n</remembered_context>`（沿用现有标签），由
  `load_memory_prompt` 产出，`assemble_fast_messages` 不变。
- 前端编辑文件：`read_memory_files` / `write_memory_file` 两个纯函数（同模块）供
  RPC 使用；读取不存在的文件返回空串，不报错。

### 5.2 接口与 `MemoryService`

`crates/features/src/memory/` 重排为：

```
memory/
├── mod.rs        MemoryService + wrap_context_prompt + 重导出
├── config.rs     MemoryConfig / McpMemoryConfig / 校验
├── provider.rs   MemoryProvider trait
├── file.rs       FileMemoryProvider + 文件读写 + 常量
└── mcp.rs        McpMemoryProvider + 参数构造纯函数
```

```rust
#[async_trait]
pub trait MemoryProvider: Send + Sync {
    async fn recall(
        &self,
        query: &str,
        limit: usize,
        workspace: Option<&Path>,
    ) -> Result<Option<String>>;
    async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;
}
```

- `FileMemoryProvider { global_config_dir: PathBuf }`
- `McpMemoryProvider { tools: Arc<Mutex<ToolRegistry>>, config: McpMemoryConfig }`
- `MemoryService { tools: Arc<Mutex<ToolRegistry>>, global_config_dir: PathBuf }`（`Clone`，
  取代 `AppState.memory` 原来的 `MemoryManager`）
  - `provider(&self, cfg: &MemoryConfig) -> Result<Box<dyn MemoryProvider>>`：
    `File => FileMemoryProvider`；`Mcp => cfg.mcp 缺失报 InvalidInput，否则
    McpMemoryProvider::new(tools.clone(), mcp.clone())`。
  - `recall(&self, cfg, query, limit, workspace) -> Result<Option<String>>`：
    委托 provider，返回**原始文本**（不包标签）。
  - `remember(&self, cfg, content, workspace) -> Result<()>`：委托 provider。
- `pub fn wrap_context_prompt(text: &str) -> String`：
  `<remembered_context>\n{text}\n</remembered_context>`。
- 配置每次调用从 `AppConfig.memory` 读取（不缓存），改配置立即生效。

### 5.3 MCP 桥（provider = `mcp`）

配置类型（`features::memory::config`，`AppConfig` 复用）：

```rust
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryProviderKind { #[default] File, Mcp }

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MemoryConfig {
    pub provider: MemoryProviderKind,
    pub mcp: Option<McpMemoryConfig>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpMemoryConfig {
    pub server: String,          // 等于 McpServerConfig.name
    pub recall: McpRecallConfig,
    pub remember: McpRememberConfig,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpRecallConfig {
    pub tool: String,                     // server 内工具名（不含前缀）
    pub query_arg: String,                // 默认 "query"
    pub limit_arg: Option<String>,        // 默认 None
    pub extra_args: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpRememberConfig {
    pub tool: String,
    pub content_arg: String,              // 默认 "content"
    pub content_shape: ContentShape,      // Text（默认）| Messages
    pub extra_args: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ContentShape { #[default] Text, Messages }
```

- 校验 `MemoryConfig::validate()`：`provider == Mcp` 时要求 `mcp` 存在，且
  `server`、`recall.tool`、`recall.query_arg`、`remember.tool`、`remember.content_arg`
  非空，否则 `InvalidInput`。
- 工具全名：`format!("{}__{}", config.server, config.recall.tool)`（`remember` 同理），
  通过 `ToolRegistry::get(&full_name)` 取 `ToolEntry`。查不到时按 MCP 按需连接约定
  （`crates/agent/src/tools/registry/aliases.rs:38-46`）：**先放锁**，再调用注入的
  `Option<Arc<dyn ToolResolver>>` 的 `resolve(&full_name).await`，成功后再查一次；
  仍失败才返回 `Err`。`McpMemoryProvider` 因此多持有一个可选 `resolver` 字段
  （`MemoryService::new(tools, global_config_dir, resolver)` 传入 `state.tool_resolver`）。
- 参数构造（纯函数，可直接单测）：
  - `build_recall_args(cfg, query, limit)`：先放 `extra_args`，再写
    `{query_arg: query}`；`limit_arg` 为 `Some` 时写 `{limit_arg: limit}`（同键覆盖）。
  - `build_remember_args(cfg, content)`：先放 `extra_args`；`Text` →
    `{content_arg: content}`；`Messages` → `{content_arg: [{"role": "user", "content": content}]}`。
- 调用：`tools.lock().await.get(&full_name)?`，再 `entry.tool.run(args).await`，
  `output.render()` 得文本。**不走审批闸门**（用户显式配置该 server/工具即授权；
  `execute_*` 那条路的 scope 审批不适用）。
- 召回：`render()` 文本 trim；空 → `Ok(None)`；否则原样返回（不解析 JSON）。
- 错误：工具未注册/调用失败返回 `Err`；`load_memory_prompt` 记 `log::warn!` 并降级
  `None`（保持现有"召回失败静默无记忆"语义）；`remember` 工具把错误文本作为工具
  错误返回给模型。
- 服务器连接生命周期由现有 MCP 管理负责；未连接/未注册工具时同错误路径降级。

### 5.4 配置持久化与 RPC

- `AppConfig` 新增字段：`#[serde(default)] pub memory: MemoryConfig`。
- 协议方法（`crates/protocol/src/methods.rs`）删除旧 6 个 `MEMORY_*`；新增：

| 方法 | 参数 | 返回 |
|------|------|------|
| `memory.get_memory_config` | 无 | `MemoryConfig` |
| `memory.update_memory_config` | `{ config: MemoryConfig }` | 更新后的 `MemoryConfig`（校验 + 写 `AppConfig.memory` + `save()`） |
| `memory.read_memory_file` | `{ workspace?: string }` | `{ global_path, global_content, project_path, project_content }` |
| `memory.write_memory_file` | `{ scope: "project"\|"global", workspace?: string, content: string }` | `{ path: string }` |

- `workspace` 缺省解析（`api/src/memory.rs`）：参数中为存在的目录 → 否则
  `settings.default_workspace`（存在）→ 否则 `fallback_workspace_dir`。
- 协议方法常量：`MEMORY_GET_CONFIG = "memory.get_memory_config"`、
  `MEMORY_UPDATE_CONFIG = "memory.update_memory_config"`、
  `MEMORY_READ_FILE = "memory.read_memory_file"`、
  `MEMORY_WRITE_FILE = "memory.write_memory_file"`；在
  `crates/server/src/dispatch.rs` 接线，`crates/server/src/methods/memory.rs`
  重写对应 handler。
- 同时删除 persona 记忆关联：`PERSONA_LINK_MEMORY`、`PERSONA_UNLINK_MEMORY`、
  `PERSONA_GET_MEMORIES` 常量与 dispatch/`methods/persona.rs`/`api/persona.rs` handler。

### 5.5 `remember` 工具

- 新文件 `crates/agent/src/tools/remember.rs`，仿 `now.rs` / `todo_write.rs` 写法：
  - `RememberArgs { content: String }`（`serde(deny_unknown_fields)`）。
  - `Remember { writer: Option<Arc<dyn MemoryWriter>>, workspace_root: Option<PathBuf> }`，
    `Tool::NAME = "remember"`，`Output = String`，`Error = ToolExecutionError`，
    annotations：非只读、非破坏性、非开放世界。
  - trait `MemoryWriter: Send + Sync { async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>; }`
    定义在本文件（`agent_core` 的 `Result`）。
  - `call`：无 writer → `ToolExecutionError`（"记忆服务未就绪"英文文案）；否则调用
    writer 传入 `content` 与 `workspace_root`，成功返回确认文本。
- 注册与绑定：
  - `tool_names` 增加 `pub const REMEMBER: &str = "remember";`。
  - `ToolRegistry` 新字段 `memory_writer: Option<Arc<dyn MemoryWriter>>` + setter
    `set_memory_writer`；`ToolRegistry::new()` 注册 `Remember::unbound()`；
    `bind_entry` 的 `match name` 加 `REMEMBER => Remember { writer: self.memory_writer.clone(), workspace_root: base.map(...) }`。
  - 未注入 writer 时工具仍注册（`enabled: true`），调用才报错。
- api 侧适配器（`crates/api/src/memory.rs`）：
  `StateMemoryWriter { config: Arc<Mutex<AppConfig>>, memory: MemoryService }` 实现
  `MemoryWriter`：锁 config 取 `memory` 配置，调 `MemoryService::remember`。
  `state.rs` 在 `config` 包成 `Arc<Mutex<AppConfig>>` 之后（当前 207 行附近）调用
  `tools.lock().await.set_memory_writer(...)`。

### 5.6 调用点改动

- `crates/api/src/session/prompt.rs:646 load_memory_prompt(state, content)` →
  `load_memory_prompt(state, content, workspace: Option<&Path>)`：
  锁 `state.config` 取 `memory` 配置 → `state.memory.recall(&cfg, content, MEMORY_PROMPT_LIMIT as usize, workspace).await`
  → `Err` 时 `log::warn!` → `Ok(None)`；`Some(text)` → `wrap_context_prompt(&text)`。
  调用处（同文件 206 行）传 `workspace.as_deref()`（`workspace` 在 124 行已解析）。
- **每轮必调、无缓存无节流**（已与用户确认的最终语义）：MCP 服务器侧延迟/费用由用户
  选用的外部服务承担。`load_memory_prompt` 用 `tokio::time::timeout` 包住召回，
  超时常量 `MEMORY_RECALL_TIMEOUT_SECS = 10`；超时与 `Err` 同样 `log::warn!` 后降级
  `None`，不阻塞回合。
- `crates/api/src/state.rs`：删 `build_embedding_service` / `embedding_api_key` 及
  其单测、`EmbeddingService` import；`state.memory` 类型改为 `MemoryService`；
  `MemoryService::new(tools_arc.clone(), paths.config_dir.clone())`。
- `crates/api/src/bootstrap.rs`：删 `state.memory.seed_defaults()` 调用；加一次性
  导出 `migrate_legacy_memories(state)`（见 5.8）。

### 5.7 删除清单

- `crates/features/src/memory/seeds.rs`、`vector_index.rs` 删除；`MemoryManager`、
  `MemoryInfo`、`CreateMemoryParams`、`UpdateMemoryParams` 删除（`persona` 不再引用
  `MemoryInfo`）。
- `crates/llm/src/embedding.rs` 删除（唯一使用者是记忆召回；`crates/llm/src/lib.rs`
  去掉 `pub mod embedding`）。
- `crates/core/src/db/memory_repo.rs` 删除；`db/mod.rs` 去掉 `pub mod memory_repo`；
  `models.rs` 删 `MemoryRecord`。
- `crates/core/src/db/repository.rs`：删 `memories` / `persona_memories` 建表与
  索引、`memories_fts` 虚表与三个触发器（220-246 行）、`migrate_tables` 中 v5 FTS
  重建（752-764 行附近）；保留旧库中已存在的表（不 DROP）。
- persona 记忆关联：`persona_repo.rs` 的 `link_memory_to_persona` /
  `unlink_memory_from_persona` / `get_persona_memory_ids`；`features/src/persona/mod.rs:303-320`；
  `api/src/persona.rs:95-135`；`server/src/methods/persona.rs:78-108`；dispatch；
  protocol 常量；数据库 `persona_memories` 表 DDL。
- 前端：`types/index.ts` 删 `MemoryInfo` / `CreateMemoryParams` / `UpdateMemoryParams`
  并加 `MemoryConfig` 等新类型；`api/management.ts` 删旧 memory CRUD 与 persona
  memory 函数，加 4 个新 RPC 函数；`store/memorySlice.ts` 重写；
  `MemoryManagerPage.tsx` 重写；`PersonaManagerPage.tsx` 删 `LinkMemoryDialog` 及
  引用（约 271-432、594 行）。
- 文档：`docs/agents/architecture.md` 的「记忆系统」一节（143-161 行）、记忆相关表格行
  （81、96、113 行）；`docs/agents/business.md:13`。

### 5.8 旧数据迁移

- 新增 `Database::legacy_memory_contents(&self) -> Result<Vec<String>>`（放
  `crates/core/src/db/memory_repo.rs` 之外的小函数，直接 `SELECT content FROM memories
  ORDER BY created_at`；表不存在时返回空 `Vec`）。
- `bootstrap::run` 在种子位置调用 `api::memory::export_legacy_memories(state)`：
  - 读 setting `legacy_memory_exported`，已是 `"1"` 则跳过；
  - 有内容则追加到全局 `<config_dir>/memory/MEMORY.md`（若文件已有非空内容，先空行
    再写；每条转成 `- ` 列表项）；
  - 写 setting `legacy_memory_exported = "1"`（无论有无数据，避免重复检查）。
- 导出幂等：重复运行不会重复写入。

### 5.9 前端

- `MemoryManagerPage.tsx`（650 行）重写为两块：
  1. **Provider 设置**：`file` / `mcp` 单选；`mcp` 时表单：server 下拉（来自现有
     `mcp.list_mcp_connections`）、召回工具名、`query_arg`、`limit_arg`、
     写入工具名、`content_arg`、`content_shape`（text/messages）、`extra_args`
     （JSON 文本框）；保存调 `memory.update_memory_config`。
  2. **记忆文件**：显示全局文件路径与内容、项目文件路径与内容（该 workspace 取
     默认工作区，前端无 workspace 选择器时传空）；编辑 textarea 后保存调
     `memory.write_memory_file`。
- `store/memorySlice.ts`：`{ config, files, loading, saving }` +
  `fetchMemoryConfig` / `saveMemoryConfig` / `fetchMemoryFiles` / `saveMemoryFile`。
- 其它页面（`App.tsx`、`ModuleBar.tsx` 保留「记忆系统」入口）不动。

## 6. 测试与验收

- `features/memory` 单测（临时目录）：
  - `FileMemoryProvider::recall`：全局 + 项目拼接顺序；空/不存在 → `None`；超过
    4000 字符按字符截断（含中文不 panic）。
  - `FileMemoryProvider::remember`：追加 `- ` 列表项、自动建目录与文件；无 workspace
    写全局文件；多行内容续行缩进。
  - `McpMemoryProvider`：`build_recall_args` / `build_remember_args`（text 与 messages
    两种 content_shape、extra_args 合并与覆盖、limit_arg 有无）；工具名解析
    `server__tool`；工具未注册 → `Err`。
  - `wrap_context_prompt` 输出带 `<remembered_context>` 标签。
- 旧数据迁移单测：内存库插入旧 memories → 导出写全局文件 → 第二次运行不重复。
- 协议测试（`crates/server/tests/domain_content.rs` 重写 memory 段，persona 段删除
  记忆关联用例）：4 个新方法的 happy path 与参数校验（provider=mcp 缺 mcp 配置报错；
  `write_memory_file` scope 非法报错）；旧 `memory.*` 方法返回 unknown method。
- 前端：`cargo make ui-typecheck` / `ui-lint` / `ui-test`（有 `PersonaManagerPage`
  用例需同步删记忆关联断言；`MemoryManagerPage` 可视情况加一个最小渲染测试）。
- 验收命令：`cargo make ui-test`、`cargo make rust-test`、`cargo make rust-clippy`、
  `cargo make ci`、`cargo make docs-check`、`cargo make flow-check`、
  `cargo make board-check`。

## 7. 留给实现者

- `extra_args` JSON 输入的校验与错误提示文案。
- `remember` 工具描述措辞与成功/失败返回文本。
- `Remember` 工具在 `catalog` 中的 category（未归类可落 `other`）。
- 前端表单的具体样式与组件复用。
