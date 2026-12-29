---
status: approved
date: 2026-12-29
---
# 校对 docs/architecture.md 与当前代码一致性

## 问题

`docs/architecture.md` 经过主架构重构与 SDK / daemon 生命周期 / 审批无限等待等变更后，仍可能残留过期描述、错误字段/路径/方法名或遗漏的新模块，需要对照当前代码做一次系统校对。

## 期望

- 逐章核对 `docs/architecture.md` 中的 crate 职责、启动流程、连接语义、回合与 Harness、工具、记忆、数据库、事件主题、RPC 方法域、前端结构等描述与当前代码一致。
- 修正过期、错误或已删除的内容，补齐最近新增且架构层面重要的模块（如 `crates/sdk`、daemon 客户端生命周期、审批无限等待等）。
- 保持文档结构与可读性不变，不做无关重写。
- 本次仅改文档，不改运行时代码、协议、数据库与依赖。

## 非目标

- 不改写历史 PRD、设计文档与计划。
- 不修改 `docs/agents/architecture.md` 及其他架构细则（本次只校对 `docs/architecture.md`）。
- 不修改代码行为、IPC 契约、数据库结构与配置格式。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| architecture-doc-audit#1 | 校对并更新 `docs/architecture.md`，跑 `cargo make docs-check` | 0.25d | 无 |
