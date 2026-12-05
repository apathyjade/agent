---
status: approved
date: 2026-12-05
---
# Provider 凭证与模型解耦 — PRD

## 概述
provider 只配置 `api_key` + `base_url`；模型从 provider 的 `/models` 拉取缓存，会话里选 `(provider, model)`。非聊天模型走「显式→默认→提示」回退链。

## 目标
- 设置页不再挑选/启用模型，凭证按 provider 单份存储。
- 旧 `config.json` 与会话无损迁移。

## 非目标
- 不做本地运行时托管 / 模型下载；不改聊天主流程优先级语义。

设计见 `docs/design/2026-12-05-provider-model-decoupling-design.md`，计划见 `docs/plans/2026-12-05-provider-model-decoupling.md`。
