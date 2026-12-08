---
type: task
status: 已完成
req: "[[prd/thinking-chain-and-multi-agent]]"
change: deep-observability
verified: 5a34194
completed: 2026-12-08
---
# 可观测性：阶段标记、推理理由展示与降级提示

需求见 PRD 的 FR-8.1–FR-8.3；change 见 `openspec/changes/deep-observability/`。

## 完成内容

- 后端阶段：
  - `run_deep_turn` 规划前发 `planning`，拿到计划后回 `deep_think`；
  - 运行时 `execute_step` 识别 `step_verify` 并发 `verifying`，顺序路径与 DAG 路径共用；
  - `OrchestrationPhase` 增加 `Verifying`，event bridge 映射为 `verifying`。
- 降级标记：deep 降级到 fast 时发 `execution_log`（`level=warn`、`step=degradation`、message 含原因）；前端 `addExecutionLog` 会把它追加为聊天里的可见消息，不再静默。
- 前端：
  - `ExecutionPlan` 类型补 `rationale?`；
  - `PlanTimeline` 在有理据时渲染可折叠「拆解理由」（默认折叠）；
  - 阶段文案抽到 `phaseLabel.ts`，补 `planning` / `deep_think` / `verifying`，未知阶段回落「处理中...」；
  - ChatArea 两处阶段渲染改为共用 `phaseLabel`。
- 清理：删除未挂载的 `ThinkingPanel.tsx`、`ExecutionLogPanel.tsx`（旧编排路径遗留，零引用）。

## 验证

- `cargo make ci` exit 0；`cargo test -p agent-engine` 171 passed / 0 failed。
- `cargo make ui-typecheck` exit 0；`cargo make ui-test` 139 passed / 26 files。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
