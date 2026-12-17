---
status: approved
date: 2026-12-17
---
# 移除前置意图拆解与执行计划 PRD

## 概述

删除每回合发送前的意图拆解、执行计划确认卡、计划时间线与执行状态栏，以及由拆解驱动的按意图作用域下发。保留会话绑定的意图领域、意图列表注入提示词与 `intent_id` 打标链，供后续「任务下发时按意图标签读取绑定资源」使用。

设计见 `docs/superpowers/specs/2026-12-17-remove-pre-turn-intent-plan-design.md`，实施计划见 `docs/superpowers/plans/2026-12-17-remove-pre-turn-intent-plan.md`。

## 背景与问题

| 现状 | 问题 |
|------|------|
| 每条消息先调用一次 LLM 拆解意图，弹计划确认卡 | 简单消息只拆出 1-2 步，确认卡与时间线接近噪音 |
| 确认后的计划并非逐步调度 | 只是把步骤拼进提示词，交给统一回合执行器 |
| 真正的拆解与并发执行在 `todo_write` / `plan_dag` | 意图计划与任务面板职责重叠 |
| 拆解还决定工具/MCP/skills/模型作用域 | 用户确认不需要该能力，后续改用任务级意图标签 |

## 目标

- 删除前置意图判断与执行计划整条链（api / server / protocol / 前端 / core 存储 / agent 类型）。
- 删除按意图收窄的工具、MCP、skills、模型与迭代上限。
- 保留意图领域绑定、意图列表注入与 `intent_id` 打标。

## 非目标

- 不清理旧多 agent 编排器（`TaskGraph` / `Dispatcher` / `CriticAgent`）。
- 不改 `plan_dag`、`todo_write`、`TaskMode` 与任务执行器。
- 不改意图库与意图领域管理。
- 不实现任务下发时读取意图绑定资源。

## 验收标准

- 发消息不再有前置拆解调用、确认卡、计划时间线与状态栏。
- 未绑定意图领域的会话可正常聊天，不注入打标块。
- 已绑定领域的会话中，todo/DAG 条目仍可带合法 `intent_id`。
- 旧库升级后会话与消息不丢，计划表与两列被删除。
- `cargo make ci`、`docs-check`、`board-check`、`flow-check` 通过。
