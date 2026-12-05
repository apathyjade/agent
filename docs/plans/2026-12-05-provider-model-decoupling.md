# Provider 凭证与模型解耦 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** provider 只配 `api_key`+`base_url`，模型从 provider 的 `/models` 拉取缓存，会话里选 `(provider, model)`；非聊天模型走「显式 → 默认 → 提示」回退链。

**Architecture:** `AppConfig` 用 `providers: Vec<ProviderConfig>` 取代 `models`；`ProviderRegistry` 从「启动快照」改为按 `(provider, model)` 惰性构建并缓存；`resolve_model_id` 升级为 `ModelRef`；`ModelConfig` 保留为构造客户端的瞬态类型，不再持久化。

**Tech Stack:** Rust（`agent-api`/`agent-llm`/`agent-core`/`agent-server`）、reqwest、Rig 0.46、React + TypeScript、rusqlite。

**Spec:** `docs/design/2026-12-05-provider-model-decoupling-design.md`

## Global Constraints

- provider 层只存 `api_key` + `base_url` + `enabled`；不存用户挑选的模型集合。
- 模型清单 = provider 派生缓存；拉取失败静默保留旧缓存，不回退到网络重试风暴。
- `resolve_model_id` 优先级语义不变：`intent` > 人设 > `session` > 默认。
- 非聊天模型回退链：显式 `ModelRef` → `default_model` → 明确报错（前端提示用户）。
- 迁移前备份 `config.json` 为 `config.json.bak`；迁移幂等（`schema_version` 守卫）。
- 不动聊天主流程行为；`ModelConfig` 字段不删，仅停止持久化。
- 注释用简体中文；`crates/desktop` 禁 `unwrap`/`expect`；所有命令走 `cargo make`。
- 开工前登记看板（PRD + 任务卡，见 Task 0）。

## Review Focus

- **旧 v1 `config.json`**：含 `models[]`、无 `providers`，加载后必须迁移成功、`schema_version==2`、凭证不丢。
- **密钥归属**：provider 级 key 写入 keychain（键=provider id），旧 `model_id` 键仍能读出。
- **`/models` 返回异构**：OpenAI 形状、Anthropic 形状、Gemini 形状、Ollama 形状都要正确解析，坏 JSON 不 panic。
- **裸 model_id 跨 provider 歧义**：一律用 `(provider, model)` 消歧，不得信任裸 id。
- **无可选模型**：无 provider / 无缓存 / 无默认时，前端提示而非崩溃或发空请求。

---

### Task 0: 仓库流程登记（PRD + 任务卡）

**Files:**
- Create: `docs/prd/provider-model-decoupling.md`
- Create: `docs/tasks/items/provider-model-decoupling.md`

**Interfaces:**
- Consumes: 已批准设计 `docs/design/2026-12-05-provider-model-decoupling-design.md`。
- Produces: 看板卡片供 `cargo make board-check`。

- [ ] **Step 1: 写 PRD**

```md
---
status: approved
date: 2026-12-05
---
# Provider 凭证与模型解耦 — PRD

## 概述
provider 只配置 api_key + base_url；模型从 provider `/models` 拉取缓存，会话里选 (provider, model)。非聊天模型走「显式→默认→提示」回退链。

## 目标
- 设置页不再挑选/启用模型，凭证按 provider 单份存储。
- 旧 config.json 与会话无损迁移。

## 非目标
- 不做本地运行时托管/模型下载；不改聊天主流程优先级语义。

设计见 `docs/design/2026-12-05-provider-model-decoupling-design.md`，计划见 `docs/plans/2026-12-05-provider-model-decoupling.md`。
```

- [ ] **Step 2: 建任务卡**

```md
---
type: task
status: 待办
req: "[[prd/provider-model-decoupling]]"
id: provider-model-decoupling#1
---
# Provider 凭证与模型解耦
```

- [ ] **Step 3: 校验**

Run: `cargo make board-check`
Expected: 0 errors。

- [ ] **Step 4: Commit**

```bash
git add docs/prd/provider-model-decoupling.md docs/tasks/items/provider-model-decoupling.md docs/design/2026-12-05-provider-model-decoupling-design.md docs/plans/2026-12-05-provider-model-decoupling.md
git commit -m "docs: add provider/model decoupling PRD, design, plan and task card"
```

---

### Task 1: config v2 类型 + 迁移

**Files:**
- Modify: `crates/api/src/config.rs`（`AppConfig` 结构、新类型、迁移函数、`#[cfg(test)]`）
- Test: 同文件 tests

**Interfaces:**
- Consumes: `agent_llm::model::ModelConfig`、`ModelProvider`。
- Produces:
  - `pub struct ModelRef { pub provider: String, pub model_id: String }`（`Serialize, Deserialize, Clone, PartialEq, Eq`）
  - `pub struct CachedModel { pub id: String, pub name: String, pub context_window: Option<u32> }`（`Serialize, Deserialize, Clone, Default`）
  - `pub struct ProviderConfig { pub id: String, pub api_key: String, pub base_url: String, pub enabled: bool, pub models: Vec<CachedModel>, pub models_fetched_at: Option<i64> }`
  - `AppConfig.providers: Vec<ProviderConfig>`（`#[serde(default)]`）、`AppConfig.default_model: Option<ModelRef>`（`#[serde(default)]`）
  - `AppConfig::get_provider(&self, id:&str)->Option<&ProviderConfig>`、`get_provider_mut`、`upsert_provider(&mut self, p)`
  - `AppConfig::migrate_config(&mut self)`（在 `load_from` 反序列化后调用）

- [ ] **Step 1: 写失败测试**（`config.rs` tests）

```rust
#[test]
fn v1_models_migrate_to_providers() {
    let json = r#"{
      "models": [
        {"id":"m1","name":"gpt-4o","display_name":"GPT","provider":"openai","api_key":"sk-1","base_url":null,"is_default":true,"enabled":true,"context_window":null,"max_tokens":null},
        {"id":"m2","name":"gpt-4o-mini","display_name":"mini","provider":"openai","api_key":"","base_url":null,"is_default":false,"enabled":true,"context_window":null,"max_tokens":null}
      ],
      "enabled_tools": [], "schema_version": 1, "intent": {}
    }"#;
    let mut cfg: AppConfig = serde_json::from_str(json).expect("v1 loads");
    cfg.migrate_config();
    assert_eq!(cfg.schema_version, 2);
    let p = cfg.get_provider("openai").expect("openai provider");
    assert_eq!(p.api_key, "sk-1");
    assert_eq!(p.models.len(), 2);
    assert_eq!(cfg.default_model, Some(ModelRef { provider: "openai".into(), model_id: "m1".into() }));
}

#[test]
fn migration_is_idempotent() {
    let json = r#"{"providers":[],"default_model":null,"enabled_tools":[],"schema_version":2,"intent":{}}"#;
    let mut cfg: AppConfig = serde_json::from_str(json).expect("v2 loads");
    cfg.migrate_config();
    assert_eq!(cfg.schema_version, 2);
    assert!(cfg.providers.is_empty());
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-api v1_models_migrate_to_providers`
Expected: 编译失败（`ProviderConfig`/`migrate_config` 未定义）。

- [ ] **Step 3: 实现类型与迁移**

加上述类型；`AppConfig` 加 `providers`、`default_model`，保留 `models`（过渡期，Task 10 删）。`migrate_config`：`schema_version < 2` 时按 provider 分组旧 `models`（取首条带 key 的 `api_key`/`base_url`），写 `providers`，旧模型 id 灌 `CachedModel`；`default_model` 取旧 `default_model()`；`schema_version=2`。`load_from` 内反序列化后调用；迁移前把原文件复制为 `config.json.bak`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-api config::tests`
Expected: 两个测试 PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/config.rs
git commit -m "feat(config): add ProviderConfig/ModelRef and v1->v2 migration"
```

---

### Task 2: keychain 按 provider 重键 + 兼容读

**Files:**
- Modify: `crates/core/src/keychain.rs`
- Test: 同文件 tests

**Interfaces:**
- Consumes: 无。
- Produces:
  - `pub fn store_provider_key(provider_id:&str, key:&str)->Result<(),String>`
  - `pub fn resolve_provider_key(provider_id:&str, legacy_model_id:Option<&str>, fallback:&str)->String`（先 provider 键，再 legacy model_id 键，再 fallback/env）

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn resolve_provider_key_prefers_fallback_when_keyring_empty() {
    // 无 keychain 权限的测试环境：fallback 原样返回，不 panic。
    assert_eq!(
        resolve_provider_key("nonexistent-provider-xyz", None, "plain"),
        "plain"
    );
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-core resolve_provider_key_prefers_fallback`
Expected: 编译失败（函数未定义）。

- [ ] **Step 3: 实现**

`store_provider_key` = `store_api_key("provider:<id>", key)` 语义（用带前缀的 entry 名区分于旧的按 model_id）。`resolve_provider_key`：`get_api_key("provider:<id>")` → `legacy_model_id` 非空时 `get_api_key(legacy_model_id)` → `fallback` → 环境变量由调用方处理。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-core keychain`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/keychain.rs
git commit -m "feat(keychain): add provider-scoped key with legacy model fallback"
```

---

### Task 3: `provider_fetch` 模块（规范化 + HTTP）

**Files:**
- Create: `crates/api/src/provider_fetch.rs`
- Modify: `crates/api/src/lib.rs`（`pub mod provider_fetch;`）
- Test: `provider_fetch.rs` 内 `#[cfg(test)]`

**Interfaces:**
- Consumes: `agent_llm::catalog::{ProviderSpec, ClientKind}`、`CachedModel`（Task 1）、reqwest。
- Produces:
  - `pub fn normalize_models(client: ClientKind, body: &serde_json::Value) -> Vec<CachedModel>`（纯函数，按形状分派）
  - `pub async fn fetch_models(spec: &ProviderSpec, base_url: &str, api_key: &str) -> Result<Vec<CachedModel>, String>`

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn normalizes_openai_shape() {
    let body: serde_json::Value = serde_json::from_str(
        r#"{"data":[{"id":"gpt-4o"},{"id":"gpt-4o-mini"}]}"#
    ).unwrap();
    let out = normalize_models(ClientKind::OpenAi, &body);
    assert_eq!(out.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["gpt-4o","gpt-4o-mini"]);
}

#[test]
fn normalizes_anthropic_and_gemini_and_ollama() {
    let a: serde_json::Value = serde_json::from_str(r#"{"data":[{"id":"claude-x"}]}"#).unwrap();
    assert_eq!(normalize_models(ClientKind::Anthropic, &a)[0].id, "claude-x");
    let g: serde_json::Value = serde_json::from_str(r#"{"models":[{"name":"models/gemini-2.5-flash"}]}"#).unwrap();
    assert_eq!(normalize_models(ClientKind::Gemini, &g)[0].id, "gemini-2.5-flash");
    let o: serde_json::Value = serde_json::from_str(r#"{"models":[{"name":"llama3.3"}]}"#).unwrap();
    assert_eq!(normalize_models(ClientKind::Ollama, &o)[0].id, "llama3.3");
}

#[test]
fn bad_body_is_empty_not_panic() {
    let body: serde_json::Value = serde_json::from_str(r#"{"nope":1}"#).unwrap();
    assert!(normalize_models(ClientKind::OpenAi, &body).is_empty());
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-api normalizes_openai_shape`
Expected: 编译失败（`normalize_models` 未定义）。

- [ ] **Step 3: 实现**

`normalize_models`：`OpenAi/OpenAiCompatible/Groq/DeepSeek/Moonshot` → `body["data"][].id`；`Anthropic` → `body["data"][].id`；`Gemini` → `body["models"][].name` 去掉 `models/` 前缀；`Ollama` → `body["models"][].name`。缺字段返回空 vec，不 panic。`fetch_models`：按 `spec.client` 拼 URL（OpenAI 兼容：`base_url` 去掉 `/chat/completions` 加 `/models`；anthropic/gemini/ollama 用固定端点），reqwest GET + 对应鉴权头，`normalize_models` 解析。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-api provider_fetch`
Expected: 三个测试 PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/provider_fetch.rs crates/api/src/lib.rs
git commit -m "feat(provider): add model list normalization and fetch"
```

---

### Task 4: RPC `provider.fetch_models` + 缓存持久化

**Files:**
- Modify: `crates/api/src/provider.rs`（新增 `fetch_provider_models`）
- Modify: `crates/server/src/methods/provider.rs`、`crates/server/src/dispatch.rs`、`crates/protocol/src/methods.rs`
- Test: `crates/server/tests/domain_provider.rs`（新增或复用）

**Interfaces:**
- Consumes: `provider_fetch::fetch_models`（Task 3）、`AppConfig::get_provider_mut`（Task 1）。
- Produces:
  - `pub async fn fetch_provider_models(state:&AppState, provider_id:&str) -> Result<Vec<CachedModel>>`
  - RPC `provider.fetch_models`，参数 `{ "provider": "<id>" }`

- [ ] **Step 1: 写失败测试**（server 测试，mock 不了网络则测「未知 provider 报错」路径）

```rust
#[tokio::test]
async fn fetch_models_for_unknown_provider_errors() {
    // ...构造带空 config 的 server...
    let resp = client.request("provider.fetch_models", json!({"provider":"nope"})).await;
    assert!(resp.is_err());
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-server fetch_models_for_unknown_provider_errors`
Expected: 未知方法 / 未定义 handler。

- [ ] **Step 3: 实现**

`fetch_provider_models`：取 `ProviderConfig`（不存在→`AppError::Provider`），解析 key（`resolve_provider_key`，Task 2），`fetch_models(spec, base_url_effective, key)`，成功则写回 `models`+`models_fetched_at` 并 `config.save()`；失败返回错误（保留旧缓存未动）。protocol 加常量、server 加方法+dispatch 分支。保存 provider 成功路径（Task 8）之后自动调用一次（吞错）。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-server fetch_models_for_unknown_provider_errors`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/provider.rs crates/server/src/methods/provider.rs crates/server/src/dispatch.rs crates/protocol/src/methods.rs crates/server/tests/domain_provider.rs
git commit -m "feat(provider): add provider.fetch_models RPC with persisted cache"
```

---

### Task 5: `ProviderRegistry` 惰性解析

**Files:**
- Modify: `crates/llm/src/provider.rs`（`ProviderRegistry` 加 `get_or_build`，保留 `new_with_approval` 兼容）
- Test: 同文件 tests

**Interfaces:**
- Consumes: `create_rig_provider_with_approval(&ModelConfig, approval)`（已存在）。
- Produces:
  - `pub fn get_or_build(&mut self, target:&ModelConfig) -> Result<Arc<dyn ProviderBox>>`（按 `target.id` 缓存，未命中用 `create_rig_provider_with_approval` 构建后插入）

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn get_or_build_caches_by_id() {
    let mut reg = ProviderRegistry::new(&[]);
    let target = model_config(ModelProvider::LMStudio, "local-model");
    let a = reg.get_or_build(&target).expect("build");
    let b = reg.get_or_build(&target).expect("cached");
    assert!(Arc::ptr_eq(&a, &b));
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-llm get_or_build_caches_by_id`
Expected: 方法未定义。

- [ ] **Step 3: 实现**

`get_or_build`：命中 `self.providers.get(&target.id)` 直接返回；否则 `create_rig_provider_with_approval(target, self.approval.clone())`，插入并返回。保留 `new_with_approval` 供启动预建（可为空并逐步废弃）。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-llm get_or_build`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/llm/src/provider.rs
git commit -m "feat(llm): add lazy get_or_build to ProviderRegistry"
```

---

### Task 6: `ModelRef` 解析 + 回退链

**Files:**
- Modify: `crates/api/src/session.rs`（`ModelResolution`、`resolve_model_id`）
- Modify: `crates/api/src/config.rs`（`IntentAppConfig.classifier_model_id`/`embedding_model_id` → `Option<ModelRef>`）
- Modify: `crates/api/src/state.rs`（embedding / reranker 适配回退链）
- Test: `crates/api/src/session.rs` tests、`state.rs` tests

**Interfaces:**
- Consumes: `ProviderConfig`（Task 1）、`ProviderRegistry::get_or_build`（Task 5）。
- Produces:
  - `pub struct ModelResolution { pub model: ModelRef, pub skipped: Vec<ModelRef> }`
  - `pub fn resolve_model_ref(intent: Option<&ModelRef>, persona: Option<&ModelRef>, session: Option<&ModelRef>, default: Option<&ModelRef>) -> Option<ModelRef>`
  - `fn build_model_config(pc:&ProviderConfig, model_id:&str, api_key:String) -> ModelConfig`

- [ ] **Step 1: 写失败测试**（纯函数，不碰状态）

```rust
#[test]
fn resolution_priority_then_default_then_none() {
    let i = |p:&str,m:&str| ModelRef{provider:p.into(),model_id:m.into()};
    assert_eq!(resolve_model_ref(Some(&i("a","1")),Some(&i("b","2")),Some(&i("c","3")),Some(&i("d","4"))),
               Some(i("a","1")));
    assert_eq!(resolve_model_ref(None,None,None,Some(&i("d","4"))), Some(i("d","4")));
    assert_eq!(resolve_model_ref(None,None,None,None), None);
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-api resolution_priority_then_default_then_none`
Expected: `resolve_model_ref` 未定义。

- [ ] **Step 3: 实现**

`resolve_model_ref` 按优先级取第一个 `Some`。`resolve_model_id` 改用它：把 intent/persona/session/default 转成 `ModelRef`，返回 `ModelResolution`。`build_model_config` 用 `ProviderConfig` 的 key/url + 模型名造瞬态 `ModelConfig` 交给 `registry.get_or_build`。`IntentAppConfig` 两字段改 `Option<ModelRef>`（保 `#[serde(default)]`，旧字符串无法反序列化时置 `None`）。`build_embedding_service`：显式 embedding `ModelRef` → 默认模型 → `OPENAI_API_KEY` → 无 key（降级）；用对应 provider 的 key。`LlmReranker` 入参改 `Option<ModelRef>`，空则回退默认/禁用。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-api session::` 然后 `cargo make rust-test-one-pkg agent-api state::`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/session.rs crates/api/src/config.rs crates/api/src/state.rs
git commit -m "refactor(api): resolve models via ModelRef with explicit->default->error fallback"
```

---

### Task 7: DB 迁移 `sessions.provider` + 读写

**Files:**
- Modify: `crates/core/src/db/repository.rs`（`migrate_tables` 追加一步）
- Modify: `crates/core/src/db/models.rs`（`Session.provider: String`）
- Modify: `crates/core/src/db/session_repo.rs`（insert/select/`update_session_model`）
- Modify: `crates/api/src/session.rs`、`crates/server/src/methods/session.rs`
- Test: `crates/core/src/db/repository.rs` / `session_repo.rs` tests

**Interfaces:**
- Consumes: 无。
- Produces:
  - `Session.provider: String`
  - `SessionRepo::update_session_model(&self, id:&str, provider:&str, model_id:&str)`
  - RPC `session.update_session_model` 参数加 `provider`

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn session_provider_column_migrates_and_round_trips() {
    let db = test_db();
    db.insert_session(&session_with("s1","openai","gpt-4o")).unwrap();
    db.update_session_model("s1","anthropic","claude-x").unwrap();
    let s = db.get_session("s1").unwrap().unwrap();
    assert_eq!((s.provider.as_str(), s.model_id.as_str()), ("anthropic","claude-x"));
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-core session_provider_column`
Expected: 字段/方法未定义。

- [ ] **Step 3: 实现**

`migrate_tables` 末尾加：若 `pragma_table_info('sessions')` 无 `provider` 列 → `ALTER TABLE sessions ADD COLUMN provider TEXT NOT NULL DEFAULT '';`。`Session`/SELECT/INSERT 加 `provider`。`update_session_model` 改名并存 provider。server 方法读 `provider` 参数（缺省空串）。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-core session_provider_column`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/db/repository.rs crates/core/src/db/models.rs crates/core/src/db/session_repo.rs crates/api/src/session.rs crates/server/src/methods/session.rs
git commit -m "feat(session): persist provider alongside model_id"
```

---

### Task 8: `api/provider.rs` provider CRUD 重写

**Files:**
- Modify: `crates/api/src/provider.rs`（`list_providers`/`setup_provider`/`update_provider_config`/`remove_provider` 改读 `providers`）
- Test: 同文件 `#[cfg(test)]`

**Interfaces:**
- Consumes: `ProviderConfig`（Task 1）、`fetch_provider_models`（Task 4）、`ProviderSpec`。
- Produces: 既有 `list_providers` 等函数签名不变，但数据源改为 `config.providers`；`ProviderStatus.available_models` 来自 `ProviderConfig.models`（空则回退 `ProviderSpec.models` 作为临时展示）。

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn provider_status_reads_from_providers_and_falls_back() {
    // 无缓存时回退 PROVIDER_SPECS.models；有缓存时用缓存。
    let mut cfg = AppConfig::default();
    cfg.upsert_provider(ProviderConfig{ id:"llamacpp".into(), api_key:String::new(), base_url:String::new(), enabled:true, models:vec![CachedModel{id:"local-a".into(),name:"local-a".into(),context_window:None}], models_fetched_at:None });
    let statuses = build_provider_statuses(&cfg, &[]);
    let lp = statuses.iter().find(|s| s.id=="llamacpp").unwrap();
    assert_eq!(lp.available_models[0].id, "local-a");
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one-pkg agent-api provider_status_reads_from_providers`
Expected: `build_provider_statuses` 未定义。

- [ ] **Step 3: 实现**

抽出纯函数 `build_provider_statuses(&AppConfig, &[String]) -> Vec<ProviderStatus>` 便于测试；`list_providers` 调它。`setup_provider`：upsert `ProviderConfig`、存 key（Task 2）、成功后异步 `fetch_provider_models`（吞错）。`update_provider_config` 同。`remove_provider` 删 `ProviderConfig` + keychain。字符串 provider id 与 `ProviderSpec::find` 对齐；未知 id 视为 `custom`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one-pkg agent-api provider_status_reads_from_providers`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/provider.rs
git commit -m "refactor(api): drive provider status and CRUD from ProviderConfig"
```

---

### Task 9: 前端 — 类型、api、设置页、会话选择器

**Files:**
- Modify: `crates/desktop/frontend/src/types/index.ts`（`ProviderStatus`/`ProviderConfig`/`ModelRef` 类型）
- Modify: `crates/desktop/frontend/src/api/session.ts`（`update_session_model` 带 provider）
- Create/Modify: `crates/desktop/frontend/src/api/provider.ts`（`fetchModels` 调用）
- Modify: `crates/desktop/frontend/src/components/settings/SettingsPage.tsx`、`SettingsModal.tsx`
- Modify: `crates/desktop/frontend/src/store/sessionSlice.ts`
- Test: `ui-typecheck`；`sessionSlice.test.ts`

**Interfaces:**
- Consumes: 后端 RPC（Task 4/7/8）。
- Produces: 设置页 provider 卡（key+url+启用+拉取/刷新+只读模型）；默认模型选择；会话模型选择器读聚合缓存。

- [ ] **Step 1: 改类型与 api**

`types/index.ts` 加 `ModelRef{provider,model_id}`、`ProviderConfig`、`ProviderStatus{ id,label,enabled,base_url,requires_api_key,configured,available_models }`。`api/session.ts` 的 `updateSessionModel(id, provider, modelId)` 传 `{id, provider, model_id}`。`api/provider.ts` 加 `fetchModels(provider)` → `rpc('provider.fetch_models', {provider})`。

- [ ] **Step 2: 改会话选择器**

`sessionSlice.ts` `setModel` 同时更新 `provider`；聊天/会话模型下拉的数据源改为聚合 `ProviderStatus.available_models`（按 provider 分组）；空时显示"先到设置配置 provider"。

- [ ] **Step 3: 改设置页**

Provider 卡：label + api_key + base_url + 启用 + [拉取模型]（调 `fetchModels` 后刷新）+ 只读模型清单。删除模型勾选/新增。新增「默认模型」下拉（聚合缓存，按 provider 分组）→ 调 `set_default_model` 语义（或对应 RPC）。高级区：embedding / 分类器选 `ModelRef`。

- [ ] **Step 4: 类型检查**

Run: `cargo make ui-typecheck`
Expected: 0 error。

- [ ] **Step 5: 组件测试**

Run: `cargo make ui-test-one src/store/__tests__/sessionSlice.test.ts`
Expected: PASS。

- [ ] **Step 6: Commit**

```bash
git add crates/desktop/frontend/src
git commit -m "feat(ui): provider key/url config with fetched model lists and session model picker"
```

---

### Task 10: 清理 + 全量验证

**Files:**
- Modify: `crates/api/src/config.rs`（删 `models: Vec<ModelConfig>` 及相关方法；`schema_version` 保持 2）
- Modify: `crates/api/src/model.rs`、`crates/api/src/provider.rs`、`crates/api/src/session.rs`、`crates/api/src/state.rs`（移除对 `config.models` 的残留引用）
- Modify: `crates/llm/src/catalog.rs`（`ProviderSpec.models` 仅作首次种子或删除）
- Test: 全量

**Interfaces:**
- Consumes: 前序全部。
- Produces: 无 `config.models` 引用；`ModelConfig` 仅作瞬态构造类型。

- [ ] **Step 1: 删除旧存储与引用**

删 `AppConfig.models` 及 `get_model/get_enabled_models/add_model/remove_model/update_model/set_default_model`（迁移相关保留只读逻辑于 `migrate_config` 内，用局部结构反序列化旧 `models`）。`model.rs` 的 `set_default_model/get_default_model` RPC 改为操作 `default_model: ModelRef`。全局 grep 清理 `config.models`。

- [ ] **Step 2: Rust 全量**

Run: `cargo make rust-test`
Expected: 全绿。

- [ ] **Step 3: Clippy**

Run: `cargo make rust-clippy`
Expected: `-D warnings` 通过。

- [ ] **Step 4: 前端**

Run: `cargo make ui-typecheck && cargo make ui-lint`
Expected: 0 error。

- [ ] **Step 5: 看板**

Run: `cargo make board-check`
Expected: 0 errors。

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "refactor(config): remove persisted ModelConfig, finalize provider/model decoupling"
```
