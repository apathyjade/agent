---
type: task
status: 已归档
req: "[[prd/local-engine-embedding]]"
id: local-engine-embedding#1
change: approval-forever-wait
verified: 8f1c084
completed: 2026-12-29
---
# 审批与用户确认改为无限等待且可取消

关联 PRD：[[prd/local-engine-embedding]]；change：`openspec/changes/approval-forever-wait/`。

## 范围

- `crates/agent/src/tools/approval.rs` 移除超时、pending 记录 session 并支持取消与清理。
- `crates/api` 的 `session.cancel` 唤醒审批与澄清等待。
- 更新 `docs/agents/architecture.md` 审批语义说明。

## 验证

- 审批/澄清单测与取消清理测试通过，`cargo make rust-clippy` 通过。
