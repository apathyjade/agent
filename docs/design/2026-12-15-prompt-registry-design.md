# 提示词统一管理（文件 + 运行时覆盖）设计

日期：2026-12-15
状态：已实施（验证提交 `6b6fe87`，实施记录见 `docs/plans/2026-12-15-prompt-registry.md` 的「实施结果」）

## 1. 意图与背景

发给模型的提示词现在散落在 15 处以上 Rust 字面量里：任务协议（`crates/api/src/task_protocol.rs`）、内置角色（`crates/agent/src/workers/profile.rs`）、子任务默认提示（`orchestrator/runtime/executor.rs`）、planner（`api/src/intent_plan.rs`、`agent/src/orchestrator/planner.rs`）、会话脚手架与澄清（`api/src/session.rs`、`clarification.rs`）、意图路由/分解/澄清（`llm/src/intent/*`）、thinker/critic/mcp_bridge/subagent 工具说明、scope 提示。改一句话要重新编译，也看不到全貌。

已有两套可借鉴的机制：

- **DB 提示词库**（`system_prompts` 表 + Settings「提示词」页）：只服务会话系统提示，运行时可编辑，但内容在 DB 不在仓库。
- **agent 目录**（`agents/*.md` + frontmatter + `notify` 热加载 + AgentsPanel）：内置种子 → 全局目录 → 项目目录，项目覆盖全局。

本设计把「发给模型的提示词正文」统一成 agent 目录那套形态：仓库内置默认 + 用户/项目文件覆盖 + 热加载 + Settings 可看可改。

## 2. 目标 / 非目标

目标：

- 代码里只保留 `PromptId` 常量，不再出现提示词正文。
- 每个提示词是一份 Markdown 文件，有 id、分类、说明，正文即提示内容。
- 启动即加载，改文件（应用内保存或手改）后热生效，无需重启。
- Settings 里能看到全部提示词的最终生效内容、来源（内置/全局/项目），能编辑与恢复默认。
- **每个提示词都能恢复到内置默认值**：内置正文编译进二进制、用户层无法删除，恢复是删掉覆盖文件后回落，不存在「恢复不了」的状态。

非目标：

- 不动 DB 提示词库（会话系统提示模板）与 persona / intent 的 DB 内容——它们本来就是用户数据，且已有界面。
- 不搬工具 JSON schema 的 `description`（属工具定义，不是提示词）。
- 不做提示词版本历史、A/B、多语言切换。

反目标（即使能跑也算失败）：出现「代码里还有一份正文」的双份真相；用户改坏提示词后没有任何回退路径；提示词缺失导致静默降级为空字符串。

## 3. 约束

- crate 分层：`core` 是叶层，`llm`/`agent-engine` 只依赖 `core`，`features`/`api` 在上。注册表类型必须放 `core`，否则 `llm` 拿不到。
- `llm` 与 `agent-engine` 没有 `AppState`。提示词以「共享快照句柄」注入：`type PromptStore = Arc<RwLock<Arc<PromptCatalog>>>`。
- 解析必须同步且廉价（每回合多次读取），所以热加载用「整表替换 + Arc 快照」，读侧只做一次 clone。
- 热加载复用 `features/src/agents/watch.rs` 的 notify 线程模式。
- 文档与注释用简体中文；提示词正文本身是英文，不改写语义。

## 4. 方案（已选）

用户已选定：**文件 + 运行时可编辑**。

被否掉的方案：

- 仅文件 + 只读查看：改动最小，但用户要求「运行时可编辑」，不满足。
- 全部进 DB：统一度最高，但十几处调用点要改成异步取数，改动面与回归风险最大；DB 也不是提示词的天然归属（提示词要随代码版本走）。

## 5. 设计

### 5.1 文件与目录

- 内置默认：`crates/core/src/prompts/builtin/<分类>/<id>.md`，用 `include_str!` 编译进二进制，`PromptId` 覆盖测试保证每个 id 都有文件。
- 全局覆盖：`<config_dir>/prompts/<分类>/<id>.md`
- 项目覆盖：`<workspace>/prompts/<分类>/<id>.md`
- 优先级：内置 < 全局 < 项目；同 id 后者整体替换前者。

文件格式（frontmatter + 正文）：

```md
---
id: task_protocol.auto
title: 任务协议（自动模式）
category: 任务协议
description: 每回合注入，要求模型在 todo_write / plan_dag 之间二选一。
---
[Task protocol: auto]
为本轮用户任务选择一种任务表示：
...
```

`id` 必须与文件名一致；`category` 决定 UI 分组（任务协议 / 角色 / 规划 / 路由 / 澄清 / 工作流 / 工具说明）。未知字段忽略；缺少 `id` 或正文为空 → 该文件被忽略并记 `log::warn!`，不算错误。

### 5.2 注册表（`crates/core/src/prompts/`）

- `prompt_ids.rs`：`pub const TASK_PROTOCOL_AUTO: &str = "task_protocol.auto";` 等，全部 id 集中一处。
- `mod.rs`：`PromptDoc { id, title, category, description, body, source }`；`PromptSource { Builtin, Global(PathBuf), Project(PathBuf) }`；`PromptCatalog`（BTreeMap by id）；`PromptCatalog::load(project_root, global_root)`；`catalog.get(id) -> &str`，缺失时回落到内置文档，内置再缺失返回 `""` 并告警。
- 覆盖测试：遍历所有 `prompt_ids`，断言内置目录里都有对应文件且正文非空。

### 5.3 发现与热加载（`crates/features/src/prompts/`）

- `discovery.rs`：`load_catalog(project_root, global_root)`（与 `agents::discovery` 同构：内置 → 全局 → 项目）。
- `watch.rs`：`spawn_watcher(project_root, global_root, sink)`，`notify` 递归监听两个根，触发即重载并回调新 `Arc<PromptCatalog>`。

### 5.4 接线（`crates/api/src/state.rs`）

- `AppState.prompts: PromptStore`、`prompts_global_root: PathBuf`、`prompts_project_root: PathBuf`。
- 启动时加载一次；`spawn_prompts_watcher()` 在当前会话推 `prompt_catalog_updated` 事件。
- 事件与 RPC 名称沿用现有 `prompt.*` 命名空间，新增 `prompt.list_catalog`、`prompt.get`、`prompt.save_override`、`prompt.reset_override`、`prompt.reset_all_overrides`；server 侧只做参数转发（与 `methods/prompt.rs` 同构）。

### 5.5 调用点替换

| 调用点 | 现状 | 之后 |
|---|---|---|
| `api/src/task_protocol.rs` | 三个 `&'static str` + 拼接 | 按 `task_mode` 取 `task_protocol.{common,auto,todo,dag}` |
| `agent/src/workers/profile.rs` | `system_prompt: &'static str` | 改为 `prompt_id`，执行时经 `PromptStore` 解析 |
| `orchestrator/runtime/executor.rs` | `DEFAULT_AGENT_TASK_SYSTEM_PROMPT` | `prompt_id: role.default` |
| `agent/src/workers/thinker.rs` | `cot_system_prompt()` 字面量 | `role.thinker.cot` |
| `agent/src/critic/agent.rs`、`workers/mcp_bridge.rs`、`tools/subagent.rs` | 内嵌说明 | 各自 id |
| `agent/src/orchestrator/planner.rs`、`api/src/intent_plan.rs` | `format!` 模板主体 | 模板取 `planner.system_template`，变量拼接留在代码 |
| `llm/src/intent/{router,classifier}.rs`、`scope.rs` | `build_*_prompt` 内嵌说明 | 构造 `IntentRouter` 时注入 `PromptStore`，模板取对应 id |
| `api/src/session.rs` | 推理脚手架、`resolve_system_prompt` 内置默认、`build_deep_context` 外框 | 各自 id |

`PromptStore` 通过构造器注入：`ExecutionRuntime::with_prompts(store)`、`IntentRouter::with_prompts(store)`；`AppState` 持有唯一的 store，热加载后所有持有者读到新快照。

### 5.6 前端（Settings「提示词」页）

- 保留现有「提示词库」（DB 模板，会话默认值）区块，标题改为「会话系统提示词」。
- 新增「内置提示词」区块：左侧按 `category` 分组列出 id + title + 来源徽标（内置 / 全局 / 项目）；右侧显示最终生效正文，可编辑。
- 保存默认写入全局覆盖文件；勾选「保存到当前项目」时写入 `<workspace>/prompts/`。每个提示词有「恢复默认」（删除覆盖文件，回落实测见 5.7），以及按层的「全部恢复默认」。
- 关键类别保存前做非空/占位校验；覆盖文件无效时该行标记「覆盖无效」并高亮恢复按钮。
- 顶部一条警告：此处改动直接影响发给模型的内容，保存后下一回合生效。
- 未知 id 的文件不在列表里显示（`log::warn!` 已记录），避免把笔误当配置。

### 5.7 恢复默认（硬要求）

- 内置默认正文是 `include_str!` 的编译期常量，**不落盘、不可被用户层覆盖或删除**，因此任何 id 在任何时候都有可回落的默认值。
- 单个恢复：`prompt.reset_override(id, scope)` 删除对应覆盖文件（全局或项目），热加载后回到上一层来源；UI 每个提示词都有「恢复默认」按钮，并显示恢复后的来源徽标（内置 / 全局）。
- 一键恢复：`prompt.reset_all_overrides(scope)` 清空该层的全部覆盖文件，用于「项目里改乱了」的场景；执行前二次确认，并列出将被删除的文件。
- 恢复前预览：UI 的「恢复默认」展开确认框，展示内置正文（只读）与当前生效正文的 diff 摘要，避免误删手写覆盖。
- 保护规则：
  - 标记为关键类别的提示词（任务协议、角色、规划、路由、澄清）不允许保存「空白或只有前缀/变量占位」的正文；校验失败直接拒绝保存并提示恢复默认。
  - 覆盖文件被外部改成无效（缺 id、空正文、frontmatter 损坏）时按 5.8 回退并把该 id 标记为「覆盖无效」，UI 上「恢复默认」按钮高亮，提示用户清理。
  - 恢复是幂等操作：重复恢复不报错。
- 代码侧不提供「把内置正文改掉」的接口；改默认值只能改仓库里的内置文件并重新编译，保证默认值可追溯。

### 5.8 失败与回退

- 文件解析失败：保留上一份快照，记 warn，不中断监听。
- id 缺失：回落内置；内置也没有：空串 + warn（与现在「空提示词」行为一致，不新增 panic）。
- 覆盖文件正文为空 / 只有空白：视为无效并忽略（回退上一优先级），避免把提示词清空。

## 6. 测试

- `core`：frontmatter 解析、优先级合并、未知字段忽略、空正文忽略、id 覆盖测试。
- `features`：发现（内置/全局/项目）与热加载回调。
- `api`：`prompt.list_catalog` 返回全部 id 及来源；`save_override` 写入全局/项目路径；`reset_override` 后回到上层来源；`reset_all_overrides` 清空该层覆盖；恢复后 `list_catalog` 的来源徽标与正文都回到上一优先级。
- 既有断言提示词字面量的测试（如 `planner` 的 `test_prompt_*`、`classifier` 的 prompt 测试）改为对解析后的正文断言，语义不变。
- 前端：Settings 提示词列表渲染、编辑保存调用、恢复默认（含 diff 预览与二次确认）；无 workspace 时项目保存按钮禁用。

## 7. 交付拆分（供计划阶段细化）

1. `core` 注册表 + 内置提示词文件 + 迁移 1 个最小调用点（`task_protocol`）打通链路。
2. `features` 发现/热加载 + `api` state/RPC 接线。
3. 逐类迁移其余调用点（角色 → planner → 路由 → 澄清/脚手架 → 工具说明）。
4. Settings 前端页签。
5. 清理与校验：确认无残留字面量、全量 `cargo make ci` + `ui-test`。

## 8. 留给实现者的判断

- 内置文件放在 `crates/core/src/prompts/builtin/` 而非仓库根 `prompts/`：为了 `include_str!` 路径简单、且内置不与项目覆盖层混淆。
- `PromptStore` 用 `std::sync::RwLock`（读多写少、临界区只有 Arc clone），不引入 tokio 锁到同步调用点。
- 编辑器用现有 Settings 的样式，不新增依赖；不做 Markdown 预览。
