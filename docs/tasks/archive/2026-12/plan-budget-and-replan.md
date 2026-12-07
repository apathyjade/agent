---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: plan-budget-and-replan
verified: 8b24a33
completed: 2026-12-07
---
# 计划预算与一次性失败重规划

需求见 PRD 的 FR-4.3、FR-4.4；change 见 `openspec/changes/plan-budget-and-replan/`。

## 完成内容

- `PlanBudget { max_nodes: 5, max_replans: 1, max_llm_calls: Some(12) }` + `check`：节点超限或 LLM 型步骤（AgentTask/LlmCall）+1 次规划调用超限即拒绝。
- `plan_deep_turn`：模板计划与 LLM 计划生成后都校验预算，超限返回错误，走既有 `deep_failure_action(false)` 降级 fast。
- `process_goal`：执行前校验，超限返回 `AppError::Orchestrator`。
- `ExecutionRuntime::run` 包装 `run_once`：
  - 失败且非取消时，用「原始目标 + 已完成摘要 + 失败原因」重规划一次；
  - 新计划先过预算再执行；取消、`max_replans=0` 或已用过重规划槽位时短路；
  - 重规划成功合并前后两段已完成步骤；再次失败返回首次 `PlanFailure`（partial）。
- 新增 `with_budget` 供调用方覆盖默认预算。

## 验证

- `cargo make ci` exit 0；`cargo test -p agent-engine` 167 passed / 0 failed。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
