# 项目概况（Project Overview）设计

日期：2026-12-17
状态：待评审

## 1. 意图与背景

Agent 在开工前需要"了解项目概况"：技术栈、目录结构、模块地图、入口、开发约定与关键文档。
当前只能靠 agent 自己反复 `read` / `list` / `search` 临时摸索，或依赖手工维护的 AGENTS.md / docs，
没有统一入口，也没有"项目变了、概况跟着变"的闭环。

本设计提供一个内置能力：**分层项目概况 + 指纹（哈希）判脏 + 下次使用时触发更新**。

## 2. 目标 / 非目标 / 反目标

### 目标

- Agent 通过一个稳定入口（内置工具）在开工前拿到准确、紧凑的项目概况。
- 概况的**事实部分永不陈旧**（每次按现状计算）；**语义部分**只在项目发生实质变化时由 AI 刷新，无需人工同步。
- 刷新按需发生在"下次使用"时，不靠定时全量重算。
- 不污染用户仓库。

### 非目标

- 不做代码级语义搜索 / 问答（那是 search / 记忆 / 检索的职责）。
- 不替代 AGENTS.md、`docs/`、skills，不自动改写项目源码或项目文档。
- 不做跨项目的组合视图；第一版不做 UI 展示页。
- 第一版不把概况自动注入系统提示词（仅作为工具按需调用）。

### 反目标（即使能跑也算失败）

- 每次工具调用都重跑一遍模型生成。
- 变成一份需要人记得手动同步的文档。
- 定时全量重算消耗 token。
- 把生成物写进用户仓库，逼用户改 `.gitignore`。

## 3. 约束（来自现有仓库）

- **分层**：`features` 依赖 `agent-engine`，所以 `crates/agent` 里的工具**不能**直接依赖 `features`。
  工具入口放在 `crates/agent/src/tools/`，底层能力通过 trait 注入（参考 `SubagentRunner` 的注入模式），
  实现在 `features`（或 `api` 组装层），不破坏 crate 依赖方向。
- 现有原料：`crates/features/src/workspace/` 已有 `CodebaseIndexer::index`（`CodebaseIndex`：
  language / framework / dependencies / file_count / dir_count / file_types）、`tree`（`build_tree` 等）、
  `search`、`git`、`watcher`（`FileWatcher`，已排除 `.git`、`node_modules`、`target` 等）。
  目前这些能力在模块外没有任何引用，需要接线。
- 工具注册在 `ToolRegistry::new()`；`clippy.toml` 禁 `unwrap` / `expect`；TDD 先写失败测试。
- 依赖存储可在 `core` 的 `Database`（rusqlite）或应用数据目录持久化；不写用户仓库。

## 4. 方案比较（已选定 C）

| 方案 | 说明 | 取舍 |
|------|------|------|
| A. 纯确定性快照 | 只跑扫描（indexer + tree + docs 文件列表） | 便宜、不漂；但装不下"怎么工作、约定、入口" |
| B. AI 维护的活文档 | 首次全量生成，变更时让模型增量修订 | 能装语义；但仅靠 AI 判别更新时机既贵又会漂 |
| **C. 分层混合（选定）** | 事实层实时算 + 语义层 AI 生成 + 指纹判脏 + 懒刷新 | 必须准的交给扫描，只有 AI 能写的在变化时花 token |

用户选定方案 C，并提出：用**哈希**提示变更，**下次 AI 使用发现变更时再触发更新**。

## 5. 详细设计

### 5.1 两层内容

**L1 事实层（确定性，无模型）**：每次调用按当前磁盘现状计算。
- `CodebaseIndexer::index(root)`（语言、框架、依赖、文件统计）
- `build_tree(root, Some(2))` 限深目录结构
- 关键文档清单：根 `AGENTS.md`、`README*`、`docs/**`

**L2 语义层（AI 生成）**：结构化 Markdown，分节：
`overview`（项目是什么）/ `structure`（模块地图）/ `entrypoints`（入口与关键流程）/
`conventions`（约定与陷阱）/ `docs`（关键文档索引）。
生成输入 = L1 快照 + 关键文档内容 + 浅层源码阅读；更新时带上旧 L2 与变更信号，**增量修订**对应小节。

### 5.2 指纹（哈希）判脏

Profile 随 L2 一起保存 `fingerprints`（`sha256`）。指纹由三组信号合成：

1. **paths**：按忽略目录（复用 `FileWatcher` 的排除清单）过滤后，全部文件相对路径的排序列表哈希
   （只取路径不读内容）→ 捕获新增 / 删除 / 重命名文件、新目录。
2. **manifests**：常见清单 / 锁文件（如 `Cargo.toml`、`Cargo.lock`、`package.json`、`pnpm-lock.yaml`、
   `pyproject.toml`、`go.mod` 等）的内容哈希 → 捕获技术栈与依赖变化。
3. **docs**：根 `AGENTS.md`、`README*`、`docs/**` 文本文件的内容哈希（超大文件退化为路径 + size + mtime）
   → 捕获规范与文档变化。

不做全仓库内容哈希（太贵），不依赖 mtime（clone / 跨机器不可靠）。
每次调用 `project_overview` 实时计算指纹（一次目录遍历 + 读少量小文件），与保存值比对：
- **相等**：直接用缓存。
- **不等**：L1 当场重算并返回最新；L2 标记 `stale`，触发更新。

**扫描范围（决定）**：指纹 `paths` 与 `manifests` 均为**递归**扫描（受忽略目录过滤），
即 monorepo 里嵌套的 `package.json` / `Cargo.toml` / `pyproject.toml` 等同样纳入指纹；
`docs` 同样递归。L1 展示用的 `build_tree` 限深 2 仅为了输出紧凑，不影响指纹覆盖范围。

**判脏粒度（决定）**：第一版整份 profile 一组指纹，不做按节指纹；
`section?` 只过滤返回内容。L2 更新时把旧 L2 + 变化信号一起交给模型做增量修订
（提示词要求保留未变小节、只改相关章节），避免整篇重写。

`FileWatcher` 只作为提前标脏 / 未来 UI 提示的优化，**不作为正确性来源**（守护进程重启、离线改动仍由指纹兜底）。

### 5.3 刷新策略（懒更新）

- **无 profile（首次）**：同步生成 L2 后返回；生成失败则返回 L1 + 说明。
- **有 profile 且 stale**：本次调用返回**最新 L1 + 旧 L2，带 `stale: true` 及变化信号说明**，
  同时后台启动刷新（同一 workspace 单飞，防并发重复生成）；下一次调用拿到新 L2。
- **`refresh: true` 参数**：显式要求本次同步等到刷新完成再返回。
- **生成失败**：保留旧 profile，保存 `last_failed_fingerprint` + `failed_at` + 尝试次数；
  同一指纹在冷却期内不再触发（指纹再次变化时可立即重试），既不会失败后永远不刷，也不会每次调用都重试。
- **模型来源与生命周期（决定）**：后台刷新使用应用**默认模型配置**
  （`model.get_default_model` / `model.set_default_model`，不继承触发会话的模型）；
  刷新任务由应用 / 服务运行时持有，**不绑定触发会话**——触发会话取消或删除不会中止刷新；
  单飞表按 workspace root 为 key。实现走现有模型调用通路（由 builder 定接线点）。
- **审批（用户决定）**：每次 L2 生成 / 刷新**都走工具审批门**
  （复用 `ToolPolicy` / `ApprovalGate`）确认后才调用模型；用户拒绝或未确认时只返回
  L1 最新事实 + `stale: true` 与提示，不发起模型调用。
- **无 workspace 绑定**：工具直接返回明确错误（不执行刷新）。

### 5.4 工具接口

内置工具 `project_overview`（注册在 `ToolRegistry::new()`）：
- 参数：`section?`（`overview|structure|entrypoints|conventions|docs`，省略返回紧凑全文）、
  `refresh?: bool`（强制同步刷新）。
- 返回包含：`stale: bool`、L1 事实字段、L2 内容（按 section 或全文）。

### 5.5 存储

- 按 `(workspace root, 分支)` 区分，存**应用数据**（`Database` 表或应用数据目录下的 per-workspace JSON），
  **不写进用户仓库**。
- 保存内容：`schema_version`、`generated_at`、触发方式、`generated_from_branch`、`generated_from_commit`、
  `fingerprints`、L2 正文、L2 生成时引用的输入摘要。

### 5.6 与强制 Git 工作流（`worktree`）的衔接

配合 `docs/design/2026-12-17-forced-git-workflow-design.md` 的会话分支生命周期：

- **拉分支（会话开始）**：记录 `base_branch` + `base_commit`；读取基线分支的概况快照作为开工上下文。
- **会话期间**：概况指纹按会话 `worktree` 的当前树计算，不只靠合并事件——会话内改动了结构 / 清单 / docs
  同样会判定 stale，按 5.3 的审批 + 懒刷新处理；会话内刷新写的是**会话分支自己的快照**，不覆盖基线快照；
  并行会话读各自基线分支的快照，看不到未合并的改动。
- **归档合并回基线**：合并事件携带 `base_commit..merge_commit` 与改动路径清单 → 基线分支快照标 stale，
  并作为 L2 增量修订的变更信号；若会话快照的指纹与合并后的树一致，直接提升为基线快照（省一次生成）。
- **旧会话（无 worktree）**：退回对项目根目录树的指纹判脏，行为与 5.2/5.3 一致；新会话一律按会话 worktree 算。

## 6. 已定的决定（用户确认 / 本设计做出）

- 采用方案 C（用户选定）。
- 变更判定用指纹哈希、懒更新触发时机放在下次使用（用户提出）。
- 事实层每次实时计算；语义层刷新不阻塞当前调用（`stale: true` 提示）；首次同步生成。
- 生成物落在应用数据、不进用户仓库。
- 工具入口在 `crates/agent/src/tools/`，底层能力经 trait 注入，遵守分层。
- 指纹递归扫描（含 monorepo 嵌套清单）；第一版整份判脏、不分节指纹；L2 增量修订。
- 后台刷新用应用默认模型配置，任务生命周期独立于触发会话，按 workspace root 单飞。
- 刷新失败按 `last_failed_fingerprint` + 冷却期退避，指纹再变立即重试。
- 无 workspace 绑定时工具返回明确错误。
- 每次 L2 生成 / 刷新走审批确认（用户选定）。
- 快照按 `(workspace root, 分支)` 存；会话内也按会话 worktree 判脏并写会话分支快照；合并事件让基线快照 stale，指纹一致时提升会话快照。
- 与强制 Git 工作流（`worktree` + 会话分支）的衔接见 5.6 与 `docs/design/2026-12-17-forced-git-workflow-design.md`。

## 7. 留给 builder 决定的

- 具体 trait / 接口签名、注入接线点（`api` / 服务组装处）与刷新任务的调度实现。
- Profile 持久化具体形态（DB 表 vs 应用数据 JSON）与迁移。
- L2 生成 / 增量修订的具体提示词、分节长度上限与 `CodebaseIndexer` 是否需要小改动（如忽略目录统一）。
- 忽略目录清单的统一复用方式（`FileWatcher::EXCLUDED_DIRS` 当前是私有常量）。
- 首次同步生成的超时/降级细节。
- 指纹计算的并发与性能细节（大仓库下的遍历优化、`sha256` 实现选型）。
- 测试清单与测试数据构造。
