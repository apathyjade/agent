# 统一会话执行链路（TurnHarness）设计

> 日期：2026-12-15
> 状态：待评审
> 关联：会话完成度优化、provider 数据驱动改造（435930a）

## 1. 背景与问题

最近一次真实会话（「使项目运行起来，解决碰到的问题」，fast 路径，`deepseek-flash`）在第 10 轮工具调用后失败：
`fast streaming failed: reached the max turns limit of 10`。直接原因与结构性缺陷：

1. **轮次硬截断**：`ToolLoop` 默认 `max_iterations=10`，Rig 工具循环到达上限直接抛错，`execute_fast_streaming` 收到错误即 `emit_done "failed"`，没有续跑、没有收尾总结。
2. **执行链路三套并存**：fast 用 `ToolLoop`（Rig 内循环）；deep/orchestrate 用 `LlmPlanner → ExecutionPlan → ExecutionRuntime` + workers（worker 内又复用 `ToolLoop`）；另有旧 `OrchestratorAgent + TaskGraph + CriticAgent` 与独立 `orchestrate.rs` 入口。语义、预算、失败行为各自实现，行为不可预期。
3. **意图路由退化**：`intent.classifier_model_id` 指向已不存在的模型时解析失败，整轮退化为零意图「普通对话」，跳过脚手架与任务协议；路由路径直接落 fast 默认 10 轮。
4. **缺少完成闭环**：系统提示只有通用助手描述，无编码代理的「持续执行 / 验证 / 未完成如实列出」纪律；收尾前不校验待办与验证状态。
5. **工具层拖累**：shell 超时未终止子进程树，残留服务占端口/句柄，导致下一次 shell 卡 545s，进一步耗尽轮次与时间。

## 2. 目标与非目标

### 目标

- **单一执行链路**：每个用户回合只有一套工具循环（harness 外层 + `ToolLoop` 段执行器），fast/deep/orchestrate 不再有独立执行器。
- **回合内自动续跑**：段预算到达上限不是错误，而是检查点；在总预算内自动续跑直至模型明确完成或预算耗尽。
- **完成闭环**：收尾前做 closure 核对（未完成待办 / 未验证的失败工具 / 验收标准），预算耗尽也给出带未完成清单的诚实收尾。
- **路由不降级能力**：意图拆解模型缺失时回退默认模型；拆解不可用只丢意图元数据，不影响执行能力。
- **清理旧执行器**：移除 planner / runtime / workers / dispatcher / TaskGraph / CriticAgent / `orchestrate.rs` / `plan_dag` 等旧链路。

### 非目标

- 不改 provider 数据驱动模型与 `(provider, model)` 格式。
- 不改前端既有事件契约（`stream_chunk` / `execution_log` / `task_state_updated` / `intent_resolved` / `subagent_report`）。
- 不引入外部 agent 框架或新的调度服务。

## 3. 目标架构

```
send_message(_stream)
  └─ prepare_turn（历史、模型、工具、提示、任务状态、意图元数据）
       └─ TurnHarness::run
            ├─ 段循环：ToolLoop::run_stream（每段预算 per_segment_turns）
            │    ├─ 正常停止 ──┐
            │    ├─ 到达段上限 ─┤→ closure 检查
            │    └─ 硬错误 ─────┘
            │         ├─ 可续跑且总预算剩余 → 生成续跑简报 → 下一段
            │         ├─ closure 不满足 → 追加验证/收尾段
            │         └─ 完成或预算耗尽 → 最终收尾文本（完成/未完成清单）
            └─ emit：stream_chunk / execution_log / done
```

### 3.1 `TurnHarness`（`crates/api/src/turn_harness.rs`）

- 输入：`PreparedTurn` + `HarnessBudget` + 工具/模型/提示依赖。
- 负责：段循环调度、预算计数（总轮次、段数、耗时）、续跑简报生成、closure 判定、最终收尾、事件发射。
- 结果：`TurnOutcome`（最终文本 + 完成状态 + 剩余项），`send_message` 与 `send_message_stream` 共用同一实现。

### 3.2 段执行器 `ToolLoop`

- 保持 `crates/agent/src/fast_loop.rs` 的 `ToolLoop` 作为段执行器，但移除「到上限即错误」语义：
  - `crates/llm` / `crates/agent` 层把 Rig 的 `reached the max turns limit of N` 映射为结构化结果 `SegmentEnd::TurnLimitReached`（优先按 Rig 错误变体/类型映射，不依赖散落字符串匹配）。
  - 每段使用 `with_max_iterations(per_segment_turns)`（默认 12）。
- 段之间保持同一会话上下文：传入累积历史 + 续跑简报；简报包含：原始目标、已完成摘要、待办/未完成项、最近工具结果与失败、剩余预算。

### 3.3 预算与续跑

配置项（`crates/api/src/config.rs`，默认值）：

| 字段 | 默认 | 说明 |
|------|------|------|
| `per_segment_turns` | 12 | 单段工具轮次上限，到达即检查点 |
| `max_segments` | 4 | 续跑段数上限 |
| `total_turns` | 40 | 回合总轮次上限 |
| `wall_time_limit_secs` | 0（不限制） | 可选总耗时上限 |

- 续跑触发：段以 `TurnLimitReached` 结束且总预算未耗尽；或模型正常停止但 closure 不满足（最多 1 次强制核对段）。
- 预算耗尽收尾：不标记 `failed`，输出「已完成 / 未完成及原因 / 建议下一步」。
- 硬错误（provider 不可用且重试失败、取消）：才 `failed`，并保留已完成摘要。
- 每次续跑写一条 `execution_log`（如「续跑 2/4：剩余 3 项待办」），并通过 `stream_chunk` phase 通知前端。

### 3.4 完成闭环（Closure）

- 回合状态（目标、验收标准、待办清单、段计数、预算用量、验证证据）持久化到回合日志/会话任务状态，支持断点与重启后展示。
- 收尾前判定：
  1. 待办清单存在 `pending`/`in_progress` 项 → 不直接收尾，追加核对段（或提示模型明确列出未完成项）。
  2. 本回合有失败工具调用且之后无成功验证/修复 → 追加验证段或列入未完成项。
  3. 模型显式声明完成且无上述情况 → 直接收尾。
- 最终文本必须包含完成清单；未完成时列明剩余项与原因。

### 3.5 路由与意图

- `resolve_turn_intents`：`classifier_model_id` 解析失败（模型不存在/未配置）时回退 `default_model` 并记 warn。
- 意图拆解不可用：保留零意图元数据，但不降级执行链路——仍以完整工具集 + 完成纪律提示进入 harness；不再区分「普通对话」执行路径。
- 删除 `PathSelection::Fast/Deep/Orchestrate` 分派；路由结果仅作为提示/任务建议（如复杂任务建议先 `todo_write`），执行统一走 harness。

### 3.6 任务模式收敛

- 保留 `todo_write` 作为任务清单工具（auto 锁 todo / todo 手动）。
- 移除 `plan_dag` 工具、`TaskMode::Dag` 调度执行（`TurnDagRunner`、`ExecutionRuntime` 调用）；`TaskMode::Dag` 配置值降级为 `todo` 或标记兼容读取，避免旧会话报错。前端 DAG 视图保留只读兼容或按计划阶段同步简化。
- 任务协议提示更新：`common.md` 强调持续执行、验证、完成标准与未完成上报；移除 `dag.md` 引用。

### 3.7 提示词

- `crates/core/src/prompts/builtin/session/default.md`：升级为编码代理身份，含持续执行纪律（不因一次探索停止、失败先诊断再修）、验证要求（改动后必须构建/测试/运行验证）、完成标准（目标全部满足且证据齐全才算完成）、未完成如实列出、工具使用与平台注意（PowerShell 兼容、长命令超时处理）。
- 新增 `session/continuation.md`（续跑简报模板）与 `session/closure.md`（收尾核对模板）。
- `task_protocol/common.md` 同步补强；删除 planner/worker 相关提示文件。

### 3.8 工具层硬化

- shell 工具超时：终止整个子进程树（Windows Job Object 或等效 `taskkill /T /F` 封装），立即返回超时错误并附提示；不得残留后台进程阻塞后续调用。
- 修正 + 补充 shell 超时进程树清理测试（Windows）。

## 4. 移除清单（实现计划阶段按引用图核实）

- `crates/agent/src/orchestrator/`（planner、runtime、plan_types、agent、dispatcher、task_graph、critic、event_bridge 等）
- `crates/agent/src/workers/` 及 `WorkerKind` / `Dispatcher` 注册（`crates/api/src/state.rs`）
- `crates/api/src/orchestrate.rs` 及对应命令/入口
- `crates/api/src/intent_plan.rs` 中依赖 ExecutionRuntime 的执行路径（若保留计划预览，改为纯文本提示增强）
- `crates/agent/src/tools/plan_dag.rs` 与 `TurnDagRunner`（`crates/api/src/task_runtime.rs`）
- `crates/api/src/session.rs` 中 `execute_fast_*` / `execute_deep_*` / `run_deep_turn` / `plan_deep_turn` / `spawn_progress_forwarder` / 升级降级分支
- 相关提示文件（planner/system.md、worker 提示等）、测试与前端 plan_progress 消费（保留事件处理兼容即可）

## 5. 实施阶段

1. **阶段一：Harness 骨架 + 单循环**
   - ToolLoop 段上限结构化结果；`TurnHarness` 段循环/预算/续跑简报/closure；统一 send_message(_stream) 走 harness；预算配置。
   - 意图分类模型回退与「拆解不可用不降级」；系统提示 + continuation/closure 模板；shell 超时进程树清理。
   - TDD 覆盖：段上限续跑、预算耗尽收尾、closure 追加验证、意图回退、shell 超时。
2. **阶段二：清理多执行器**
   - 移除 deep/orchestrate 执行分支与旧 orchestrator/workers/dispatcher/task graph/orchestrate.rs/plan_dag；任务模式收敛；提示文件与测试清理；前端契约校验。
3. **阶段三：状态持久化与可观测**
   - 回合状态持久化与展示、续跑进度事件、文档与看板归档。

## 6. 验证方式

- Rust 单测：harness（scripted provider 模拟段上限、预算耗尽、closure、续跑简报）、意图模型回退、ToolLoop 结构化结果、shell 超时进程树清理、任务模式兼容。
- `cargo make rust-check` / `rust-clippy` / `rust-test`；`cargo make ui-typecheck` / `ui-test`（事件契约未变）。
- 手工复现：对测试仓库发送「使项目运行起来，解决碰到的问题」，确认超过 10 轮仍能续跑并输出完成/未完成清单；重启 daemon 后验证。
