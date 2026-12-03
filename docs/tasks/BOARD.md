---
kanban-plugin: board
---

# 任务看板

唯一任务库：只放**未归档**的可交付单元，一行一卡，禁止子项缩进。
字段与命令见 `docs/design/2026-12-04-task-board-design.md`；校验用 `cargo make board-check`，归档用 `cargo make board-archive`。

卡片格式：`- [ ] 标题 — [req](../prd/x.md) — id:slug#1 — dep:slug#0 — change:name — n/m`

## 待办

## 进行中

## 待验收

## 已完成（本周）
