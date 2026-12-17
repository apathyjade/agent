---
type: task
status: 已归档
req: "[[prd/model-side-intent-tagging]]"
id: model-side-intent-tagging#1
change: model-side-intent-tagging
verified: b150a79
completed: 2026-12-17
---
# 去掉意图预处理，改由模型侧给任务打意图标签

按 [[prd/model-side-intent-tagging]] 与 `openspec/changes/model-side-intent-tagging/proposal.md` 执行。

- 回合流程不再调用意图路由；注入领域 + 子意图清单。
- `plan_dag` 节点 / `todo_write` 条目支持并校验 `intent_id`，任务面板展示标签。
- 单测覆盖意图上下文块、工具 `intent_id` 校验与持久化。
