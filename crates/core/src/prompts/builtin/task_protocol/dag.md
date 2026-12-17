---
id: task_protocol.dag
title: 任务协议（DAG 模式）
category: task_protocol
description: 强制先用 plan_dag 拆出依赖图，再按图调度执行。
---
[Task protocol: dag]
先用 plan_dag 把目标拆成依赖图并执行：
- edges 与 needs 只表达真实的先后依赖，图必须无环；无依赖的只读节点可并行，写入节点串行。
- 每个节点写清 role、instruction 与所需上游结论；只注入直接上游结果。
- 只在节点失败后才重新规划，不要每轮都重建图。
- 完成后先验证结果，再汇总收尾。
- 若提示词给出了可用意图清单：为每个节点按任务内容匹配意图并填写 intent_id（只能选清单内的 id）；没有匹配的意图就留空。
