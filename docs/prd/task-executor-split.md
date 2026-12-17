---
status: approved
date: 2026-12-17
---
# 任务执行器拆分（todo / dag 两个独立执行器）

## 1. 概述

任务计划（`todo_write` 线性清单 / `plan_dag` 依赖图）一旦产出，由对应执行器执行到终态，主模型不再在循环里逐项处理。两种任务保留各自调度逻辑，共享节点执行、状态持久化与事件。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `todo_write` 只落库，靠 `turn_harness` 续跑判据推进 | 没有独立执行器；执行逻辑隐式、不可控 |
| `plan_dag` 有独立 `DagRunner` | 与 todo 两套逻辑、两种接口 |
| 节点回合与主回合共用工具注册表 | 节点内可调任务工具，递归嵌套执行 |

## 3. 目标 / 非目标

**目标**

- 统一 `TaskExecutor` 接口，`TodoExecutor` / `DagExecutor` 各自实现。
- 共享 `TaskNodeExecutor`（隔离节点回合）；分离调度（线性 vs 依赖图）。
- 节点回合屏蔽任务工具，防嵌套。

**非目标**

- 不改 `intent_plan`（执行计划）执行器。
- 不做节点输出实时流式展示。
- 不改 DAG 并发与依赖语义。

## 4. 验收标准

1. `todo_write` 落库后由执行器顺序执行全部项，工具结果返回执行摘要；某项失败即停，剩余项保持 pending。
2. `plan_dag` 行为与现在一致（节点并发、下游跳过、汇总截断）。
3. 两种任务的状态变更都经 `TaskStateStore` 落库并触发 `task_state_updated`。
4. 节点回合的工具集不含 `todo_write` / `plan_dag`。
5. `turn_harness` 不再因 pending todo 续跑主循环；收尾提示仍列出未完成项。
6. 定向测试、`cargo make rust-clippy`、`cargo make docs-check` 通过。
