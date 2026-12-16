---
type: task
status: 已归档
req: "[[prd/intent-task-binding-refactor]]"
id: intent-skill-scope-axis#1
change: intent-task-binding-refactor
progress: 1/1
verified: e355992
completed: 2026-12-16
---
# 类型化意图技能收窄轴

把 `IntentScopeV1.skills` 从占位 `Value` 改为 `SkillScope{mode,selectors}`，`ResourceCatalog`/`ResolvedScope` 纳入 skills，并按 allow/deny 解析。见计划 Task 1。
