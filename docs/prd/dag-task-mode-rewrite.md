---
status: approved
date: 2026-12-16
---
# DAG 任务模式重写（基于 TurnHarness）— PRD

## 1. 概述

恢复会话三档任务模式 `auto / todo / dag`，把此前误删的 DAG 任务能力按原产品语义重新加回。实现**不恢复**已删除的旧链路（`ExecutionRuntime` / `orchestrator` / `workers` / `TaskGraph` / `TurnDagRunner`），全部基于当前 `TurnHarness` / `ToolLoop` 重写。

设计见 `docs/superpowers/specs/2026-12-16-dag-task-mode-rewrite-design.md`。

## 2. 背景与问题

`unified-turn-harness` 收敛任务模式时，把 `TaskMode::Dag`、`plan_dag` 工具、DAG 调度执行、`task_protocol.dag` 提示片段与前端 DAG 视图一并删除；会话历史中的 `dag` 也被降级解析为 `todo`。这超出了统一执行链路的必要范围，导致复杂可并行任务失去按依赖图调度的能力。

## 3. 目标 / 非目标

**目标**

- 恢复三档模式与 `plan_dag` 工具契约（参数结构、校验规则、回合锁定、`kind:"dag"` 载荷）。
- 在当前 `TurnHarness` 上重写 DAG 调度：依赖就绪、只读角色并发、写角色串行、角色工具收窄与角色提示、上游结论注入、失败阻断下游、支持父 future drop 中止。
- 恢复前端三档切换与 DAG 面板；节点进度落库并经 `task_state_updated` 推送。
- 历史 `dag` 会话按 `dag` 解析，不再降级。

**非目标**

- 不恢复旧 `orchestrator` / `workers` / `TaskGraph` 等代码。
- 不新增用户可见取消按钮或取消 RPC；不新增节点子会话，不向父会话推节点流式事件。
- 不改既有 RPC/事件名与数据结构。

## 4. 验收标准

1. `TaskMode` 支持 `auto / todo / dag`，`parse("dag")` 返回 `Dag`；`task_protocol` 与提示词包含 dag 片段；`auto` 暴露 `todo_write` 与 `plan_dag`，`todo` / `dag` 各暴露对应单个工具。
2. `plan_dag` 校验空图/空 id/重复 id/未知依赖/自依赖/自环/环并失败关闭；锁定后与 `todo_write` 双向互斥；校验失败不落库、不锁定。
3. `DagRunner` 按依赖调度：只读节点并发、写/未知/主角色节点串行，未知角色回退默认角色并告警；节点输入只含角色提示、图 rationale、指令与直接上游结果；节点不建子会话、不推流。
4. 节点失败阻断未开始下游并返回工具错误；同回合可重规划；父 future drop 中止运行中节点任务；状态与结果按 `truncate_chars` 截断并落库推送。
5. 前端三档切换与 DAG 面板渲染节点、依赖与状态；会话恢复读取 dag 载荷。
6. `cargo make rust-test`、`cargo make ui-test`、`cargo make ui-typecheck`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check` 通过。
