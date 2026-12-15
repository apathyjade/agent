---
status: approved
date: 2026-12-15
---
# 统一会话执行链路（TurnHarness）PRD

## 1. 概述

把会话执行的 fast / deep / orchestrate 三套链路收敛为单一 `TurnHarness`：外层按段调度、回合内自动续跑、收尾前完成验收（closure），段执行器只保留 `ToolLoop`。设计见 `docs/superpowers/specs/2026-12-15-unified-turn-harness-design.md`。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `ToolLoop` 默认 `max_iterations=10`，Rig 到上限直接抛错 | 长任务第 10 轮工具调用后整回合失败，无续跑与收尾 |
| fast / deep / orchestrate 三套执行器并存 | 预算、失败、事件行为不一致；旧 OrchestratorAgent/TaskGraph 已不在主流程 |
| 意图分类模型 id 失配 | 拆解直接不可用，退化为零意图「普通对话」，不执行任务协议 |
| 系统提示偏通用助手 | 无持续执行、验证与未完成上报纪律 |
| shell 无默认超时、长命令残留后台进程 | 下次工具调用被占用卡死，拖垮完成度 |

## 3. 目标 / 非目标

**目标**

- 单一执行链路：每条用户回合统一走 `TurnHarness`，段执行器为 `ToolLoop`。
- 回合内自动续跑：段上限（默认 12 轮）转为检查点；总预算 40 轮 / 最多 4 段内自动续跑。
- 完成闭环：收尾前核对未完成待办与未验证的失败工具；预算耗尽也输出「已完成 / 未完成及原因」。
- 路由不降级能力：分类模型缺失回退默认模型；拆解不可用仍以完整工具与纪律执行。
- 移除旧执行器：planner / runtime / workers / dispatcher / TaskGraph / CriticAgent / `orchestrate.rs` / `plan_dag`。
- 任务模式收敛为清单（`todo_write`）；shell 超时终止进程树并返回明确错误。

**非目标**

- 不改 provider 数据驱动配置与会话 `(provider, model)` 格式。
- 不改前端既有事件契约（`stream_chunk` / `execution_log` / `task_state_updated` / `intent_resolved` / `subagent_report`）。

## 4. 验收标准

1. 构造连续超过 10 轮的脚本化工具回合时，回合不在第 10 轮失败，而是在预算内续跑并产出最终回答。
2. 到达 `total_turns` 或 `max_segments` 上限时，回合以「已完成 / 未完成项」收尾，不标记为 `failed`；仅硬错误（provider 失败、取消）才失败。
3. 待办清单存在未完成项或失败工具未验证时，收尾前追加核对段或明确列出剩余项。
4. 分类模型未配置/不存在时自动回退默认模型；拆解不可用时回合仍启用完整工具与任务协议。
5. `orchestrator` / `workers` / `dispatcher` / `orchestrate.rs` / `plan_dag` 等旧执行器移除，编译与测试通过。
6. 默认 shell 超时生效且终止整个进程树；超时返回明确错误。
7. `cargo make board-check` / `flow-check` / 相关 Rust 测试 / `ui-typecheck` 通过。
