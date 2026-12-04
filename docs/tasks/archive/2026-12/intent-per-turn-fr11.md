---
type: task
status: 已归档
req: "[[prd/intent-per-turn-clarification]]"
verified: 324bfca
completed: 2026-12-04
---
# 支持澄清并发与恢复

对应 FR-11：澄清状态落 `clarification_sessions` + `latest_pending`，24h 过期清理，重启后仍可续轮。实现见 `crates/api/src/clarification.rs`、`crates/core/src/db/`。
