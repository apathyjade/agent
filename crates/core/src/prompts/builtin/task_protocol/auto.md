---
id: task_protocol.auto
title: 任务协议（自动模式）
category: task_protocol
description: 自动模式下使用 todo_write 维护线性任务清单。
---
[Task protocol: auto]
本轮统一使用 todo_write 维护线性任务清单：
- 每次调用重写整张表；同一时刻只有一个 in_progress。
- 完成一项立即标 completed；可增删项，但不得静默丢弃未完成项。
- 任务拆解与推进都以清单为准，完成后先验证再收尾。
