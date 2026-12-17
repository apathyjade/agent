---
status: approved
date: 2026-12-17
---
# 执行阶段共享回合预算与批量工具调用

## 1. 概述

保持现有「意图拆解 → 任务清单 → 回合执行」结构与每节点独立模型调用的调度方式不变，只减少执行阶段不必要的模型往返：DAG 整图共享一个回合预算，段预算按真实模型回合计费，并在执行提示词中要求模型把彼此独立的工具调用合并进同一次回复。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `HarnessNodeExecutor` 为每个 DAG 节点独立建 `ToolLoop`，每个节点都拿满 `per_segment_turns`（默认 40）回合上限（`crates/api/src/session.rs:2603-2624`、`crates/api/src/dag_runner.rs:139-155`） | 整图模型调用次数没有全局上界：N 个节点最坏可烧 N×40 轮；并行节点各自享有完整预算 |
| `consume_segment_stream` 的 `turns_used` 按 `tool_calls.max(1)` 计数（`crates/api/src/session.rs:2919-2922`、`:2776-2777`） | 模型同一回复里并行发出多个工具调用会被当成多个回合，批量调用反而更快耗尽预算并提前收尾 |
| 执行提示词未要求合并独立工具调用；DAG 节点输入只有目标与上游结果（`crates/api/src/dag_runner.rs:280-304`、`crates/core/src/prompts/builtin/task_protocol/common.md`） | 模型倾向逐轮发一个工具调用，工具往返和触达段上限后的续跑段界随之增多 |

## 3. 目标 / 非目标

**目标**

- DAG 整图共享回合预算：复用 `HarnessBudget.total_turns` 作为整图总回合上限；每个节点仍受 `per_segment_turns` 单节点上限约束；按实际消耗扣减，未用完的额度自动回到整图池。
- 并行就绪节点按波次公平切分当前剩余预算，切分总额不超过剩余预算；预算为 0 的节点不调用模型。
- 预算按模型实际回合计费：同一条模型回复中的多个工具调用只计 1 回合（流式段消费与 DAG 节点共用口径）。
- 执行提示词加入批量工具调用纪律：彼此独立、无先后依赖的工具调用必须在同一次回复中合并发出。
- 通过上述三点减少 HitTurnLimit 段界与自动续跑次数；不改变段预算、closure、自动续跑与收尾规则。

**非目标**

- 不合并 DAG 节点为单会话、不把工具操作预生成到 `plan_dag` schema、不改「每个节点一次模型调用」的结构。
- 不改变默认预算配置（`per_segment_turns=40`、`max_segments=5`、`total_turns=200`、`wall_time_limit_secs=0`），不新增配置项。
- 不改变意图拆解 / 路由链路、前端展示与任务模式协议语义。

## 4. 验收标准

1. DAG 整图累计回合不超过 `HarnessBudget.total_turns`；单节点不超过 `per_segment_turns`；并行波次按剩余预算均分（余数依次分给靠前节点），预算不足时节点不调用模型。
2. 预算耗尽时剩余 `Pending` 节点标记为 `Skipped`，返回的失败摘要明确包含预算耗尽原因，不得谎报完成。
3. `NodeExecutor::execute` 接收本次调用的 `max_turns` 并返回模型实际使用的回合数；`HarnessNodeExecutor` 从 `TurnOutcome.messages` 统计 assistant 消息数，至少为 1、不超过 `max_turns`。
4. 流式段消费按模型回复轮次计 `turns_used`：一次回复含多个 `ToolCall`/`ToolResult` 只算 1 回合；`HitTurnLimit` 仍按本段生效上限计费。
5. `task_protocol/common.md` 与 DAG 节点输入（`node_input`）包含「独立无依赖工具调用同轮合并发出」的要求。
6. 新增单测覆盖：整图共享预算、并行波次切分、预算耗尽摘要、回合计数状态机、节点预算参数生效。定向测试、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check` 通过。

## 5. 任务拆分

| id | 任务 | 预估 | 依赖 |
|----|------|------|------|
| execution-turn-budget-batching#1 | 实现 DAG 整图共享回合预算、按模型回合计费与批量工具调用提示 | 中 | — |
