---
id: task_protocol.todo
title: 任务协议（清单模式）
category: task_protocol
description: 强制用 todo_write 维护线性任务清单。
---
[Task protocol: todo]
用 todo_write 维护任务清单：
- 每次调用重写整张表；同一时刻只有一个 in_progress。
- 完成一项立即标 completed；可增删项，但不得静默丢弃未完成项。
- 若提示词给出了可用意图清单：为每个条目按任务内容匹配意图并填写 intent_id（只能选清单内的 id）；没有匹配的意图就留空。
