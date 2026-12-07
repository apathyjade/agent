---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: deep-verify-step
verified: 6b98553
completed: 2026-12-07
---
# 思考链增强：验证步骤与 reasoning 留痕

需求见 PRD 的 FR-5.1、FR-5.2；change 见 `openspec/changes/deep-verify-step/`。

## 完成内容

- `append_verify_step(plan, max_nodes)`：预算允许时在末尾追加 `reviewer` 角色的验证步骤，指令包含原始目标；计划为空、已存在验证步骤或会超节点预算时不追加。
- 计划带依赖边时，把所有无后继的终端步骤连到验证步骤，确保验证最后执行；无依赖边时保持数组顺序。
- `plan_deep_turn`（模板分支与 LLM 分支）、`process_goal`、`build_replan` 都在预算校验前追加，验证步骤计入 FR-4.4 节点预算。
- 验证失败不引入新机制：走 FR-4.3 的一次重规划，仍失败返回 partial。
- FR-5.1：确认 planner 的 `rationale` 只写 trace、不回填提示词（沿用 FR-3.5）；步骤间摘要沿用 FR-4.2 的 `[Upstream results]`。

## 验证

- `cargo make ci` exit 0；`cargo test -p agent-engine` 171 passed / 0 failed（新增 4 个验证步骤测试）。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
