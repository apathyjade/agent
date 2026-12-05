# Provider 凭证与模型解耦设计

> 状态：已批准
> 日期：2026-12-05
> 相关：`docs/design/2026-12-05-llamacpp-provider-config-design.md`（前置，providers 元数据单源化）

## 1. 背景与动机

产品原则：**provider 层只配置 `api_key` + `base_url`；模型是其派生数据，配置成功后从 provider 的 `/models` 拉取，按需刷新。** 用户不在 provider 设置里"挑选/启用模型"，模型在会话里选。

现状与此冲突：
- `config.models: Vec<ModelConfig>` 既承载凭证（`provider + api_key + base_url`），又承载"哪些模型可选"（人工勾选）。凭证按模型重复存储。
- `ProviderRegistry` 在启动时按 `config.models` 预建「model_id → 客户端」（`crates/llm/src/provider.rs:329`），模型清单随配置冻结，增删模型需重启。
- 设置页要求逐 provider 勾选模型（`SettingsPage.tsx` / `SettingsModal.tsx`），候选清单还是 `PROVIDER_SPECS[].models` 写死的。

会话级模型选择其实已有管线（`session.update_session_model`、`sessionSlice.setModel`、`Session.model_id`），只是可选集合来自 `config.models`。

## 2. 目标 / 非目标 / 反目标

**目标**
- provider 设置 = `api_key` + `base_url` + 启用 + [拉取/刷新模型]，模型只读展示。
- 保存 provider（或点刷新）后对其 `/models` 拉取并缓存；不阻塞 provider 列表。
- 会话从"所有已配置 provider 的缓存模型"里选 `(provider, model)`。
- 非聊天模型（embedding / 意图分类 / 重排 / 新会话默认）：显式配置 → 回退默认模型 → 都没有则提示用户。
- 旧 `config.json` 与旧会话无损迁移。

**非目标**
- 不做本地运行时托管 / 模型下载 / 进程管理。
- 不做跨 provider 智能路由或自动切换。
- 不改聊天主流程的 `resolve_model_id` 优先级语义（intent > persona > session > default）。

**反目标**
- 旧配置无法启动或被静默丢模型。
- 把网络拉取塞进 `list_providers` 造成设置页卡顿。
- 用户已配置的 key 在迁移中丢失。

## 3. 方案（Approach 1：彻底分离凭证与模型）

### 3.1 数据模型（`config.json` schema_version → 2）

```rust
pub struct AppConfig {
    pub providers: Vec<ProviderConfig>,     // 取代 models
    #[serde(default)]
    pub default_model: Option<ModelRef>,    // 系统默认模型
    pub schema_version: u32,                 // 2
    // package/intent/tools 等既有字段不变
}

pub struct ProviderConfig {
    pub id: String,            // "openai"/"anthropic"/"custom"/自定义
    pub api_key: String,       // 空串；真 key 在 keychain（key = provider id）
    pub base_url: String,      // 空则回退 ProviderSpec.default_base_url
    pub enabled: bool,
    #[serde(default)] pub models: Vec<ModelInfo>,        // 拉取缓存
    #[serde(default)] pub models_fetched_at: Option<i64>,// 上次拉取时间
}

pub struct ModelRef { pub provider: String, pub model_id: String }
```

- keychain：从"按 model_id 存"改为"按 provider id 存"（`agent_core::keychain::store_api_key(provider_id, key)`）。
- 会话：`Session` 已有 `model_id`，**新增 `provider: String`**（DB 迁移加列）。运行时用 `(provider, model_id)` 定位客户端。
- `intent.classifier_model_id` / `intent.embedding_model_id` 改为 `Option<ModelRef>`。
- 人设 `model_name` 仍是字符串；解析时结合会话/人设的 provider（见 3.3）。

### 3.2 模型拉取

新增 RPC `provider.fetch_models(provider_id)` → 规范化 `Vec<ModelInfo>`，写入 `ProviderConfig.models` + `models_fetched_at` 并持久化：
- OpenAI 兼容（openai/groq/deepseek/moonshot/siliconflow/zhipu/lmstudio/llamacpp/custom）：`GET {base 去掉 /chat/completions}/models`，`Authorization: Bearer <key>`。
- anthropic：`GET https://api.anthropic.com/v1/models`，头 `x-api-key` + `anthropic-version`。
- gemini：`GET https://generativelanguage.googleapis.com/v1beta/models?key=<key>`。
- ollama：`GET {origin}/api/tags`。
- 统一映射为 `{ id, name }`；忽略非对话模型（embedding/whisper 等）可按 `id` 黑名单过滤（留 builder 决定）。
- 触发：`provider.setup`/`update` 成功后异步拉取；前端"刷新"按钮手动拉。失败静默记日志，保留旧缓存。

### 3.3 客户端解析（注册表改造）

把 `ProviderRegistry` 从"启动时按 `ModelConfig` 预建 `model_id → client`"改为"按 provider 存凭证，`(provider, model)` 惰性构建 + LRU 缓存"：

- `registry.get(provider, model_id)`：查缓存→未命中则用 `ProviderConfig` 凭证 + `ProviderSpec.client` 经 `create_rig_provider_with_approval` 构建，缓存。
- 删除启动期对 `config.models` 的依赖；`resolved_models` / `new_with_approval(&models)` 相应改写。
- `resolve_model_id` 优先级保留，但候选升级为 `ModelRef`：
  `intent ModelRef` > 人设 `(provider, model_name)` > `session (provider, model_id)` > `default_model`。
  纯 `model_id` 跨 provider 的歧义用存储的 provider 消歧。
- 非聊天回退链（embedding / reranker / classifier）：
  `显式 ModelRef` → `default_model` → 返回明确错误（`AppError::Provider("no model configured…")`），由前端提示"请先在设置里配置默认模型或该功能模型"。

### 3.4 设置页 UI

- Providers 区：每 provider 一张卡 = label + api_key + base_url + 启用开关 + [拉取/刷新模型] + 只读模型清单（时间戳）。
- 删除：模型勾选、手动新增模型、按模型配 key/url。
- 新增「默认模型」选择（聚合所有已配置 provider 的缓存模型，按 provider 分组）。
- 高级/意图区：embedding、分类器各选一个 `ModelRef`，留空=使用默认。

### 3.5 会话 UI

- 会话已有模型选择器，改为从聚合缓存列表选 `(provider, model)`；无可用模型时提示"先到设置配置 provider"。
- `session.update_session_model` 扩展为同时存 provider。

### 3.6 迁移（schema_version 1 → 2）

后端一次性迁移（`AppConfig::load_from` 内，迁移前备份 `config.json.bak`）：
1. 遍历旧 `models`，按 provider 分组；每组取首条 `api_key`/`base_url` → `ProviderConfig`；旧模型 id 灌入该 provider 的 `models` 缓存。
2. 同 provider 多个不同 key：取首条带 key 的（记 warn；现实少见）。
3. `default_model` = 旧 `default_model()` 结果 → `ModelRef(model.provider, model.id)`。
4. `intent.classifier_model_id` / `embedding_model_id`：用旧 `models` 的 model→provider 映射转 `ModelRef`；映射不到则置 `None`（走回退链）。
5. 会话 DB：加 `provider` 列，按旧 `models` 的 model→provider 回填；找不到留空（运行时回退默认或提示）。
6. keychain：把旧 `model_id` 键下的 key 迁移到对应 `provider` 键（或首次使用时 `resolve_api_key` 兼容读旧键）。

## 4. 与前置 llamacpp 工作的关系

`PROVIDER_SPECS` 继续作为 provider 模板来源：保留 `id/label/default_base_url/requires_api_key/client`；`models`/`default_model` 降级为"离线兜底/首次种子"或删除。`ClientKind` 仍驱动 `create_rig_provider`。

## 5. 分阶段实现建议

1. 数据模型 + `schema_version=2` 迁移 + keychain 键迁移（纯后端，带迁移测试）。
2. `provider.fetch_models` + 各 provider 规范化 + 缓存。
3. `ProviderRegistry` 惰性解析 + `resolve_model_id` 升级为 `ModelRef` + embedding/reranker 回退链。
4. `api/provider.rs` 重写为 provider CRUD + fetch；删旧 model CRUD 中模型选择部分。
5. 前端设置页改造（provider 卡 + 默认模型 + 高级区）。
6. 会话选择器接聚合列表。
7. 清理：删 `ModelConfig` 依赖、`PROVIDER_SPECS.models` 写死候选、旧勾选逻辑。

## 6. 风险 / 留给 builder

- keychain 双键兼容期：旧 `model_id` 键与新 `provider` 键并存，需一段兼容读。
- 迁移的不可逆性：迁移前强制备份，失败可回滚。
- provider id 冲突：自定义 provider 需稳定唯一 id（uuid 或名称 slug）。
- 模型 id 跨 provider 重复：一律用 `(provider, model)` 消歧，不信任裸 id。
- 现有测试面广（`config`/`provider`/`session`/`state`/`domain_*` 集成测试），迁移需同步更新夹具。
