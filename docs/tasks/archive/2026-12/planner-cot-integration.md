---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: planner-cot-integration
verified: a153e2b
completed: 2026-12-08
---
# Thinker 5 步 COT 接入 planner

需求见 PRD 的 FR-5.4；change 见 `openspec/changes/planner-cot-integration/`。

## 完成内容

- `workers/thinker.rs` 拆出 `pub(crate) const COT_STEPS`（仅 5 个阶段），`cot_system_prompt()` 用它拼装 Thinker 系统提示，保留「输出最终分析」要求。
- `build_planner_prompt` 新增 `## Reasoning Checklist`，引用同一份 `COT_STEPS`，并明确要求内部推理、不输出这些步骤。
- 补测试：规划提示包含 `[STEP 1: Problem Analysis]` 与 `[STEP 5: Execution Plan]`、含「Do not output them」。

## 验证

- `cargo make ci` exit 0；`cargo test -p agent-engine` 172 passed / 0 failed。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
