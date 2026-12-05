---
type: task
status: 已完成
req: "[[prd/provider-model-decoupling]]"
id: provider-model-decoupling#1
verified: ece302f
completed: 2026-12-05
---
# Provider 凭证与模型解耦

provider 只配 key+url，模型从 `/models` 拉取缓存，会话里选 `(provider, model)`，非聊天模型走「显式→默认→提示」回退链。
对应 `docs/plans/2026-12-05-provider-model-decoupling.md` 任务 1–10。
