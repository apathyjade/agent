---
type: task
status: 待验收
req: "[[prd/execution-turn-budget-batching]]"
id: execution-turn-budget-batching#1
change: execution-turn-budget-batching
verified: 09e3937
---
# 共享 DAG 回合预算并按批输出工具调用

DAG 整图共享 `HarnessBudget.total_turns` 预算，段与节点按真实模型回合计费，执行提示词要求独立工具调用同轮合并发出；不改变默认预算与段/续跑规则。
