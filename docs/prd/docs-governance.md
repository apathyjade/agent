---
status: approved
date: 2026-12-29
---
# 过时文档修订与流程留痕 PRD

## 背景

多份 PRD/设计/计划与当前代码不一致（thinking-chain、persona、MCP V3 基线、旧路径与选项），且部分方向缺少任务卡/OpenSpec 留痕。

## 目标

- 按当前代码修订或标注过时文档，避免按旧文档施工。
- 补齐 `docs/agents/business.md` 的运行时/工具链域。
- 为本次方向补齐任务卡与 change 留痕。

## 非目标

- 不改运行时代码、IPC、数据库与依赖。
- 不删除历史文档，只标注失效或修订内容。

## 验收标准

1. 列出的过时文档均完成修订/失效标注。
2. `business.md` 覆盖运行时/工具链域。
3. 相关任务卡与 change 可通过 `cargo make docs-check`。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| docs-governance#1 | 修订过时文档并补齐流程留痕 | 0.5d | 无 |
