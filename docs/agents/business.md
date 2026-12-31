# 业务上下文

> 承接根 [AGENTS.md](../../AGENTS.md) 第 3 段。本文是产品域与开发流程，按需加载；架构见 [architecture.md](architecture.md)。

## 产品定位与核心域

一个 **Tauri 桌面 AI 编码代理**：`crates/desktop` 是瘦客户端，连接常驻 `agent-server` daemon，经 JSON-RPC 转发调用 tauri-free 的 `crates/api`。

| 域 | 载体 | 说明 |
|----|------|------|
| 会话 | `features/session` | 生命周期、轮次日志、摘要 |
| Agent 定义 | `agents/*.md`（`features/agents` 发现） | 角色模式、模型、工具、权限、轮次、`skills`、`mcp_servers` |
| 记忆 | `features/memory` + `memory/MEMORY.md` | 薄文件记忆（默认）或可配置 MCP 记忆桥 |
| 工具与审批 | `agent/tools`、`features/mcp` | 内置工具、MCP、审批策略 |
| 技能 | 外部 `skills` CLI | SKILL.md 指令包，不注册为应用工具 |
| 工作区 | `features/workspace` | 工作区绑定与代码索引 |
| 工作流 | `features/workflow` | 工作流引擎（engine + models + scanner） |
| 运行时与工具链 | `crates/runtime` | 本地运行时检测/安装/切换、项目绑定与 `.runtime-version`、健康检查与 PATH 冲突诊断 |

## 运行时与工具链域

`crates/runtime` 分为 `toolchain` 与 `project_env` 两部分，由 daemon 的 `toolchain.*` / `project_env.*` RPC 暴露给桌面管理页。

- **运行时类型**：`node`、`python`、`docker`、`uv`、`go`、`rust`、`java`、`deno`、`bun`、`ruby`（`RuntimeType`，snake_case 序列化）。
- **`toolchain`**：`RuntimeManager` 负责检测已安装运行时（PATH、安装目录、版本管理器）、安装/切换/卸载/校验、默认版本与活动管理器、版本缓存、磁盘占用、更新检查、PATH 冲突检测与生命周期信息（`VersionLifecycle`：latest/lts/active/maintenance/eol）；`toolchain.runtime_health_check` 返回每类运行时的真实健康项（未安装/停止维护/维护期/正常）。
- **PATH 冲突**：`detect_path_conflicts` 返回冲突项及可执行修复步骤 `fix_steps` 与修复命令 `fix_command`，管理页可复制命令或按步骤处理。
- **`project_env`**：维护 `bound_projects` 表与项目运行时需求扫描；`project_env.write_runtime_version_file` 生成/更新项目 `.runtime-version`（YAML：`version: 1`、`runtimes`，可选 `aliases` / `env` / `hooks.post_checkout`），合并已有内容与本地检测结果。
- **前端入口**：`RuntimeManagerPage`（运行时、系统检测）、`VersionSelector`（版本与生命周期徽章）、`HealthCenter`（健康检查与更新）、`ProjectBindingPanel`（项目绑定与 `.runtime-version` 生成/更新）。
- 架构细节见 `docs/architecture.md` 环节 13；设计背景见 `docs/design/runtime-version-manager.md`（含过时标注）。

## Agent 定义与能力收敛

意图管理（领域、意图、能力包、解析器、`intent.*` RPC、管理页，以及 `intents` / `intent_domains` / `resource_scopes` 表）已于 2026-12-19 整体移除；能力全部收敛到 `agents/*.md` 的 `AgentDef`（发现入口 `crates/features/src/agents/discovery.rs`）。

- **字段**：`system`、`tools`、`permissions`（三态权限规则）、`model`、`steps`、`skills`、`mcp_servers`；`tools` 是唯一工具边界，`steps` 是唯一轮次上限。
- **统一应用**：子代理回合按 `session.agent_id`、DAG/todo 节点按节点 `role` 解析 `AgentDef`，由 `ResolvedRole` 统一应用模型、轮次、工具权限与技能附录；todo 清单项固定用 `editor` 角色。
- **技能**：`skills` 经 `render_skill_appendix` 从已安装 SKILL.md 渲染并注入系统提示；缺失或读取失败只告警跳过，不阻断执行。
- **MCP**：`mcp_servers` 本轮只解析、存储并在 `agents.list_agents` 展示，执行期收窄另行设计。
- **澄清**：`intent.get_pending_clarification` 已迁为 `clarification.get_pending`。
- 设计见 `docs/design/2026-12-19-remove-intent-management-design.md`。

## 开发流程（branch-per-session）

每个 AI 会话在独立分支工作，checkpoint 暂存，最终 squash-merge 到 `master`。

| 脚本 | 作用 |
|------|------|
| `node scripts/start-session.mjs <描述>` | 从 `master` 建/切到 `ai/<描述>` 分支 |
| `node scripts/checkpoint.mjs [--type <t>] <描述>` | `git add -A` + `commit` 暂存变更 |
| `node scripts/finish-session.mjs [--squash]` | 查看汇总 → squash-merge 到 master |

- 类型前缀：`checkpoint`（默认）、`wip`、`feat`、`fix`、`refactor`、`chore`、`docs`。
- 价值：每步可追溯可回退；独立分支不影响 master；squash 保持主干历史整洁。
- 推送是纯人工操作：AI 只做到本地 `commit` / `merge`，**禁止主动 `git push`**。

## OpenSpec 工作流

OpenSpec 管「做什么」（需求→实施），branch-per-session 管「如何工作」；一个会话可完成 1 个或多个 change。change 目录：`openspec/changes/<name>/`（`proposal.md` / `design.md` / `specs/**/spec.md` / `tasks.md`）。

| 命令 | 作用 | 何时用 |
|------|------|--------|
| `cargo make flow-check` | 校验在途 change 的分级与必需产物 | 拆任务后、归档前 |
| `cargo make change-archive <name>` | 把 change 目录移入 `openspec/changes/archive/` | 验收通过后 |
| `cargo make board-check` / `board-archive` | 管卡面（字段、状态、验收 sha） | 建卡后 / 验收后 |

**本仓库没有 `openspec` CLI，也没有 `/opsx-*` 命令**：change 的四个文件由 AI 按下面的阶段表直接读写，产物齐备靠 `flow-check` 判定。产物在 `openspec/`（gitignore）；有长期价值的内容归档后复制到 `docs/`。完整 change 历史见 `openspec/changes/`。

## 六阶段与阶段门

每阶段的进入条件、工具、产物、门都是固定的；表的权威版本与残余风险见 `docs/design/2026-12-04-workflow-gates-design.md`。

| # | 阶段 | 进入条件 | 工具 | 产物 | 门 |
|---|---|---|---|---|---|
| 1 | 需求 | — | `brainstorming`：提问 → 方案对比 → 定稿 | `docs/prd/<slug>.md`（`status: draft`） | 人工评审改 `approved` |
| 2 | 设计 | PRD `approved` | 按分级写 `proposal.md`；`large` 加 `design.md` | `proposal.md`（含 `grade`） | `cargo make flow-check`（已并入 `docs-check`） |
| 3 | 拆任务 | 设计定稿 | 建卡 + 写 change 的 `tasks.md` | `items/*.md`、`tasks.md` | `cargo make board-check` |
| 4 | 执行 | 卡 `进行中` 且有 `change` | TDD：先失败测试 | 代码 + 勾 `tasks.md` | 定向 `rust-test-one` / `ui-test-one` |
| 5 | 验收 | `tasks.md` 全勾 | `verification-before-completion` | 卡上 `verified: <sha>` | `cargo make ci` |
| 6 | 归档 | 卡 `已完成` | `change-archive` → `board-archive` | 目录与卡各自入 archive | `flow-check` + `board-check` |

分级（写在 `proposal.md` frontmatter）：

- `small`：单 crate、不改 IPC 契约、不改 DB schema、不加依赖 → 只要 `tasks.md`。
- `standard`：跨 ≥2 crate / 改 IPC / 改 DB 迁移 / 加依赖 → 加 `specs/**/spec.md`。
- `large`：改分层、协议、数据模型或跨 change → 加 `design.md`（≥10 行）。
- 历史遗留 change 已全部归档，`openspec/flow-legacy.txt` 不再保留豁免项；新 change 一律走分级校验，不再新增豁免。
- 未挂卡的 change 只警告不判错：探索期的 change 不拦提交，卡上写 `change:` 后才严格校验。

## 任务看板

任务库是 **一任务一文件**：`docs/tasks/items/<slug>.md`，看板视图由 `docs/tasks/board.base`（Obsidian Bases）定义，按 `status` 分列。`openspec/changes/<name>/tasks.md` 只保留单个 change 的执行细节，不进看板。字段与命令见 `docs/tasks/README.md`，设计见 `docs/design/2026-12-04-task-board-design.md`。

流程：`docs/prd/<slug>.md`（含「任务拆分」表：id / 任务 / 预估 / 依赖）→ 评审后为每条拆项建一个 `items/*.md`（`status: 待办`）→ 开工时写 change 的 `proposal.md`，卡上加 `change:<name>` → 进行中 → 待验收（填 `verified: <sha>`）→ 已完成 → `cargo make change-archive <name>` 同时 `cargo make board-archive`（移入 `archive/YYYY-MM/`）。

- 一卡一 change；卡名写交付物（动词 + 对象），代号只放 `change:` 字段。
- `progress` 由脚本按 `tasks.md` 勾数生成，不手写；进「待验收」的判定是 `tasks.md` 全勾 + 卡上 `verified`，不由进度百分比决定。
- `status` 由 Obsidian 拖动写入，人只在建卡与验收时改。
- 校验：`cargo make board-check`（管卡面，已并入 `docs-check`）、`cargo make flow-check`（管 change 分级产物）；归档：`cargo make change-archive <name>`。
- Bases 的 Kanban 布局需要 Obsidian ≥ 1.14；`req` 用 `[[prd/<slug>]]`（vault 根 = `docs/`）。

## 文档所有权与流程裁决

按全局 `AGENTS.md` 顺序裁决，命中即停：

1. **定规矩**（宪法 / 全局规范 / 技术栈）→ **Spec Kit**（规范类命令）。
2. **单 change 内闭环的变更** → **OpenSpec**（proposal → specs → design → tasks）。
3. **跨多 change / 阶段、需跨会话续跑** → **GSD** 为编排层；内部每个 change 仍写 OpenSpec 产物，GSD 不另起 spec。
4. **全程叠加 Superpowers** 的 TDD 与完成前验证，无例外。

边界：

- 冲突优先级：**Spec Kit 宪法 > OpenSpec change spec > GSD 阶段计划 > Superpowers 技能建议**。
- 同一变更只允许一个主流程；OpenSpec 与 GSD 不并列。
- 已有 OpenSpec 流程的仓库，日常变更**不准**用 `/speckit.specify|plan|tasks|implement`。
- 禁止用 `/gsd-new-project` 重建已有仓库结构；GSD 只做增量阶段。
