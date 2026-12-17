---
type: task
status: 已归档
req: "[[prd/opencode-go-provider]]"
id: opencode-go-provider#1
change: opencode-go-provider
verified: 3e6c211
completed: 2026-12-18
---
# 接入 OpenCode Go provider

`ClientKind::OpenCodeGo`（serde `opencode-go`）+ `PROVIDER_SPECS` 预设；`rig.rs` 用 `opencode::go_new(api_key).completion(model_id)` 构建，修复 `400 MissingSessionID`；会话 ID 经 `ProviderBox` 透传为 `GenerationOptions::cache_key`，同一对话复用提示缓存；前端协议选项/颜色/提示与 CSP `connect-src https://opencode.ai`；architecture 文档更新。
