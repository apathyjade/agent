# 外部文档与按需加载索引

> 承接根 [AGENTS.md](../../AGENTS.md) 第 4 段。先读根文件 1–3 段，只有任务触及对应主题时才打开这里的文件。

## 项目内文档

| 文件 | 何时加载 |
|------|----------|
| [architecture.md](../architecture.md) | **当前架构总入口（主架构 + 分环节详解）**：先给整体拓扑与一次对话的完整旅程，再逐环节讲桌面连接、daemon 启动、会话/Git、回合、Prompt/Persona/Agents/Skills、LLM、工具、Harness、任务模式、澄清、子代理、MCP/记忆、工具链、生命周期、概览/工作流、可观测性与前端，附配置/数据表/事件/RPC/扩展点速查 |
| [architecture.md](architecture.md) | 架构细则：技术栈、crate 分层、Rig、Agent 循环、工具、记忆、DB 与连接语义 |
| [code-style.md](code-style.md) | 注释、类型安全、依赖、配置约定 |
| [business.md](business.md) | 产品域、Agent 定义、branch-per-session、OpenSpec |
| [traps.md](traps.md) | 构建失败（MSVC D8050 / WebView2 Low IL）、Rig 迁移史 |

## 设计与计划归档

- **设计决策**：`docs/design/`。重点：`2026-12-03-agent-daemon-split-design.md`（daemon 拆分）、`2026-10-29-rig-0.45-migration.md`（Rig 迁移）、`2026-12-19-remove-intent-management-design.md`（移除意图管理并收敛到 Agent 定义）、`2026-11-04-intent-management-design.md`（历史：意图管理）、`2026-11-04-src-tauri-restructure.md`（目录重构）、`2026-12-15-session-turn-workflow.md`（会话完整工作流程）、`2026-12-15-subagent-intent-skip-design.md`（历史：子代理执行策略声明）。其余按文件名检索。
- **实施计划**：`docs/plans/`，与 design 一一对应（daemon 拆分见 `2026-12-03-agent-daemon-split-phase-a…b4.md`）。
- **需求 / 规格 / 路线图**：
  - `docs/prd/`：`mcp-management-v3.md`、`mcp-workflow-v2.md`、`persona.md`
  - `docs/specs/`：`conversation-lifecycle.md`、`project-structure.md`、`daemon-protocol.md`（本机 daemon 对外协议与引擎嵌入契约）
  - `docs/roadmap/`：`2026-05-19-rd-plan.md`、`mcp-and-pipeline.md`

## 外部资料

| 主题 | 链接 |
|------|------|
| Rig（v0.46） | https://rig.rs/ |
| Tauri 2 | https://v2.tauri.app/ |
| OpenSpec | 无 CLI 与 `.opencode/command`；change 目录约定见 `docs/agents/business.md`，校验见 `scripts/flow-check.mjs` |
| cargo-make | `Makefile.toml`（`cargo make --list-all-steps`） |

> 前端的 React / Vite / Zustand / antd / Tailwind 用法按各官方文档，不在本仓库重复维护。

## 旧文件映射

2026-12 规范重构把平铺文档合并为 5 份，历史 design/plan 中的旧链接按此对应：`overview.md` → architecture + business；`safety.md` → code-style；`workflow.md`、`openspec-workflow.md` → business；`traps.md` 保留。
