---
status: approved
date: 2026-12-15
---
# 数据驱动模型提供商配置 PRD

## 1. 概述

把模型提供商从 Rust 硬编码枚举改为数据驱动配置：内置 12 家降级为「新建时的预设模板」，用户可添加任意自定义 provider（id、协议、Base URL、API Key、Headers、模型清单及上下文窗口）。设计见 `docs/superpowers/specs/2026-12-15-provider-data-driven-design.md`。

## 2. 背景与问题

| 现状 | 问题 |
|------|------|
| `ModelProvider` 枚举 + `PROVIDER_SPECS` 硬编码 12 家 | 无法接入任意 OpenAI 兼容网关 / 自定义服务 |
| `ProviderConfig` 只有 key/base_url/enabled/缓存模型 | 协议、名称、请求头、手填模型无法配置 |
| `rig.rs` 按枚举 `spec().client` 分派 | 新增协议或自定义 provider 必须改代码 |
| 设置页固定 12 家 | 无新增/自定义入口，模型条目无法手填 |

## 3. 目标 / 非目标

**目标**

- 删除 `ModelProvider` 枚举；`ModelConfig.provider` 为 provider id 字符串，新增 `client: ClientKind` 与 `headers`。
- `ProviderConfig` 可声明 `name/client/headers`，支持自定义 provider 的完整生命周期（新建/编辑/移除）。
- 模型条目可手填 id/name/context_window；「刷新模型」采用非破坏式合并。
- 旧配置迁移到 `schema_version = 3`，不丢失凭证、地址、缓存模型与默认模型。
- Header 值与 api_key 同为只写，接口只回传 `header_keys`。

**非目标**

- 不接 models.dev、不做 provider SDK 安装。
- 不改会话 `(provider, model)` 引用格式。
- 聊天请求暂不发送自定义 headers（Rig 0.46 无 hook），仅用于 `/models` 拉取。

## 4. 验收标准

1. 旧 `config.json`（schema v2，含已存 `custom`）加载后自动迁移到 v3，key/base_url/缓存模型/默认模型不丢。
2. `list_providers` 返回预设 + 自定义条目，`header_keys` 只含 key，任何响应/日志不含 header 值。
3. 新建自定义 provider 后可手动添加模型或拉取模型；已有模型条目的 name/context_window 不被拉取覆盖。
4. 移除 provider 清理配置与 keychain；`default_model` 指向它时被清空。
5. 保存配置自动拉取失败不阻断保存，也不丢已有模型。
6. `cargo make rust-test`、`ui-typecheck`、`docs-check`、`flow-check`、`board-check` 全部通过。
