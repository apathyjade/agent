---
type: task
status: 已归档
req: "[[prd/local-engine-embedding]]"
id: local-engine-embedding#3
change: protocol-contract
verified: eaaeaff
completed: 2026-12-29
---
# 对外协议契约文档与核心类型化

关联 PRD：[[prd/local-engine-embedding]]。

## 范围

- 新增 `docs/specs/daemon-protocol.md`。
- `agent-protocol` 错误码、事件 topic 常量、核心参数结构体；`ToolApprovalRequest` 移入 `agent-core`。
- server 核心方法结构体解析与错误码映射。

## 验证

- protocol/server 定向测试与 `cargo make docs-check` 通过。
