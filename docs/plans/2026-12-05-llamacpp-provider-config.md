# 模型 Provider 配置单源化 + llamacpp 支持 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把 provider 元数据收敛到单一 `ProviderSpec` 表，重构 `ModelProvider`/`rig`/`api/provider` 去重，并新增覆盖 Llama 桌面 App 与 llama-server 的 `llamacpp` provider。

**Architecture:** `crates/llm/src/catalog.rs` 新增 `ClientKind` + `ProviderSpec` + `PROVIDER_SPECS` 作为唯一事实源；`ModelProvider` 保留枚举做类型判别，但 `default_base_url`/`is_compatible_with_openai_api`/`requires_api_key` 全部委托 spec；`rig.rs` 工厂按 `spec().client` 分派（新 OpenAI 兼容 provider 无需改 rig）；`api/provider.rs` 改为遍历 `PROVIDER_SPECS`。

**Tech Stack:** Rust（`agent-llm` / `agent-api`）、Rig 0.46、React + TypeScript、Tauri 配置。

**Spec:** `docs/design/2026-12-05-llamacpp-provider-config-design.md`

## Global Constraints

- 不动 `ModelConfig` 字段、不动 CRUD 签名、不动 `config.json` 结构 / `schema_version`（新增枚举变体向后兼容）。
- 不做 llama 运行时托管 / 模型下载 / 端口协商 / 健康探测（MVP 仅连接外部 `llama-server` 或 Llama 桌面 App）。
- `llamacpp` 默认 `http://localhost:9931/v1/chat/completions`，`requires_api_key = false`，OpenAI 兼容。
- `custom` 的 `requires_api_key` 保持现状 `true`（现有 `!= "ollama" && != "lmstudio"` 语义），不得顺带改动。
- 保留 `ModelProvider` 枚举；`PROVIDER_OPTIONS` / `PROVIDER_MODELS` 最终删除。
- 注释用简体中文；`crates/desktop` 禁止 `unwrap`/`expect`（本计划新增代码在 `agent-llm`/`agent-api`，仍尽量不用）。
- 开工前按仓库流程登记看板：PRD + `docs/tasks/items/<slug>.md`（见 Task 0）。

## Review Focus

- **旧 `config.json` 兼容**：不含 `llamacpp`、字段不变的旧配置反序列化必须成功，不能因重构报错或丢字段。
- **`default_base_url` 不被改写**：所有既有 provider 的默认 URL 必须与重构前逐字一致（对比 `catalog.rs` 旧 `PROVIDER_OPTIONS`）。
- **`requires_api_key` 语义不变**：除新增 `llamacpp=false` 外，`openai/anthropic/google/groq/deepseek/zhipu/moonshot/siliconflow/custom=true`、`ollama/lmstudio=false`。
- **rig 分派等价**：每个既有 provider 仍构造出同款 Rig client（`llm_tests.rs` 现有断言通过）；`llamacpp` 归 `OpenAiCompatible`。
- **前端 provider 列表来自后端**：新增 `llamacpp` 出现在设置页下拉，颜色/提示兜底不崩（未知 id 走默认色）。

---

### Task 0: 仓库流程登记（PRD + 任务卡）

**Files:**
- Create: `docs/prd/llamacpp-provider-config.md`
- Create: `docs/tasks/items/llamacpp-provider-config.md`

**Interfaces:**
- Consumes: 已批准的设计 `docs/design/2026-12-05-llamacpp-provider-config-design.md`。
- Produces: 看板卡片与 PRD，供 `cargo make board-check` 校验。

- [ ] **Step 1: 写 PRD**

```md
---
status: approved
date: 2026-12-05
---
# 模型 Provider 配置单源化 + llamacpp — PRD

## 概述
把 provider 元数据收敛到 `ProviderSpec` 单一来源，新增 `llamacpp`（覆盖 Llama 桌面 App 与 llama-server，OpenAI 兼容，默认 9931，无需 key）。

## 目标
- 加 provider 时元数据只维护一处；rig 按 client 类型分派。
- 旧 config.json 继续可读。

## 非目标
- 不做本地模型运行时托管/下载/进程管理。
- 不改 ModelConfig 字段与 CRUD。

设计见 `docs/design/2026-12-05-llamacpp-provider-config-design.md`，计划见 `docs/plans/2026-12-05-llamacpp-provider-config.md`。
```

- [ ] **Step 2: 建任务卡**

```md
---
type: task
status: 待办
req: "[[prd/llamacpp-provider-config]]"
id: llamacpp-provider-config#1
---
# 模型 provider 配置单源化并支持 llamacpp
```

- [ ] **Step 3: 校验**

Run: `cargo make board-check`
Expected: 通过（若提示需 `change:` 才能进 `进行中`，开工时再补 OpenSpec change 并按仓库约定填写）。

---

### Task 1: 新增 `ProviderSpec` / `ClientKind` / `PROVIDER_SPECS`

**Files:**
- Modify: `crates/llm/src/catalog.rs`
- Test: 同文件 `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: 无。
- Produces:
  - `pub enum ClientKind { OpenAi, Anthropic, Gemini, Groq, DeepSeek, Moonshot, Ollama, OpenAiCompatible }`（`Copy`）
  - `pub struct ProviderSpec { pub id: &'static str, pub label: &'static str, pub default_base_url: &'static str, pub default_model: &'static str, pub models: &'static [&'static str], pub requires_api_key: bool, pub client: ClientKind }`
  - `pub const PROVIDER_SPECS: &[ProviderSpec]`
  - `impl ProviderSpec { pub fn find(id: &str) -> Option<&'static ProviderSpec> }`

- [ ] **Step 1: 写失败测试**

在 `catalog.rs` 末尾加：

```rust
#[cfg(test)]
mod spec_tests {
    use super::*;

    #[test]
    fn spec_ids_are_unique() {
        let mut ids: Vec<&str> = PROVIDER_SPECS.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }

    #[test]
    fn llamacpp_spec_is_local_and_openai_compatible() {
        let s = ProviderSpec::find("llamacpp").expect("llamacpp spec");
        assert_eq!(s.default_base_url, "http://localhost:9931/v1/chat/completions");
        assert!(!s.requires_api_key);
        assert_eq!(s.client, ClientKind::OpenAiCompatible);
    }

    #[test]
    fn legacy_requires_key_semantics_are_preserved() {
        assert!(ProviderSpec::find("custom").unwrap().requires_api_key);
        assert!(ProviderSpec::find("openai").unwrap().requires_api_key);
        assert!(!ProviderSpec::find("ollama").unwrap().requires_api_key);
        assert!(!ProviderSpec::find("lmstudio").unwrap().requires_api_key);
    }
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-llm spec_ids_are_unique`
Expected: 编译失败 / `ProviderSpec` 未定义。

- [ ] **Step 3: 实现类型与常量**

在 `catalog.rs` 顶部（`ModelInfo` 之前）加入 `ClientKind`、`ProviderSpec`、`impl find`；在文件中部加 `PROVIDER_SPECS`，逐条照搬旧 `PROVIDER_OPTIONS` + `PROVIDER_MODELS` 的 `id/label/base_url/default_model/models`，`client` 映射如下：

| id | client | requires_api_key |
|----|--------|------------------|
| openai | OpenAi | true |
| anthropic | Anthropic | true |
| google | Gemini | true |
| groq | Groq | true |
| deepseek | DeepSeek | true |
| zhipu | OpenAiCompatible | true |
| moonshot | Moonshot | true |
| siliconflow | OpenAiCompatible | true |
| ollama | Ollama | false |
| lmstudio | OpenAiCompatible | false |
| custom | OpenAiCompatible | true |
| llamacpp | OpenAiCompatible | false |

`llamacpp` 条目：`label: "Llama / llama.cpp (本地)"`、`default_base_url: "http://localhost:9931/v1/chat/completions"`、`default_model: "local-model"`、`models: &["local-model"]`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-llm spec_`
Expected: 三个测试 PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/llm/src/catalog.rs
git commit -m "feat(llm): add ProviderSpec as single source of provider metadata"
```

---

### Task 2: `ModelProvider` 委托 spec + 新增 `LlamaCpp`

**Files:**
- Modify: `crates/llm/src/model.rs`

**Interfaces:**
- Consumes: `crate::catalog::{ProviderSpec, ClientKind}`（Task 1）。
- Produces:
  - `impl ModelProvider { pub fn as_str(&self) -> &'static str; pub fn spec(&self) -> &'static ProviderSpec; pub fn requires_api_key(&self) -> bool; pub const fn all() -> &'static [ModelProvider] }`
  - 新变体 `ModelProvider::LlamaCpp`（serde 序列化为 `"llamacpp"`）。

- [ ] **Step 1: 写失败测试**

在 `model.rs` 加（若无 tests）：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_has_a_spec() {
        for p in ModelProvider::all() {
            assert_eq!(p.spec().id, p.as_str(), "missing spec for {p:?}");
        }
    }

    #[test]
    fn llamacpp_round_trips_and_delegates() {
        let p: ModelProvider = "llamacpp".parse().unwrap();
        assert_eq!(p, ModelProvider::LlamaCpp);
        assert_eq!(p.to_string(), "llamacpp");
        assert!(p.default_base_url().contains(":9931"));
        assert!(!p.requires_api_key());
        assert!(p.is_compatible_with_openai_api());
    }

    #[test]
    fn anthropic_is_the_only_incompatible_provider() {
        for p in ModelProvider::all() {
            assert_eq!(p.is_compatible_with_openai_api(), *p != ModelProvider::Anthropic);
        }
    }

    #[test]
    fn default_base_urls_are_unchanged_for_key_providers() {
        assert_eq!(ModelProvider::OpenAI.default_base_url(), "https://api.openai.com/v1/chat/completions");
        assert_eq!(ModelProvider::Anthropic.default_base_url(), "https://api.anthropic.com/v1/messages");
        assert_eq!(ModelProvider::Ollama.default_base_url(), "http://localhost:11434/v1/chat/completions");
        assert_eq!(ModelProvider::LMStudio.default_base_url(), "http://localhost:1234/v1/chat/completions");
        assert_eq!(ModelProvider::Custom.default_base_url(), "");
    }

    #[test]
    fn old_config_json_without_llamacpp_still_deserializes() {
        let json = r#"{"id":"m","name":"gpt-4o","display_name":"GPT","provider":"openai","api_key":"","base_url":null,"is_default":true,"enabled":true,"context_window":null,"max_tokens":null}"#;
        let m: ModelConfig = serde_json::from_str(json).expect("old config must load");
        assert_eq!(m.provider, ModelProvider::OpenAI);
        assert!(m.is_default);
    }
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-llm every_variant_has_a_spec`
Expected: `LlamaCpp` / `all()` / `requires_api_key()` 未定义，编译失败。

- [ ] **Step 3: 实现**

- 枚举加 `LlamaCpp`（放在 `Ollama` 后、`LMStudio` 前）。
- `as_str()`：`match self { ... ModelProvider::LlamaCpp => "llamacpp", ... }`。
- `Display` 改为 `f.write_str(self.as_str())`。
- `FromStr` 加一支 `"llamacpp" => Ok(ModelProvider::LlamaCpp)`。
- `spec()`：`crate::catalog::ProviderSpec::find(self.as_str()).expect("ModelProvider must have a ProviderSpec")`。
- `default_base_url()`：`self.spec().default_base_url.to_string()`（删除旧 11 分支 match）。
- `is_compatible_with_openai_api()`：`!matches!(self.spec().client, crate::catalog::ClientKind::Anthropic)`。
- `requires_api_key()`：`self.spec().requires_api_key`。
- `all()`：返回覆盖全部 12 个变体的 `const` 数组。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-llm model::tests`
Expected: 三个测试 PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/llm/src/model.rs
git commit -m "refactor(llm): derive ModelProvider metadata from ProviderSpec, add LlamaCpp"
```

---

### Task 3: `rig.rs` 按 `ClientKind` 分派

**Files:**
- Modify: `crates/llm/src/rig.rs:348-467`
- Test: `crates/desktop/tests/llm_tests.rs`

**Interfaces:**
- Consumes: `model.provider.spec().client`（Task 2）、`ClientKind`（Task 1）。
- Produces: 同一 `pub fn create_rig_provider_with_approval(...)`，行为不变；`llamacpp` 走 `OpenAiCompatible` 分支。

- [ ] **Step 1: 写失败测试**

在 `llm_tests.rs` 追加：

```rust
#[test]
fn builds_llamacpp_provider_from_default_url() {
    let config = model_config(ModelProvider::LlamaCpp, "local-model", None);
    let built = create_rig_provider(&config).expect("llamacpp should build");
    assert_eq!(built.model_id(), "local-model");
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent builds_llamacpp_provider_from_default_url`
Expected: 编译失败（无 `LlamaCpp`）或运行失败（rig 未分派）。

- [ ] **Step 3: 实现**

把 `match model.provider { ModelProvider::OpenAI => .. }` 改为 `match model.provider.spec().client { ... }`：

- `ClientKind::OpenAi` → 原 OpenAI 分支。
- `ClientKind::Anthropic` / `Gemini` / `Groq` / `DeepSeek` / `Moonshot` → 原各自分支。
- `ClientKind::Ollama` → 原 Ollama 分支（含 base_url 削 origin）。
- `ClientKind::OpenAiCompatible` → 原 Zhipu/SiliconFlow/LMStudio/Custom 合并分支（`effective_base_url` + `strip_api_suffix` + `OpenAIConfig.with_base_url`）。`llamacpp` 无需单独分支。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent builds_`
Expected: native + openai 兼容 + llamacpp 测试全 PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/llm/src/rig.rs crates/desktop/tests/llm_tests.rs
git commit -m "refactor(llm): dispatch Rig factory by ClientKind"
```

---

### Task 4: `api/provider.rs` 改用 `PROVIDER_SPECS` 并删旧数组

**Files:**
- Modify: `crates/api/src/provider.rs:16,49-121,161,241`
- Modify: `crates/llm/src/catalog.rs`（删除 `PROVIDER_OPTIONS` / `PROVIDER_MODELS`）

**Interfaces:**
- Consumes: `agent_llm::catalog::{ProviderSpec, PROVIDER_SPECS}`、`ModelProvider::requires_api_key()`（Task 2）。
- Produces: 对外 `list_providers` / `setup_provider` / `update_provider_config` 签名不变。

- [ ] **Step 1: 写失败测试**

在 `crates/api/src/provider.rs` 加纯函数测试（不依赖 AppState）：

```rust
#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn requires_key_lookup_matches_spec() {
        assert!(!provider_requires_api_key("llamacpp"));
        assert!(!provider_requires_api_key("ollama"));
        assert!(provider_requires_api_key("custom"));
        assert!(provider_requires_api_key("unknown-provider")); // 未知默认需 key
    }
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-api requires_key_lookup_matches_spec`
Expected: `provider_requires_api_key` 未定义，编译失败。

- [ ] **Step 3: 实现**

- 顶部引入：`use agent_llm::catalog::{ProviderSpec, PROVIDER_SPECS};`（移除 `PROVIDER_MODELS, PROVIDER_OPTIONS`）。
- 加私有函数：

```rust
fn provider_requires_api_key(id: &str) -> bool {
    ProviderSpec::find(id).map(|s| s.requires_api_key).unwrap_or(true)
}
```

- `list_providers`：`PROVIDER_OPTIONS.iter().map(|(id, name, base_url, default_model)| { ... })` 改为 `PROVIDER_SPECS.iter().map(|spec| { ... })`；内部用 `spec.id` / `spec.label` / `spec.default_base_url` / `spec.default_model` / `spec.models` / `spec.requires_api_key`。候选模型回退直接用 `spec.models`。
- `setup_provider` 第 161 行：`let requires_api_key = provider_requires_api_key(&provider);`
- `update_provider_config` 第 241 行：`let needs_key = model.provider.requires_api_key();`
- 删除 `catalog.rs` 里的 `PROVIDER_OPTIONS` 与 `PROVIDER_MODELS`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-api requires_key_lookup_matches_spec`
Expected: PASS。

- [ ] **Step 5: 全量 Rust 测试**

Run: `cargo make rust-test`
Expected: 全绿（现有 provider/model 相关测试通过）。

- [ ] **Step 6: Commit**

```bash
git add crates/api/src/provider.rs crates/llm/src/catalog.rs
git commit -m "refactor(api): drive provider listing from PROVIDER_SPECS"
```

---

### Task 5: 前端补 `llamacpp` 颜色与提示

**Files:**
- Modify: `crates/desktop/frontend/src/components/settings/SettingsPage.tsx:194-223`
- Modify: `crates/desktop/frontend/src/components/settings/SettingsModal.tsx:140-152`

**Interfaces:**
- Consumes: 后端 `list_providers` 已返回 `llamacpp`（Task 4）。
- Produces: 无导出变化。

- [ ] **Step 1: 改两处颜色映射**

`SettingsPage.tsx` `getProviderColor` 与 `SettingsModal.tsx` `getProviderColor` 各加：

```ts
llamacpp: 'bg-teal-100 text-teal-700',
```

（`SettingsPage` 版追加暗色：`bg-teal-900/30 dark:text-teal-400`。）

- [ ] **Step 2: 加提示文案**

`SettingsPage.tsx` `providerHints` 加：

```ts
llamacpp: { hint: '本地 Llama 桌面 App / llama-server，无需 API Key（默认 9931，旧版 8080）', docs: 'http://localhost:9931' },
```

- [ ] **Step 3: 类型检查**

Run: `cargo make ui-typecheck`
Expected: 无错误。

- [ ] **Step 4: Commit**

```bash
git add crates/desktop/frontend/src/components/settings/SettingsPage.tsx crates/desktop/frontend/src/components/settings/SettingsModal.tsx
git commit -m "feat(ui): add llamacpp provider color and hint"
```

---

### Task 6: CSP 放行 9931（并保留 8080）

**Files:**
- Modify: `crates/desktop/tauri.conf.json:24`

**Interfaces:**
- Consumes: 无。
- Produces: `connect-src` 含 `http://localhost:9931` 与 `http://localhost:8080`。

- [ ] **Step 1: 改 CSP**

在 `connect-src` 末尾追加 `http://localhost:9931 http://localhost:8080`（9931 新默认，8080 旧版 `llama-server`）。

- [ ] **Step 2: 校验 JSON 合法**

Run: `cargo make rust-check`
Expected: 通过（Tauri 配置在构建期被解析）。

- [ ] **Step 3: Commit**

```bash
git add crates/desktop/tauri.conf.json
git commit -m "chore(tauri): allow localhost:9931/8080 in CSP for llamacpp"
```

---

### Task 7: 收尾验证

**Files:** 无改动。

- [ ] **Step 1: Rust 全量**

Run: `cargo make rust-test`
Expected: 全绿。

- [ ] **Step 2: Clippy**

Run: `cargo make rust-clippy`
Expected: `-D warnings` 通过（无新增告警）。

- [ ] **Step 3: 前端类型 + lint**

Run: `cargo make ui-typecheck && cargo make ui-lint`
Expected: 通过。

- [ ] **Step 4: 看板**

Run: `cargo make board-check`
Expected: 通过（Task 0 卡片字段合法）。

- [ ] **Step 5: 人工冒烟（可选）**

启动 `llama-server` 或 Llama 桌面 App → 设置页选 `Llama / llama.cpp (本地)` → 填模型 id → 保存 → 默认模型能发一轮对话。
