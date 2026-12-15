---
type: task
status: 已归档
req: "[[prd/provider-data-driven]]"
id: provider-data-driven#2
dep: [provider-data-driven#1]
change: provider-data-driven
verified: a360c79
completed: 2026-12-15
---
# 配置结构与 schema v3 迁移

按实施计划 Task 2：`ProviderConfig` 增加 `name/client/headers` 与 `resolved_client/display_name`，`migrate_config` v2→v3 幂等，`resolved_model_configs`、`build_model_config`、`state.rs` 投影更新；先写失败测试。
