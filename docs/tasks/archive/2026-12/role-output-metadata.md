---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: role-output-metadata
verified: c948385
completed: 2026-12-07
---
# 角色产出 metadata 固定 schema 与上游上下文注入

需求见 PRD 的 FR-2.5；change 见 `openspec/changes/role-output-metadata/`。

## 完成内容

- `workers/output.rs`：`METADATA_SCHEMA_VERSION = "1"`、`schema_root`、`metadata_instruction`、`split_metadata`、`build_metadata`、`context_prompt`。
- metadata 形状 `{schema_version, role, <根字段>: payload}`，根字段按角色 `output_schema` 推导；缺失/非法 payload 记 warn 存 `null`。
- kernel 系统提示拼接产出约定，`SubTask.context` 渲染为 `[Upstream metadata]` + `[Summary]` 注入用户消息。
- editor/explorer/shell 透传 `KernelOutcome.metadata`，`content` 不再包含围栏块。

## 验证

- `cargo make ci` exit 0；`cargo test -p agent-engine` 152 passed / 0 failed。
- `cargo make docs-check` exit 0。
