---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 实现多轮澄清

对应 FR-3：最多 3 轮，轮次由 `clarification::decide_round_with_limit` 判定，「直接做」提前结束。实现见 `crates/api/src/clarification.rs`。
