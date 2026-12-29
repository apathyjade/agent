---
type: task
status: 已归档
req: "[[prd/local-engine-embedding]]"
id: local-engine-embedding#4
change: engine-sdk
verified: 4dd92fe
completed: 2026-12-29
dep: [local-engine-embedding#2, local-engine-embedding#3]
---
# 本机引擎 SDK 与工作区/会话便捷调用

关联 PRD：[[prd/local-engine-embedding]]。

## 范围

- 新增 `crates/sdk`（`agent-sdk`）：连接、`open_workspace`、`create_session`、`TurnHandle`、事件订阅补发、审批/澄清回应与取消。
- 更新架构文档 crate 表与示例。

## 验证

- SDK 集成/单测、`cargo make ci`、`cargo make docs-check` 通过。
