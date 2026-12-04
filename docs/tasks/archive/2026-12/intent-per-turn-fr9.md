---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 前端按回合结局渲染

对应 FR-9：删除 `requestPlan` 的 `active_plan_id` 短路，新增 `ClarifyPrompt` 与 `currentTurnOutcome` 分派，追问显示轮次并自动续轮。实现见 `crates/desktop/frontend/src/store/`、`components/session/ClarifyPrompt.tsx`。
