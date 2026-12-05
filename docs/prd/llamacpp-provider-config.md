---
status: approved
date: 2026-12-05
---
# 模型 Provider 配置单源化 + llamacpp — PRD

## 1. 概述

把 provider 元数据收敛到 `ProviderSpec` 单一来源，新增 `llamacpp`（覆盖 Llama 桌面 App 与 llama-server，OpenAI 兼容，默认 `http://localhost:9931/v1/chat/completions`，无需 API key）。

## 2. 目标

- 加 provider 时元数据只维护一处；`rig.rs` 按 `ClientKind` 分派。
- 旧 `config.json` 继续可读，`ModelConfig`/CRUD 签名不变。

## 3. 非目标

- 不做本地模型运行时托管 / 下载 / 进程管理 / 端口协商（MVP 仅连接外部已运行服务）。
- 不改 `ModelConfig` 字段与 `schema_version`。
- 不改既有 provider 的默认 URL 与 `requires_api_key` 语义（新增 `llamacpp=false` 除外）。

设计见 `docs/design/2026-12-05-llamacpp-provider-config-design.md`，实施计划见 `docs/plans/2026-12-05-llamacpp-provider-config.md`。
