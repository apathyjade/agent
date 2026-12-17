---
status: approved
date: 2026-12-18
---
# OpenCode Go Provider 接入 — PRD

## 1. 概述

新增内置 `opencode-go` provider。OpenCode Go 网关（`https://opencode.ai/inference/go`）要求每个请求携带 `x-opencode-session` 头，缺失即返回 `400 MissingSessionID`；Rig 0.46 的原生 OpenCode Go 模板会自动发送该头。本期做最小接入：provider 预设 + 原生 client 构建，保证请求可用。

## 2. 目标

- `ClientKind::OpenCodeGo`（serde 名 `opencode-go`）+ `PROVIDER_SPECS` 预设，前端 provider 列表可直接选择。
- `rig.rs` 用 `rig::providers::opencode::go_new(api_key).completion(model_id)` 构建，请求带会话头，不再 400。
- 前端协议下拉包含 `opencode-go`，CSP `connect-src` 放行 `https://opencode.ai`。

## 3. 非目标

- 不改会话 ID 透传（`GenerationOptions::cache_key`）：Rig 每请求自建会话 ID，请求可用但同一对话不复用提示缓存，留作后续任务。
- 不做 OpenCode Zen（`opencode`）provider，不托管订阅/计费。

## 4. 任务拆分

| id | 任务 | 预估 | 依赖 |
|----|------|------|------|
| opencode-go-provider#1 | OpenCode Go provider 预设与原生 client 构建 | S | - |
