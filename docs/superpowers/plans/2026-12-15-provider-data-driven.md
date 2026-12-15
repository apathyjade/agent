# 数据驱动模型提供商配置 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把模型提供商从 Rust 枚举改为配置数据，内置 12 家降级为预设模板，允许用户添加任意自定义 provider 并手填/拉取模型清单。

**Architecture:** `ClientKind` 成为协议的唯一枚举并随配置序列化；`ProviderConfig` 保存 `name/client/headers/models`，`ModelConfig` 携带 `provider: String + client + headers`；`PROVIDER_SPECS` 仅作为预设模板与 `list_providers` 的合并来源；`rig.rs` 按 `model.client` 分派。

**Tech Stack:** Rust（agent-llm / agent-api / agent-server / agent crate）、Rig 0.46、serde、JSON-RPC、React 19 / TypeScript / Zustand / Vitest。

**Spec:** `docs/superpowers/specs/2026-12-15-provider-data-driven-design.md`

## Global Constraints

- `AppConfig` / `ProviderConfig` 新增字段全部 `#[serde(default)]`，不加 `deny_unknown_fields`；旧配置必须可加载。
- `ClientKind` 序列化名固定：`openai`、`anthropic`、`gemini`、`groq`、`deepseek`、`moonshot`、`ollama`、`openai-compatible`。
- header 值与 api_key 同为只写：`ProviderStatus` 只含 `header_keys`，任何日志与 RPC 响应不得包含 header 值。
- 内置 `custom` 预设从 `PROVIDER_SPECS` 移除；旧的 `custom` 配置按自定义 provider 保留。
- 自定义 provider 的 `requires_api_key = false`、`configured = true`、`is_custom = true`。
- 模型合并非破坏：已有 id 的条目（id/name/context_window）一律保留，只追加远程新增 id。
- 移除 provider 清理配置 + keychain；`default_model` 指向它时清空；其余悬空引用不主动清理，使用时显式报错。
- 注释/文档用简体中文；`crates/desktop/clippy.toml` 禁止 `unwrap`/`expect`（测试代码按现有惯例）；前端禁止 `as any` / `@ts-ignore`。
- Rig 0.46 `OpenAIConfig` 无自定义请求头 hook：headers 只用于 `/models` 拉取，聊天请求暂不发送，需在代码注释注明。
- 流程门：先建 PRD（`docs/prd/provider-data-driven.md`，`status: approved`）、OpenSpec change（`openspec/changes/provider-data-driven/`，`grade: large`，含 proposal/design/specs/tasks）、看板卡（每 Task 一张，`change: provider-data-driven`），通过 `board-check` / `flow-check` 后开工。

## Review Focus

- 旧 `config.json`（缺 `name/client/headers`，含已存 `custom`）加载与 v3 迁移后不丢 key/base_url/缓存模型/默认模型。
- 非法或未知 provider id（非法字符、长度 >64、与预设同名、被删除后的悬空引用）：明确报错或按编辑预设处理，不静默回退成模板。
- IPC/序列化响应与日志中绝不出现 header 值，只出现 `header_keys`。
- 保存配置自动拉取模型时，手填模型条目与已有 `context_window` 不被远程结果覆盖或删除。
- 移除自定义 provider 后 keychain key 被删除、`default_model` 被清空，悬空引用使用时返回显式错误。

---

### Task 1: LLM 层协议化（删除枚举、ModelConfig 扩展、Rig 分派）

**Files:**
- Modify: `crates/llm/src/catalog.rs`（`ClientKind` derive/serde、删除 `custom` 预设）
- Modify: `crates/llm/src/model.rs`（删除 `ModelProvider`，扩展 `ModelConfig`）
- Modify: `crates/llm/src/rig.rs:349-465`（按 `model.client` 分派）
- Modify: `crates/llm/src/provider.rs:491-500`（测试 helper）
- Modify: `crates/desktop/tests/llm_tests.rs`
- Test: `crates/llm/src/model.rs` / `crates/llm/src/catalog.rs` 内联 `#[cfg(test)]`

**Interfaces:**
- Consumes: 无
- Produces:
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum ClientKind`，serde 名为上述 8 个固定字符串。
  - `pub struct ModelConfig { id, name, display_name, provider: String, client: ClientKind, headers: std::collections::BTreeMap<String, String>, api_key, base_url, is_default, enabled, context_window, max_tokens }`（`headers` 带 `#[serde(default)]`）。
  - `pub fn create_rig_provider_with_approval(model: &ModelConfig, approval: Option<Arc<dyn ApprovalGate>>) -> Result<Box<dyn ProviderBox>>`（签名不变，内部 match `model.client`）。

- [ ] **Step 1: 写失败测试**

在 `crates/llm/src/catalog.rs` 新增：

```rust
#[test]
fn client_kind_serde_uses_fixed_names() {
    let pairs = [
        (ClientKind::OpenAi, "\"openai\""),
        (ClientKind::Anthropic, "\"anthropic\""),
        (ClientKind::Gemini, "\"gemini\""),
        (ClientKind::Groq, "\"groq\""),
        (ClientKind::DeepSeek, "\"deepseek\""),
        (ClientKind::Moonshot, "\"moonshot\""),
        (ClientKind::Ollama, "\"ollama\""),
        (ClientKind::OpenAiCompatible, "\"openai-compatible\""),
    ];
    for (kind, json) in pairs {
        assert_eq!(serde_json::to_string(&kind).unwrap(), json);
        assert_eq!(serde_json::from_str::<ClientKind>(json).unwrap(), kind);
    }
    assert!(ProviderSpec::find("custom").is_none());
}
```

在 `crates/llm/src/model.rs` 新增测试：构造 `ModelConfig` 时 `provider: "my-gateway".into()`、`client: ClientKind::OpenAiCompatible`、`headers: BTreeMap::from([("X-Org".into(), "a".into())])`，断言 `display_name`/`effective_base_url()` 行为不变、`serde_json` round-trip 保留 `provider/client/headers`。

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one-pkg agent-llm client_kind_serde_uses_fixed_names`
Expected: 编译失败（`ClientKind` 未实现 Serialize/Deserialize，`ModelConfig` 无 `client/headers`）。

- [ ] **Step 3: 实现**

- `catalog.rs`：`ClientKind` 增加 `Serialize, Deserialize`，`#[serde(rename_all = "lowercase")]` 并对 `OpenAiCompatible` 单独 `#[serde(rename = "openai-compatible")]`；删除 `id: "custom"` 的 `ProviderSpec`。
- `model.rs`：删除 `ModelProvider` 枚举、`Display`/`FromStr`/`ALL_PROVIDERS` 及相关测试；`ModelConfig.provider` 改为 `String`，新增 `client: ClientKind` 与 `#[serde(default)] headers: BTreeMap<String, String>`；`default_base_url()` 改为从 `ProviderSpec::find(&self.provider)` 取，找不到返回空串；`is_compatible_with_openai_api()` 改为 `!matches!(self.client, ClientKind::Anthropic)`。
- `rig.rs`：`match model.provider.spec().client` 改为 `match model.client`；各分支逻辑保持不变；`OpenAiCompatible` 分支加注释说明 headers 未发送是 Rig 0.46 限制。
- 更新 `crates/llm/src/provider.rs`、`crates/desktop/tests/llm_tests.rs` 中 `ModelProvider`/`ModelConfig` 构造与本任务测试。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one-pkg agent-llm`
Expected: 全部 PASS（其他 crate 尚未更新导致的编译错误留到 Task 2/3，不在本步处理）。

- [ ] **Step 5: 提交**

```bash
git add crates/llm crates/desktop/tests/llm_tests.rs
git commit -m "refactor(llm): make provider protocol data-driven"
```

---

### Task 2: 配置结构、v3 迁移与运行时投影

**Files:**
- Modify: `crates/api/src/config.rs:36-52, 520-615`（`ProviderConfig`、迁移、`resolved_model_configs`）
- Modify: `crates/api/src/session.rs:2663-2694`（`build_model_config`）
- Modify: `crates/api/src/state.rs:1037-1060, 1152-1210`（embedding key 选择与测试）
- Test: `crates/api/src/config.rs`、`crates/api/src/state.rs` 内联测试

**Interfaces:**
- Consumes: Task 1 的 `ClientKind`（serde）、`ModelConfig { provider: String, client, headers, .. }`。
- Produces:
  - `ProviderConfig { id, #[serde(default)] name: String, #[serde(default)] client: Option<ClientKind>, api_key, base_url, #[serde(default)] headers: BTreeMap<String, String>, enabled, models, models_fetched_at }`。
  - `impl ProviderConfig { pub fn resolved_client(&self) -> ClientKind; pub fn display_name(&self) -> String; }`
    - `resolved_client`：`self.client` → `ProviderSpec::find(&self.id).map(|s| s.client)` → `ClientKind::OpenAiCompatible`。
    - `display_name`：非空 `self.name` → 预设 `spec.label` → `self.id.clone()`。
  - `AppConfig::migrate_config()` 目标 `schema_version = 3`（幂等，`>= 3` 直接返回）。

- [ ] **Step 1: 写失败测试**

在 `crates/api/src/config.rs` 测试模块新增：

```rust
#[test]
fn migrates_v2_provider_to_v3_with_preset_metadata() {
    let mut config: AppConfig = serde_json::from_str(r#"{
        "providers": [
            {"id":"anthropic","api_key":"k","base_url":"","enabled":true,
             "models":[{"id":"claude-sonnet-4-6","name":"Claude"}]},
            {"id":"my-gateway","api_key":"k2","base_url":"http://x/v1/chat/completions","enabled":true}
        ],
        "enabled_tools": [],
        "schema_version": 2
    }"#).unwrap();
    config.migrate_config();
    assert_eq!(config.schema_version, 3);
    let anthropic = config.get_provider("anthropic").unwrap();
    assert_eq!(anthropic.display_name(), "Anthropic");
    assert_eq!(anthropic.resolved_client(), ClientKind::Anthropic);
    let custom = config.get_provider("my-gateway").unwrap();
    assert_eq!(custom.display_name(), "my-gateway");
    assert_eq!(custom.resolved_client(), ClientKind::OpenAiCompatible);
    assert_eq!(custom.models.len(), 0);
    // 幂等
    config.migrate_config();
    assert_eq!(config.schema_version, 3);
}

#[test]
fn resolved_model_configs_carry_provider_id_client_and_headers() {
    let mut config = AppConfig::default();
    config.upsert_provider(ProviderConfig {
        id: "my-gateway".into(),
        name: "My Gateway".into(),
        client: Some(ClientKind::OpenAiCompatible),
        api_key: "k".into(),
        base_url: "http://x/v1/chat/completions".into(),
        headers: BTreeMap::from([("X-Org".into(), "team".into())]),
        enabled: true,
        models: vec![CachedModel { id: "m1".into(), name: "M1".into(), context_window: Some(32000) }],
        models_fetched_at: None,
    });
    let models = config.resolved_model_configs();
    let m = models.iter().find(|m| m.id == "m1").unwrap();
    assert_eq!(m.provider, "my-gateway");
    assert_eq!(m.client, ClientKind::OpenAiCompatible);
    assert_eq!(m.headers.get("X-Org").map(String::as_str), Some("team"));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one-pkg agent-api migrates_v2_provider_to_v3_with_preset_metadata`
Expected: 编译失败（`ProviderConfig` 缺字段/helper）。

- [ ] **Step 3: 实现**

- `config.rs`：`ProviderConfig` 新增字段；实现 `resolved_client` / `display_name`；`migrate_config` 先跑 v1→v2（`schema_version < 2`），再对 `schema_version < 3` 补全每个已存 provider 的 `name`（空则 preset label 或 id）与 `client`（`Some(preset client)` 否则 `Some(OpenAiCompatible)`），最后置 3；`ProviderConfig` 其他构造点补字段（`migrate_config` 的 v1→v2 填充、测试）。
- `resolved_model_configs()`：去 parse 枚举，填 `provider: provider.id.clone()`、`client: provider.resolved_client()`、`headers: provider.headers.clone()`；`base_url` 仍为空则 `None` 由默认地址兜底。
- `session.rs::build_model_config`：同上，去 parse 枚举。
- `state.rs::embedding_api_key`：`model.provider == "openai"` 替代枚举比较；测试 helper 改为 `provider: &str` 与 `client: ClientKind`。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one-pkg agent-api migrates_v2_provider_to_v3_with_preset_metadata`
Run: `cargo make rust-test-one-pkg agent-api resolved_model_configs_carry_provider_id_client_and_headers`
Expected: PASS（provider.rs 仍引用旧枚举的编译错误留到 Task 3）。

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/config.rs crates/api/src/session.rs crates/api/src/state.rs
git commit -m "feat(api): store provider protocol and metadata in config (schema v3)"
```

---

### Task 3: Provider 服务、模型拉取合并与 JSON-RPC

**Files:**
- Modify: `crates/api/src/provider.rs:17-295, 297-342`（status、setup/update/remove、fetch、校验）
- Modify: `crates/api/src/provider_fetch.rs:91-152`
- Modify: `crates/server/src/methods/provider.rs:19-45`
- Test: `crates/api/src/provider.rs`、`crates/api/src/provider_fetch.rs`、`crates/server/tests/domain_config.rs`

**Interfaces:**
- Consumes: Task 2 的 `ProviderConfig` helpers、`resolved_model_configs`。
- Produces:
  - `ProviderStatus` 新增 `client: ClientKind`、`header_keys: Vec<String>`、`is_custom: bool`（不含 headers 值）。
  - `#[derive(Debug, Clone, Serialize, Deserialize, Default)] pub struct ProviderModelInput { pub id: String, #[serde(default)] pub name: String, #[serde(default)] pub context_window: Option<u32> }`
  - `pub fn validate_provider_id(id: &str) -> Result<()>`：非空、首个字符 `[a-z0-9]`、其余 `[a-z0-9_-]`、长度 ≤64，否则 `AppError::InvalidInput`。
  - `api::provider::setup_provider(state, provider, api_key, base_url, enabled_models, name: Option<String>, client: Option<ClientKind>, headers: Option<BTreeMap<String, String>>, models: Option<Vec<ProviderModelInput>>) -> Result<()>`；`update_provider_config` 同参数形态（`api_key`/`base_url` 为 Option）。
  - `pub fn merge_models(existing: &mut Vec<CachedModel>, fetched: Vec<CachedModel>)`：仅追加 `existing` 中不存在的 id。
  - `provider_fetch::fetch_models(client: ClientKind, base_url: &str, api_key: &str, headers: &BTreeMap<String, String>) -> Result<Vec<CachedModel>, String>`。

- [ ] **Step 1: 写失败测试**

1. `crates/api/src/provider.rs` 测试模块：
   - `custom_provider_status_exposes_keys_not_header_values`：构造 `ProviderConfig{ id:"my-gw", name:"My GW", client:Some(OpenAiCompatible), base_url:"http://x", headers:{"Authorization":"Bearer secret"}, models:[m1], enabled:true, ...}`，断言 `build_provider_statuses` 中存在 id=`my-gw`，`is_custom=true`、`requires_api_key=false`、`configured=true`、`header_keys == ["Authorization"]`，且 `serde_json::to_string(&status).unwrap()` 不含 `"Bearer secret"`。
   - `validate_provider_id_rejects_bad_ids`：`"My GW"`、`""`、`"-a"`、65 个 `a` 均 `Err`；`"my-gateway_1"`、`"custom"` 为 `Ok`。
   - `merge_models_is_non_destructive`：已有 `[{id:"a", name:"Mine", context_window:Some(1)}]`，拉取 `[a(name:"Remote", context:Some(99)), b]`，结果仅两条且 `a` 仍是 `Mine`/`Some(1)`，新增 `b`。
2. `crates/api/src/provider_fetch.rs` 测试：`apply_headers` 可抽出纯函数或直接构造请求；至少断言 `merge_models` 所在行为由 provider 测试覆盖。可加 `normalize_models` 保持现有测试。
3. `crates/server/tests/domain_config.rs`：新增/调整 `provider.setup_provider` 请求带 `name/client/headers/models` 后 `provider.list_providers` 返回该自定义 provider，响应 JSON 不含 header 值。

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one-pkg agent-api custom_provider_status_exposes_keys_not_header_values`
Expected: 编译失败（缺字段/新参数）。

- [ ] **Step 3: 实现**

- `provider.rs`：
  - `ProviderStatus` 加字段；`build_provider_statuses` 先遍历 `PROVIDER_SPECS`（未存储时 `name=spec.label`、`client=spec.client`、`header_keys=[]`、`is_custom=false`），再追加 `config.providers` 中不在预设的条目（`name=entry.display_name()`、`client=entry.resolved_client()`、`header_keys=entry.headers.keys().cloned().collect()`、`is_custom=true`、`requires_api_key=false`、`configured=true`、`enabled=entry.enabled`、`available_models` 取 entry.models）；预设条目若存储覆盖则使用覆盖的 name/client/headers/models。
  - `setup_provider`/`update_provider_config`：校验 `validate_provider_id`；`Option` 字段为 `Some` 时覆盖，`headers` 传 `Some(空 map)` 清空；传入 `models` 时转换为 `CachedModel`（`name` 空则用 id）；保持保存后 `let _ = fetch_provider_models(...).await; resync_registry(state).await;`；新建未知 id 需允许（`ProviderSpec::find` 为 None 时 base_url 为空也可保存）。
  - `fetch_provider_models`：存储条目不存在且不是预设 → `InvalidInput("unknown provider: ...")`；否则 `client`/`base_url`/`headers` 取存储值，缺省回退预设（默认地址/协议）；`api_key` 用 `keychain::resolve_provider_key`；调用新 `fetch_models`；取配置中该 provider 的 `models` 调 `merge_models` 写回并保存；预设首次拉取时如未存储则需先 upsert `ProviderConfig` 再合并保存（同名 id 覆盖预设模板）。
  - `remove_provider`：保持删除配置项 + keychain + 清空指向的 `default_model`；预设/自定义一致。
  - 旧测试 `requires_key_lookup_matches_spec` 删除/更新（不再有 `ModelProvider`）。
- `provider_fetch.rs`：`fetch_models(client, base_url, api_key, headers)`，按 `client` 分派端点和鉴权后统一循环附加 headers；`OpenAi`/`Groq`/`DeepSeek`/`Moonshot`/`OpenAiCompatible` 走 `{openai_models_base}/models` + bearer；其余逻辑保持。
- `server/src/methods/provider.rs`：解析可选 `name`（`optional_str`）、`client`（serde_json 反序列化 `ClientKind`、失败 `invalid_params("client")`）、`headers`（反序列化 `BTreeMap<String,String>`）、`models`（反序列化 `Vec<ProviderModelInput>`），透传给 api；两方法签名同步。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one-pkg agent-api`
Run: `cargo make rust-test-one-pkg agent-server`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/provider.rs crates/api/src/provider_fetch.rs crates/server/src/methods/provider.rs crates/server/tests/domain_config.rs
git commit -m "feat(provider): support custom providers, headers and model merge"
```

---

### Task 4: 前端类型、设置页自定义 provider 表单与模型编辑

**Files:**
- Modify: `crates/desktop/frontend/src/types/index.ts:101-118`
- Modify: `crates/desktop/frontend/src/api/config.ts:35-54`
- Create: `crates/desktop/frontend/src/components/settings/providerForm.ts`
- Create: `crates/desktop/frontend/src/components/settings/__tests__/providerForm.test.ts`
- Modify: `crates/desktop/frontend/src/components/settings/SettingsPage.tsx:260-587`
- Check compile: `SettingsModal.tsx`、`store/modelSlice.ts`

**Interfaces:**
- Consumes: Task 3 RPC 字段 `name/client/headers/models` 与 `ProviderStatus { client, header_keys, is_custom }`。
- Produces:
  - `ProviderModelInput { id: string; name?: string; context_window?: number }`
  - `ProviderStatus` 增加 `client: string; header_keys: string[]; is_custom: boolean`
  - `ProviderSetupParams` 增加 `name?: string; client?: string; headers?: Record<string, string>; models?: ProviderModelInput[]`
  - `providerForm.ts`：`isValidProviderId(id: string): boolean`（`/^[a-z0-9][a-z0-9_-]{0,63}$/`）、`type HeaderRow { key: string; value: string }`、`headerRowsToMap(rows: HeaderRow[]): Record<string, string>`（trim、丢弃空 key、后写覆盖）。

- [ ] **Step 1: 写失败测试**

`providerForm.test.ts`：

```ts
import { describe, expect, it } from 'vitest';
import { headerRowsToMap, isValidProviderId } from '../providerForm';

describe('providerForm', () => {
  it('validates provider ids', () => {
    expect(isValidProviderId('my-gateway_1')).toBe(true);
    expect(isValidProviderId('My GW')).toBe(false);
    expect(isValidProviderId('-a')).toBe(false);
    expect(isValidProviderId('a'.repeat(65))).toBe(false);
  });
  it('converts header rows dropping blanks', () => {
    expect(headerRowsToMap([
      { key: ' X-Org ', value: 'team' },
      { key: '  ', value: 'ignored' },
      { key: 'X-B', value: '' },
    ])).toEqual({ 'X-Org': 'team', 'X-B': '' });
  });
});
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make ui-test-one src/components/settings/__tests__/providerForm.test.ts`
Expected: FAIL（模块不存在）。

- [ ] **Step 3: 实现**

- `providerForm.ts` 实现上述纯函数。
- `types/index.ts`、`api/config.ts`：增加字段并透传；`setupProvider`/`updateProviderConfig` 的 RPC 参数包含 `name/client/headers/models`（`undefined` 由 rpc 序列化省略）。
- `SettingsPage.tsx`：
  - 顶部增加「添加自定义提供商」按钮与新建状态；新建表单含 ID（用 `isValidProviderId` 校验并展示错误）、名称、协议下拉（默认 `openai-compatible`）、Base URL、API Key、Headers 行编辑、模型列表（id/name/context_window）。
  - 列表展示预设 + 自定义，自定义显示「自定义」标记；编辑已有 provider 时可改名称/协议/Base URL/API Key/Headers/模型列表；编辑时 Headers 只显示 `header_keys` 并用新输入整体替换（留空不传 `headers`）；ID 只读。
  - 保存调用 `setupProvider`（新建）/`updateProviderConfig`（编辑），成功后 `fetchModels()`；模型列表仍提供「刷新模型」按钮；预设 hint 保留，去掉 `custom` 提示。
  - 模型表单提交时保留已有 `context_window`，允许手填新增条目。
- 检查 `SettingsModal.tsx` 与 `store/modelSlice.ts` 类型兼容（必要时最小参数透传）。

- [ ] **Step 4: 运行验证**

Run: `cargo make ui-test-one src/components/settings/__tests__/providerForm.test.ts`
Run: `cargo make ui-typecheck`
Expected: PASS / 0 errors。

- [ ] **Step 5: 提交**

```bash
git add crates/desktop/frontend/src
git commit -m "feat(ui): configure custom providers in settings page"
```

---

### Task 5: 收尾验证与流程归档

**Files:**
- Modify: `docs/prd/provider-data-driven.md`（若验证中补充验收状态）
- OpenSpec: `openspec/changes/provider-data-driven/tasks.md`（勾选）
- Test: 全仓验证

- [ ] **Step 1: 全量验证**

Run: `cargo make rust-test`
Run: `cargo make ui-typecheck`
Run: `cargo make docs-check`
Run: `cargo make flow-check`
Run: `cargo make board-check`
Expected: 全部通过（`docs-check` 含注释中文与 IPC 校验、看板校验）。

- [ ] **Step 2: 提交并交付**

```bash
git add -A
git commit -m "chore(provider): verify data-driven provider configuration"
```

按 `docs/agents/business.md` 更新看板卡 `verified: <sha>` / `已完成`，执行 `cargo make change-archive provider-data-driven` 与 `cargo make board-archive`。**不得 `git push`**。
