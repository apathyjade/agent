---
type: task
status: 已归档
req: "[[prd/provider-data-driven]]"
id: provider-data-driven#1
change: provider-data-driven
verified: a360c79
completed: 2026-12-15
---
# LLM 层 provider 协议化（删除枚举，ModelConfig 扩展）

按实施计划 Task 1：`ClientKind` 序列化、删除 `ModelProvider`、`ModelConfig` 增加 `provider: String / client / headers`、`rig.rs` 按 `model.client` 分派、移除内置 `custom` 预设；先写失败测试。
