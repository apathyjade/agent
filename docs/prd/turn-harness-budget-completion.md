---
status: approved
date: 2026-12-15
---
# 回合预算与完成判定修复 PRD

## 1. 概述

修复统一回合执行器（TurnHarness）在预算边界上把「已完成」误判为「未完成」的问题，并让 `total_turns` 真正约束最后一段的轮次上限。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `on_segment` 先判断 `budget_exhausted`，再判断本段是否完成 | 第 N 段（N=max_segments 或累计回合达到 total_turns）真正完成时仍返回 `completed: false`，收尾文本兜底为「任务未完全验证 / 原因：回合或时间预算已耗尽」 |
| 每段固定用 `per_segment_turns` 构建 ToolLoop | `max_segments × per_segment_turns`（4×12=48）大于 `total_turns`（40），最后一段仍按满 12 回合运行 |

## 3. 目标 / 非目标

**目标**

- 段正常完成（`SegmentEnd::Completed`）且无剩余待办/失败工具时，无论是否到达段数或回合预算边界，都以 `completed: true` 收尾。
- 预算耗尽仍保持未完成收尾（`completed: false`），不影响已有失败/续跑/closure 语义。
- 每段实际轮次上限按 `total_turns` 剩余量裁剪，累计回合不再超支。

**非目标**

- 不改变默认预算（12/4/40/0）与配置结构。
- 不改变 `is_transient_provider_error` 判定、closure 次数上限与收尾文本模板。

## 4. 验收标准

1. `max_segments=1` 且本段 Completed、无剩余项 → `Finish.completed == true`。
2. 前几段耗尽预算后，最后一段 Completed、无剩余项且累计回合越过 `total_turns` → `Finish.completed == true`。
3. `HitTurnLimit` 撞预算边界仍返回 `Finish.completed == false` 且收尾文本含「任务未完全验证 / 回合或时间预算已耗尽」。
4. `next_segment_turns` 不超过剩余 `total_turns`（默认预算下 36 回合后为 4），流式与非流式段循环均使用该值。
5. 定向测试、`cargo make rust-clippy`、`cargo make docs-check` 通过。

## 5. 任务拆分

| id | 任务 | 依赖 |
|----|------|------|
| turn-harness-budget-completion#1 | 修复预算判定顺序并裁剪末段轮次 | — |
