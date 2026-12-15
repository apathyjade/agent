# 数据驱动模型提供商配置设计

日期：2026-12-15
状态：待批准

## 意图与原因

当前模型提供商由三处 Rust 硬编码定义：`crates/llm/src/model.rs` 的 `ModelProvider` 枚举、`crates/llm/src/catalog.rs` 的静态 `PROVIDER_SPECS`，以及 `crates/llm/src/rig.rs` 按枚举 `spec().client` 的分派。用户只能配置 12 家内置 provider 的 key/base_url，无法添加任意自定义 provider，也无法手填模型清单与上下文窗口。

目标：把 provider 变成配置数据，内置 12 家降级为「新建时的预设模板」，运行时一律按配置中的 provider id、协议、地址与模型清单工作；模型继续以 `(provider id, model id)` 引用。

## 目标

- 删除 `ModelProvider` 枚举；`ModelConfig.provider` 改为 `String`（provider id）。
- `ProviderConfig` 成为完整声明：`id`、`name`、`client`（协议）、`api_key`、`base_url`、`headers`、`enabled`、`models`。
- 支持添加/编辑/删除自定义 provider；模型条目可手填（id/name/context_window），也可从 `/models` 拉取并合并。
- `rig.rs` 按保存的 `client` 协议分派，未知/自定义默认 `OpenAiCompatible`。
- 旧配置兼容迁移到 `schema_version = 3`，不丢失凭证、地址、缓存模型与默认模型。
- 设置页支持添加自定义 provider，以及编辑名称、协议、Base URL、Headers 与模型列表。

## 非目标

- 不接 models.dev 目录、不做 provider npm SDK 安装、不做 `auth` 子命令。
- 不改会话里 `(provider, model)` 的引用格式与模型选择交互。
- 不新增 `ClientKind` 之外的协议类型。
- 不改内置预设的默认地址与默认模型清单内容。

## 反目标

- 升级后丢失已有 provider 的 key、base_url、缓存模型或默认模型。
- 日志或接口回显中泄露 api_key / header 值（header 值与 api_key 同样视为只写）。
- 未知 provider id 被吞掉或静默回退成内置模板。

## 约束

- Rig 0.46 的 `OpenAIConfig` 没有自定义请求头 hook：`headers` 本期持久化并用于 `/models` 拉取，聊天请求暂不发送；需在代码注释与文档中注明该限制。
- keychain 按 provider id 存取，自定义 id 沿用同一通道。
- `AppConfig` / `ProviderConfig` 新增字段全部 `#[serde(default)]`，结构体不加 `deny_unknown_fields`。
- 配置、RPC、前端 types/store/页面需同步修改。
- 遵循仓库质量门：先建任务卡、OpenSpec change（按 `docs/agents/business.md`），TDD，完成前跑对应测试与 `cargo make docs-check`。

## 方案

- **A. 预设目录 + 配置覆盖（已选）**：provider 实例是配置数据；`PROVIDER_SPECS` 只做预设模板，存储的 `ProviderConfig` 覆盖/扩展预设；删除枚举，运行时读配置字段。
- B. 完全去内置目录：纯用户自定义配置，首次使用体验差且迁移成本高，放弃。
- C. 枚举 + `custom:<id>` 混合：自定义 provider 仍是二等公民，达不到数据驱动，放弃。

## 设计

### 1. 协议枚举与模型配置（crates/llm）

- `ClientKind` 保持不变，新增 `Serialize/Deserialize`（小写 kebab-case：`openai`、`anthropic`、`gemini`、`groq`、`deepseek`、`moonshot`、`ollama`、`openai-compatible`）。
- 删除 `ModelProvider` 及其 `Display`/`FromStr`/`ALL_PROVIDERS`；`ProviderSpec` 与 `PROVIDER_SPECS` 保留，仅作为预设模板。
- `ModelConfig`：
  - `provider: String`；
  - 新增 `client: ClientKind`；
  - 新增 `headers: std::collections::BTreeMap<String, String>`（默认空）。
- `create_rig_provider_with_approval` 改为 `match model.client`；不再访问 `model.provider.spec()`。各分支逻辑保持不变，`OpenAiCompatible` 继续使用 `effective_base_url()` 与剥离后缀逻辑。

### 2. 配置结构（crates/api/src/config.rs）

`ProviderConfig` 新增字段（全部 `#[serde(default)]`）：

- `name: String` —— 展示名，空时回退预设 label 或 id。
- `client: Option<ClientKind>` —— 为空时按 id 查 `ProviderSpec`，再回退 `OpenAiCompatible`。
- `headers: std::collections::BTreeMap<String, String>` —— 自定义请求头。

`resolved_model_configs()` 与 `session.rs::build_model_config()` 不再 parse `ModelProvider`：

- `ModelConfig.provider = provider.id.clone()`
- `ModelConfig.client = provider.resolved_client()`（helper：`client` → preset `spec.client` → `OpenAiCompatible`）
- `ModelConfig.headers = provider.headers.clone()`

迁移：`migrate_config()` 保留 v1→v2；v2→v3 为每个已存 provider 补 `name`（预设 label 或 id）与 `client`（预设 client 或 `OpenAiCompatible`），`schema_version = 3`。幂等：`>= 3` 直接返回。旧文件中缺失字段在迁移前通过 `Option`/default 正常反序列化。

### 3. Provider 服务与 RPC（crates/api/src/provider.rs、provider_fetch.rs、crates/server/src/methods/provider.rs）

- `ProviderStatus` 增加：`name`（已是显示名）、`client`、`header_keys: Vec<String>`、`is_custom: bool`；`id` 为 provider id。`api_key` 与 header 值均不回传（只写）；前端编辑时只见 key 列表，重填即整体覆盖。
- 内置预设移除 `custom` 条目（`PROVIDER_SPECS` 不再含 id=`custom`）：数据驱动后它由「添加自定义提供商」取代；旧配置里已存的 `custom` provider 按自定义条目继续保留（client 回退 `OpenAiCompatible`）。
- `build_provider_statuses`：
  - 先遍历 `PROVIDER_SPECS` 生成预设条目（合并存储覆盖，未存储时 `configured=false`、`enabled=false`，available_models 回退预设 models）。
  - 再追加存储中 id 不在预设里的自定义条目（`is_custom=true`，`requires_api_key=false`，`configured=true`，`enabled` 取存储值）。
  - 自定义 provider 的 `available_models` 直接取配置里的 `models`。
- `setup_provider` / `update_provider_config` 扩展可选参数：`name`、`client`、`headers`、`models`。`None`/缺省保持原值；`Some` 覆盖（`headers` 传 `{}` 表示清空，传 map 表示整体替换）。保留旧参数与旧 RPC 名称，`provider` 为 id。`enabled_models` 继续兼容忽略。保存成功后仍自动触发一次 `fetch_provider_models`（失败忽略，保留旧缓存）。
- 自定义 provider id 校验：非空，仅 `[a-z0-9][a-z0-9_-]*`，长度 ≤64；与预设 id 冲突时视为编辑/覆盖预设。`provider.remove_provider` 对预设清理存储覆盖并删除 keychain（恢复未配置态），对自定义则彻底删除并清理 keychain；`default_model` 指向被移除 provider 时清空，其余会话/意图引用不主动清理，使用时按 provider 不存在报错。
- `fetch_provider_models`：
  - 从存储读取 `provider`（不再仅查 `ProviderSpec`）；预设未存储时用 `spec.default_base_url` 作为地址与 `spec.client` 作为协议。
  - `provider_fetch::fetch_models` 改为接收 `client: ClientKind`、`base_url`、`api_key`、`headers`，按 `client` 分派端点与鉴权，并把 headers 附加到请求。
  - 拉取结果与现有 `provider.models` **按 id 非破坏性合并**：仅补充远程新增的 id；已存在的条目一律保留（id、name、context_window 均以现有配置为准）；远程结果里没有的手填模型保留。不引入来源标记。
- RPC 参数解析在 `crates/server/src/methods/provider.rs` 增加对应可选字段（`name`、`client`、`headers`、`models`），沿用 `params` 工具函数。

### 4. 设置页（crates/desktop/frontend）

- `types/index.ts`：`ProviderStatus` 增加 `client/header_keys/is_custom`（已有 `name`）；新增 `ProviderModelInput { id; name?; context_window? }` 与 `ProviderSetupParams` 的可选字段（`name/client/headers/models`）。
- `api/config.ts`：`setupProvider` / `updateProviderConfig` 透传新字段。
- `SettingsPage.tsx` 模型提供商 Tab：
  - 左侧列表继续展示预设 + 自定义（自定义带标记）；顶部增加「添加自定义提供商」按钮。
  - 新建/编辑表单字段：ID（新建时必填，编辑时只读）、名称、协议（select：OpenAI 兼容/OpenAI/Anthropic/Gemini/Groq/DeepSeek/Moonshot/Ollama）、Base URL、API Key、Headers（键值对增删；编辑时仅显示既有 key，重填即整体替换，留空保持不变）、模型列表（手填 id/name/context_window +「刷新模型」调用现有 fetch，保存后也会自动拉取一次）。
  - 自定义提供商保存后再刷新模型（`fetch_provider_models` 只读已存储配置）；新表单的「保存」调用即先落盘再拉取。
  - 预设 hint 保留在前端映射或由 `ProviderStatus` 提供，未知自定义不显示。
- `store` 中 provider 相关 action 透传新字段并在保存后刷新 `fetchModels()`。

### 5. 测试与验证

- `crates/llm`：更新 model/catalog 测试（无枚举解析）；新增 `rig` 对自定义 `OpenAiCompatible` provider 构造成功的测试；`provider.rs` 测试配置更新。
- `crates/llm` 与 `crates/desktop/tests/llm_tests.rs`：`ModelConfig` 构造补 `provider: String`、`client`、`headers`。
- `crates/api`：新增 `ProviderConfig` v2→v3 迁移测试；`build_provider_statuses` 含自定义 provider 测试；`resolved_model_configs` 传递 client/headers 测试；`provider_fetch` 按 client 分派与带 headers（可测的请求构造纯函数/头合并函数）测试。
- `crates/server`：`domain_config.rs` 的 `provider.list_providers` 断言更新。
- 前端：`cargo make ui-typecheck`、相关 `ui-test`。
- 完成后跑 `cargo make rust-test`（至少相关 crate 测试）与 `cargo make docs-check`。

## 已定决策（构建前审查后确定）

- header 值与 api_key 同为只写：`ProviderStatus` 只回传 `header_keys`，不回传值。
- 自定义 provider 的 `requires_api_key` 恒为 `false`（允许本地/网关无 key）；`configured` 以「已存在于配置」为准。
- 移除预设同时删除 keychain 中的 key；移除自定义只清 `default_model`，不清理会话/意图中的悬空引用（使用时显式报错）。
- 保存触发自动拉取，但模型合并是非破坏的：已有条目永远保留、仅补新 id，不引入来源标记。
- 内置 `custom` 预设从模板列表移除，旧的 `custom` 配置按自定义 provider 保留。
- 预设 provider 允许修改协议，改动存于配置覆盖项。

以下留给构建者自行定夺并记录：

- 自定义 provider 表单默认协议（建议 `openai-compatible`）。
- Headers 输入 UI 的空行过滤与去重规则、Header key 大小写处理。
- `provider_fetch` 的 headers 附加实现方式（每次请求构造 `reqwest::RequestBuilder`）。
