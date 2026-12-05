---
type: task

status: 已完成
completed: 2026-12-05
req: "[[prd/intent-per-turn-clarification]]"
change: intent-turn-binding
verified: 1f5263a
---
# llm 工具调用通道与分类器

`ProviderBox::call_tool` + `RigProvider` 强制 `ToolChoice::Specific`；分类器改用 `bind_turn_intent` 工具，含候选校验与降级。见 `docs/plans/2026-12-05-intent-tool-binding.md`。
