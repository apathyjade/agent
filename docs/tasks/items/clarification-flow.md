---
type: task
status: 待办
req: "[[prd/intent-per-turn-clarification]]"
id: clarification-flow#1
change: clarification-flow
progress: 0/8
---
# 可复用澄清流程（ask_user）

任务规划时模型可通过 `ask_user` 抛结构化问题（单选/多选 + 兜底输入），输入框上方面板作答，答案同回合回填；broker 带业务回调，可供后续其它接入方复用。

设计与计划：`docs/design/2026-12-17-clarification-flow-design.md`、`docs/plans/2026-12-17-clarification-flow.md`
