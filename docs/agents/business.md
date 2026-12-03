# 业务上下文

> 承接根 [AGENTS.md](../../AGENTS.md) 第 3 段。本文是产品域与开发流程，按需加载；架构见 [architecture.md](architecture.md)。

## 产品定位与核心域

一个 **Tauri 桌面 AI 编码代理**：`crates/desktop` 是瘦客户端，连接常驻 `agent-server` daemon，经 JSON-RPC 转发调用 tauri-free 的 `crates/api`；同一二进制兼任 CLI（`agent toolchain …`），带子命令时不开窗口。

| 域 | 载体 | 说明 |
|----|------|------|
| 会话 | `features/session` | 生命周期、轮次日志、摘要 |
| 意图管理 | `features/intent_management` + `llm/intent` | 意图库、领域切换、路由 |
| 记忆 | `features/memory` | 语义 / 关键词双模检索 |
| 工具与审批 | `agent/tools`、`features/mcp` | 内置工具、MCP、审批策略 |
| 技能 | 外部 `skills` CLI | SKILL.md 指令包，不注册为应用工具 |
| 工作区 | `features/workspace` | 工作区绑定与代码索引 |
| 工作流 | `features/workflow` | 工作流引擎（engine + models + scanner） |

## 意图管理

意图是**可管理的数据**，不是代码常量：两张表（`intent_domains` / `intents`）在 `core/db`，仓库方法 `core/db/intent_repo.rs`，内置模板与导入导出在 `features/intent_management/`，IPC 在 `app/commands/intent.rs`，界面 `frontend/src/components/management/IntentManagerPage.tsx`。

- **领域（domain）是一套可切换的工作集**，同一时刻恰好一个活跃；路由只读活跃领域里**启用**的意图。
- **首启播种**内置「程序开发」领域（12 条意图），成功后写 `settings` 的 `intent.seeded`，之后永不重播（删掉内置领域也不复活）；整段播种在一个事务内完成。
- **分类提示词由数据生成**（描述 + 示例），加意图无需改提示词；LLM 不可用则退回示例/双字重合度打分，仍无结果按 `confidence_threshold` 落到 `fallback_intent`。
- **`fallback_intent` 存意图 id**：导入时接受 id 或名字并改写成新 id，命令层同样归一化；删除意图同事务清空指向它的引用。
- **`allowed_tools: []` = 不允许任何工具**（不是不限制）；但仅快路径成立——`path = deep` 会先返回 orchestrator，故「深路径 + 空工具清单」被 `IntentInput::validate` 拒绝。
- `workflow` / `default_agent` / `scope` 目前**只存不用**，待接入执行链。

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
| `/opsx-explore` | 探索、理清思路 | 需求模糊 |
| `/opsx-propose` | 一步出 proposal + design + specs + tasks | 需求明确 |
| `/opsx-apply` | 按 tasks.md 实施 | 进入编码 |
| `/opsx-archive` | 归档 change | 实施完毕 |

流程：`explore → propose → 审阅 → apply → archive`。产物在 `openspec/`（gitignore）；有长期价值的内容 archive 后复制到 `docs/`。完整 change 历史见 `openspec/changes/`。

## 任务看板

任务库是 **一任务一文件**：`docs/tasks/items/<slug>.md`，看板视图由 `docs/tasks/board.base`（Obsidian Bases）定义，按 `status` 分列。`openspec/changes/<name>/tasks.md` 只保留单个 change 的执行细节，不进看板。字段与命令见 `docs/tasks/README.md`，设计见 `docs/design/2026-12-04-task-board-design.md`。

流程：`docs/prd/<slug>.md`（含「任务拆分」表：id / 任务 / 预估 / 依赖）→ 评审后为每条拆项建一个 `items/*.md`（`status: 待办`）→ 开工时 `/opsx-propose`，卡上加 `change:<name>` → 进行中 → 待验收 → 已完成 → `/opsx-archive` 同时 `cargo make board-archive`（移入 `archive/YYYY-MM/`）。

- 一卡一 change；卡名写交付物（动词 + 对象），代号只放 `change:` 字段。
- `progress` 由脚本按 `tasks.md` 勾数生成，不手写；进「待验收」由人判断，不看进度是否满。
- `status` 由 Obsidian 拖动写入，人只在建卡与验收时改。
- 校验：`cargo make board-check`（已并入 `docs-check`）；归档：`cargo make board-archive`。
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
