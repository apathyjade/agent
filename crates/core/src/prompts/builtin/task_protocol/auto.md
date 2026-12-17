---
id: task_protocol.auto
title: 任务协议（自动模式）
category: task_protocol
description: 自动模式下由模型在 todo_write 与 plan_dag 中选择一种。
---
[Task protocol: auto]
由你选择本轮唯一的任务表示方式：
- 可独立推进的子任务 ≥2、涉及 ≥3 个文件或可并发角色 ≥2 时，用 plan_dag 拆出依赖图。
- 其余情况用 todo_write 维护线性任务清单。
- 两者只用一种；首次调用任一工具即锁定本轮模式，之后不得切换。
- 拿不准时优先用 todo_write。
- 若提示词给出了可用意图清单：为 todo_write 条目 / plan_dag 节点按任务内容匹配意图并填写 intent_id（只能选清单内的 id）；没有匹配的意图就留空。
