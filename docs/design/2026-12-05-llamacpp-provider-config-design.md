# 模型 Provider 配置单源化 + llamacpp 支持 — 设计

> 日期：2026-12-05
> 类型：重构 + 功能（MVP，仅连接外部 llama-server）
> 状态：已批准
> 相关：`crates/llm/src/model.rs`、`crates/llm/src/catalog.rs`、`crates/llm/src/rig.rs`、`crates/api/src/provider.rs`、`crates/desktop/frontend/src/components/settings/SettingsPage.tsx`、`crates/desktop/tauri.conf.json`

## 1. 意图与为什么

用户要接入 llama.cpp（`llama-server`），但走 **MVP**：应用不托管进程、不下载模型，只把用户自己跑的 `llama-server` 当成一个 OpenAI 兼容后端连上。

接之前先解决一个结构问题：**provider 元数据现在散在 5 处**，加一个 provider 要改一堆文件，且极易漏：

| 位置 | 内容 | 问题 |
|------|------|------|
| `model.rs:20-56` | `Display` / `FromStr` 各 11 条 match | 重复 id 字符串 |
| `model.rs:78-99` | `default_base_url` 11 条 match | 重复 URL |
| `model.rs:111-125` | `is_compatible_with_openai_api` 11 条 | 重复兼容性判断 |
| `catalog.rs:47-109` | `PROVIDER_OPTIONS` 元组数组 | 又抄一遍 URL/默认模型 |
| `catalog.rs:112-209` | `PROVIDER_MODELS` 数组 | 模型清单单独维护 |
| `api/provider.rs:63,161,241` | `*id != "ollama" && *id != "lmstudio"` | `requires_api_key` 硬编码 3 次 |
| 前端 | `providerHints` / 颜色映射（`SettingsPage.tsx:194-223`、`SettingsModal.tsx:149-151`） | 再抄一遍 |

目标：把**元数据**收敛为单一事实源，让"新增一个 OpenAI 兼容 provider"尽量只改一处；在此之上加 `llamacpp`。

## 2. 目标

- 引入 `ProviderSpec` 作为 provider 元数据唯一来源（id / 展示名 / 默认 base_url / 默认模型 / 候选模型 / 是否需 key / 底层客户端类型）。
- `ModelProvider` 的 `default_base_url`、`is_compatible_with_openai_api`、`requires_api_key` 全部改为从 spec 派生，不再逐条复制。
- `rig.rs` 的工厂按 `spec.client`（客户端类型）分派，而不是按 11 个枚举变体分派；OpenAI 兼容类 provider 共用一条分支。
- 新增 `llamacpp` provider：默认 `http://localhost:9931/v1/chat/completions`，无需 API key，OpenAI 兼容。该端点**同时覆盖**裸 `llama-server` 与官方 **Llama 桌面 App（llama.app）**——两者底层同一套 llama.cpp server。
- `tauri.conf.json` 的 `connect-src` 增加 `http://localhost:9931`（并为旧版 `llama-server` 保留/追加 `http://localhost:8080`）。
- 前端补 `llamacpp` 的颜色与提示文案。

## 3. 非目标

- **不做** llama 运行时托管（启动/停止 `llama-server` 进程）。
- **不做** 模型下载 / GGUF 管理 / 端口协商 / 健康探测。
- **不改** `ModelConfig` 字段、不改 CRUD 接口（`get_models` / `add_model` / `update_model` / `setup_provider` 签名不变）。
- **不改** `config.json` 结构与 `schema_version`（新增枚举变体是向后兼容的，旧配置照常读取）。
- 不改 Rig 版本、不改工具/审批/意图等无关模块。

## 4. 备选方案与取舍

| 方案 | 做法 | 取舍 |
|------|------|------|
| A 最小 | 在现有 5 处各补一行 `llamacpp` | 最快；重复继续扩散，下次加 provider 仍是 6 文件 |
| **B 单源 ProviderSpec（已选）** | 元数据收敛到 `ProviderSpec` 表；enum 保留做类型判别；rig 按 client 类型分派 | 一次性重构；元数据只维护一份；兼容类 provider 加一行即可 |
| C 折中 | 保留 enum match，另加 spec 表只喂 UI | 改动小；"加 provider 改几处"的问题仍在 |

选 **B**：正好覆盖"优化配置模块 + 重构 + 加 llamacpp"三件事，且不动持久化结构。

## 5. 设计细节

### 5.1 ProviderSpec（新，放在 `crates/llm/src/catalog.rs`）

```rust
/// 底层用哪个 Rig client 构造；决定 rig.rs 的分派。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKind {
    OpenAi,            // rig 原生 OpenAI client
    Anthropic,
    Gemini,
    Groq,
    DeepSeek,
    Moonshot,
    Ollama,
    OpenAiCompatible,  // rig OpenAI Chat Completions client + 自定义 base_url
}

/// 单个 provider 的元数据（唯一事实源）。
pub struct ProviderSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub default_base_url: &'static str,
    pub default_model: &'static str,
    pub models: &'static [&'static str],
    pub requires_api_key: bool,
    pub client: ClientKind,
}

pub const PROVIDER_SPECS: &[ProviderSpec] = &[ /* 12 条，含 llamacpp */ ];

impl ProviderSpec {
    pub fn find(id: &str) -> Option<&'static ProviderSpec> { ... }
}
```

`PROVIDER_OPTIONS` / `PROVIDER_MODELS` 删除，改由 `PROVIDER_SPECS` 供给（目前仅 `api/provider.rs` 使用，替换成本低）。

### 5.2 `ModelProvider`（`model.rs`）

保留枚举（类型安全、序列化不变、`state.rs` 等处照常用），但：

- `as_str()`：唯一一条 变体→id 的 match（= 原 `Display`）。
- `Display` 委托 `as_str()`；`FromStr` 保留一条 字符串→变体 match（加 `llamacpp`）。
- `spec() -> &'static ProviderSpec`：`ProviderSpec::find(self.as_str())`，找不到则 `expect`（编译期常量表保证存在）。
- `default_base_url()`、`is_compatible_with_openai_api()`、`requires_api_key()` 委托 `spec()`，删除 3 段重复 match。
- 新增变体 `LlamaCpp`。

### 5.3 工厂分派（`rig.rs:348-467`）

把 `match model.provider { ... }` 改成 `match model.provider.spec().client { ... }`：

- `OpenAi` / `Anthropic` / `Gemini` / `Groq` / `DeepSeek` / `Moonshot` / `Ollama` → 沿用现有各自 client 逻辑。
- `OpenAiCompatible` → 现有 Zhipu/SiliconFlow/LMStudio/Custom 那条分支（`strip_api_suffix` + `OpenAIConfig.with_base_url`）。
- `llamacpp` 归入 `OpenAiCompatible`，**rig.rs 无需为它新增分支**。

结果：以后再加一个 OpenAI 兼容 provider，只改 `PROVIDER_SPECS` + 枚举三行，不碰 `rig.rs` / `api/provider.rs`。

### 5.4 `api/provider.rs`

- `list_providers` 改为遍历 `PROVIDER_SPECS`（用 `spec.label` / `default_base_url` / `default_model` / `models`）。
- `requires_api_key` 的 3 处硬编码（`63` / `161` / `241`）改为 `ProviderSpec::find(&id).map(|s| s.requires_api_key).unwrap_or(true)`。

### 5.5 llamacpp 条目（覆盖 Llama 桌面 App 与 llama-server）

```rust
ProviderSpec {
    id: "llamacpp",
    label: "Llama / llama.cpp (本地)",
    default_base_url: "http://localhost:9931/v1/chat/completions",
    default_model: "local-model",
    models: &["local-model"],
    requires_api_key: false,
    client: ClientKind::OpenAiCompatible,
}
```

说明：

- **端口 9931** 是 2026-10 起 llama.cpp 官方默认（`llama-server` 与 Llama 桌面 App 都一样）；旧版 `llama-server` 仍默认 8080。`base_url` 在 UI 里可编辑，用户改一行即可适配旧版或自定义端口，所以默认值只取当前官方基线。
- **Llama 桌面 App（llama.app）** 是 llama.cpp 团队 + Hugging Face 的官方托盘应用，后台加载模型并对 `localhost:9931/v1` 暴露 OpenAI 兼容 API，因此**不需要单独再加一个 provider**；`llamacpp` 一个 preset 同时服务「桌面 App」和「命令行 server」两种用法。
- Llama App 会规范 API 的模型标识（`/v1/models` 里的 id 与加载的模型相关），MVP 不做自动发现，用户把实际模型 id 填进模型名即可（默认占位 `local-model`）。

### 5.6 前端与 CSP

- `SettingsPage.tsx` 的 `getProviderColor` / `providerHints`、`SettingsModal.tsx` 的颜色映射各加 `llamacpp` 一项（提示：本地 llama-server，无需 API Key，默认 8080）。
- `tauri.conf.json:24` 的 `connect-src` 追加 `http://localhost:9931`，并为旧版保留 `http://localhost:8080`。

## 6. 影响面

| 文件 | 改动 |
|------|------|
| `crates/llm/src/catalog.rs` | 新增 `ClientKind` / `ProviderSpec` / `PROVIDER_SPECS`；删除两个旧数组 |
| `crates/llm/src/model.rs` | `spec()` 派生；删 3 段重复 match；加 `LlamaCpp` + `as_str`/`FromStr` |
| `crates/llm/src/rig.rs` | 改按 `spec().client` 分派 |
| `crates/api/src/provider.rs` | 改用 `PROVIDER_SPECS`；`requires_api_key` 走 spec |
| `crates/desktop/frontend/.../SettingsPage.tsx`、`SettingsModal.tsx` | 加 llamacpp 颜色/提示 |
| `crates/desktop/tauri.conf.json` | CSP 加 8080 |
| 测试 | 见 §7 |

## 7. 测试策略（先失败测试，再实现）

- `crates/llm`：`PROVIDER_SPECS` 里每个 id 都能 `find`；每个 `ModelProvider` 变体都有对应 spec；`Display`/`FromStr` 往返一致。
- `llamacpp`：`default_base_url` 含 `:9931`、`requires_api_key == false`、`is_compatible_with_openai_api == true`。
- `create_rig_provider` 用 `LlamaCpp` + 无 key 能构造成功（不实际发请求）。
- 配置兼容：用不含 `llamacpp` 的旧 `config.json` 反序列化成功（`schema_version` 不变）。
- 现有 `crates/desktop/tests/llm_tests.rs` 保持通过。
- 命令：`cargo make rust-test`、`cargo make rust-clippy`、`cargo make ui-typecheck`。

## 8. 已定边界 / 交给 builder

- **已定**：只做元数据单源化，不动 `ModelConfig` 字段与 CRUD；不做迁移。
- **已定**：`llamacpp` 单 preset 覆盖 Llama 桌面 App 与 llama-server（同端点同端口），不另设重复 provider；默认端口 9931，`base_url` 可改以适配旧版 8080 或自定义端口。
- 交给 builder：`ProviderSpec` 字段命名与文件位置（`catalog.rs` 内 vs 新 `spec.rs`）、前端提示文案措辞、是否顺手把 `ProviderStatus` 的字段也改成直接投影 spec。
