---
status: approved
date: 2026-12-29
---
# 整理当前项目的全面架构文档

## 问题

仓库现有架构说明分散在 `docs/agents/architecture.md`、`docs/specs/`、`docs/design/` 与各 crate 的 `docs/code-notes/` 中。`docs/agents/architecture.md` 仍保留已移除的意图管理（`IntentRouter` 启动流程）、不正确 provider 数量与数据库表清单，并缺少 daemon 拓扑、回合 harness、任务模式、澄清、Prompt Registry、Agents 目录、前端 store 切片等当前实现说明，难以作为架构总览入口。

## 期望

- 新增 `docs/architecture.md` 作为当前项目架构总入口，按当前代码描述：进程拓扑、crate 分层、核心运行时、协议、会话与回合引擎、任务模式、澄清、子代理、Prompt/Persona/Agents 装配、工具与审批、LLM/Rig、记忆、工作区与 Git、MCP 与技能、生命周期与概览/工作流、可观测性、前端架构、扩展点与不变量。
- 架构文档使用 Mermaid 图与表格说明主要组件与关键数据流。
- 修正 `docs/agents/architecture.md` 中已过期的事实（启动流程、provider 列表、数据库表、工具与流程说明），并双向链接到 `docs/architecture.md`。
- 更新 `docs/agents/references.md` 的文档索引，加入 `docs/architecture.md`。
- 本次仅改文档，不改运行时代码、协议、数据库与依赖。

## 非目标

- 不改写历史 PRD、设计文档与计划中的历史记录。
- 不修改代码行为、IPC 契约、数据库结构与配置格式。
- 不重写 `docs/code-notes/` 中已有代码说明。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| architecture-doc#1 | 编写 `docs/architecture.md`，修正过期架构说明并更新文档索引 | 0.5d | 无 |
