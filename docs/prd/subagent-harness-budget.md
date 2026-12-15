---
status: approved
date: 2026-12-16
---
# 子代理执行轮次上限修复 PRD

## 1. 概述

修复内置子代理（explorer / runner 等）每次执行都被判为「任务未完全验证 / 回合或时间预算已耗尽」的问题。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `builtin_seeds` 把 `AgentProfile.max_rounds`（评审/重试轮数，值为 2）写入 `AgentDef.steps` | 子代理 ToolLoop 每段实际只有 2 轮 LLM 调用，正常多步任务必然 `HitTurnLimit` |
| `consume_segment_stream` 按传入的 `per_segment_turns` 计费 | 实际生效上限更小时，harness 仍按 12 回合/段累计，4 段后误判 `total_turns` 耗尽 |

## 3. 目标 / 非目标

**目标**

- 内置 agent 种子不再用 `max_rounds` 限制 ToolLoop 轮次（`steps: None`），由 harness 预算约束；文件定义显式声明的 `steps` / `execution.max_iterations` 仍生效。
- harness 计费/简报使用每段实际生效的轮次上限。

**非目标**

- 不改变默认 harness 预算（12/4/40/0）与显式 agent 定义格式。

## 4. 验收标准

1. 内置角色定义 `steps` 为空。
2. 子代理段结束时 `turns_used` 不超过实际生效上限；显式声明的 `steps` 仍会收紧 ToolLoop。
3. 定向测试、`cargo make rust-clippy`、`cargo make docs-check` 通过。

## 5. 任务拆分

| id | 任务 | 依赖 |
|----|------|------|
| subagent-harness-budget#1 | 修复内置子代理轮次上限与段计费 | — |
