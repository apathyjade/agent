---
id: task_protocol.auto
title: 任务协议（自动模式）
category: task_protocol
description: 由模型在 todo_write 与 plan_dag 之间选择一种任务表示。
---
[Task protocol: auto]
为本轮用户任务选择一种任务表示：
- todo_write：单线推进、可边做边改、独立子任务 < 2。
- plan_dag：≥ 2 个可独立推进的子任务，或 ≥ 3 个文件，或 ≥ 2 类角色可并发。
规则：只用一种；首次任务工具调用后本轮锁定；拿不准用 todo_write。
