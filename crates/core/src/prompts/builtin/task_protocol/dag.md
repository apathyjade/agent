---
id: task_protocol.dag
title: 任务协议（DAG 模式）
category: task_protocol
description: 强制用 plan_dag 把目标拆成依赖图。
---
[Task protocol: dag]
动手前用 plan_dag 把目标拆成图：
- edges 只表达真实的数据/顺序依赖，无环。
- 只读节点可并行，写节点串行（除非按工作区分区）。
- 每个节点写清 role、instruction、需要哪些上游结论。
- 节点失败才重规划，不要每轮重建图。
