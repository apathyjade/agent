---
status: approved
date: 2026-12-17
---
# 未完成任务清单自动续跑与新会话状态隔离

## 1. 概述

会话任务清单仍有 `pending` / `in_progress` 项时，TurnHarness 在 closure 核对段之后应继续在预算内自动续跑，而不是立即停步；新建会话或返回欢迎页时必须清空上一会话的 `taskState`，避免旧清单挂到新会话。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| closure 核对段之后仍有剩余待办，直接 `Finish.completed = false` 停步 | 任务清单未处理完，会话不再自动续跑，用户只看到「可回复继续」 |
| `newChat` / `createSession` 未重置 `taskState` | 新会话界面残留上一会话的任务清单 |

## 3. 目标 / 非目标

**目标**

- closure 之后仍有未完成待办或失败工具且预算未耗尽时返回 `Continue` 自动续跑；预算耗尽仍诚实收尾并列出剩余项。
- `newChat` 与 `createSession` 将 `taskState` 置空。

**非目标**

- 不改变默认预算（12/4/40/0）、closure 单次核对语义与收尾文案。

## 4. 验收标准

1. 默认预算下 closure 后连续段仍有待办时返回 `Continue`，第 4 段收尾 `completed = false` 并列出未完成项。
2. 前端 `newChat` / `createSession` 后 `taskState === null`。
3. 定向测试、`cargo make docs-check` 通过。

## 5. 任务拆分

| id | 任务 | 依赖 |
|----|------|------|
| pending-todo-session-isolation#1 | 清单续跑与新会话任务状态隔离 | — |
