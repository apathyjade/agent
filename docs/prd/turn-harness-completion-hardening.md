---
status: approved
date: 2026-12-15
---
# 会话任务完成性与异常分支加固 PRD

## 1. 概述

在统一回合执行器（TurnHarness）基础上补齐「任务完成性判定真实、异常分支有终态、瞬时错误可恢复」三处短板，确保核心任务按目标完成且未完成时如实上报。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `on_segment` 在 closure 之后一律返回 `completed: true` | 仍有未完成待办或失败工具时谎报完成 |
| 流式收尾固定 `emit_done(..., "completed")` | 预算耗尽的半成品与真正完成无法区分 |
| `run_stream(...).await?` 等错误绕过 `emit_done` | 前端收不到终态事件 |
| 流通道异常关闭默认 `SegmentEnd::Completed` | 异常中断被当作成功结束 |
| 瞬时 provider 错误直接 Abort | 429/5xx/超时导致整回合白白失败 |
| 失败工具只给次数 | 续跑/收尾简报无法定位具体失败工具 |

## 3. 目标 / 非目标

**目标**

- 完成判定真实：待办与失败工具未清空时不得标记 `completed: true`，收尾文本列出剩余项。
- 所有异常路径有明确终态；流意外关闭按失败处理；错误在启动流之前发生也进入同一决策与终态路径。
- 对可识别的瞬时 provider 错误（408/429/5xx、超时、连接重置等）每回合至多自动重试 1 段；鉴权、参数、取消失败立即失败。
- 续跑/收尾简报携带最近失败工具摘要；预算耗尽的剩余清单包含失败工具。

**非目标**

- 不改变默认预算（12/4/40/0）与配置结构。
- 不引入前端交互改动（仅补充 `incomplete` 阶段文案）。
- 不改 `stream_chunk` 事件名与字段结构。

## 4. 验收标准

1. closure 后仍有 pending todo 或 failed tool 时 `Finish.completed == false`，收尾文本含「已完成 / 未完成」与原因。
2. 流通道无 `Done` 关闭、或 `Error` 后又有 `TurnLimitReached` 时，段结束为 `Failed`（Failed 粘性）。
3. `run_stream` 启动失败与段失败走同一 tracker 决策：瞬时错误重试一次，否则 `emit_done(failed)` 并返回错误。
4. 瞬时错误每回合至多重试 1 次；401/403/取消不重试；预算耗尽不重试。
5. 续跑简报「最近失败」包含失败工具名与摘要，收尾清单含失败工具。
6. 新增内置提示词 `session.retry` 且被注册表列出；`cargo make board-check` / `flow-check` / 定向测试 / `rust-clippy` / `ui-typecheck` 通过。

## 5. 任务拆分

| id | 任务 | 依赖 |
|----|------|------|
| turn-harness-completion-hardening#1 | 加固 TurnHarness 完成判定与异常分支 | — |
