//! 应用配置（`config.json`）。
//!
//! 这是唯一一份跨进程持久化的应用级配置：模型列表、启用的工具、MCP
//! server 定义、工作流变量与运行时安装设置。会话级、意图级配置不在这里，
//! 它们在 SQLite 里。
//!
//! 兼容性约定：所有新增字段都必须带 `#[serde(default)]`，且结构体不能加
//! `deny_unknown_fields`——用户机器上的旧配置必须永远能加载，不能因为一个
//! 废弃字段就让应用起不来。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use agent_core::error::{AppError, Result};
use agent_features::mcp::config::McpServerConfig;
use agent_llm::catalog::{ClientKind, ProviderSpec};
use agent_llm::model::ModelConfig;

/// 该 base URL 是否指向 OpenCode 网关（Zen / Go）。
fn is_opencode_url(url: &str) -> bool {
    url.trim()
        .to_ascii_lowercase()
        .contains("opencode.ai")
}

/// 系统默认模型 / 功能模型的引用：provider id + 发给 provider 的模型名。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelRef {
    pub provider: String,
    pub model_id: String,
}

/// provider 拉取到的模型缓存项。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CachedModel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub context_window: Option<u32>,
}

/// 单个 provider 的凭证 + 模型缓存（v2 起取代按模型分散存储的凭证）。
///
/// v3 起额外保存展示名、协议与附加请求头；未存储的预设 provider 由
/// [`ProviderSpec`] 补齐默认值。header 值与 api_key 同为只写。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    /// 用户自定义展示名；为空时回退预设 label 或 id。
    #[serde(default)]
    pub name: String,
    /// 覆盖预设的底层客户端协议；`None` 时按id查预设，未知则 OpenAI 兼容。
    #[serde(default)]
    pub client: Option<ClientKind>,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub base_url: String,
    /// 附加请求头（只写；对外只暴露键名）。
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub models: Vec<CachedModel>,
    #[serde(default)]
    pub models_fetched_at: Option<i64>,
}

impl ProviderConfig {
    /// 实际生效的客户端协议：配置覆盖 → 预设 → OpenAI 兼容兜底。
    ///
    /// 旧配置可能把 OpenCode Go 存成 `openai-compatible` + opencode.ai 地址；
    /// 这里按 base URL 识别为 [`ClientKind::OpenCodeGo`]，否则请求缺少
    /// `x-opencode-session` 会被网关以 400 拒绝。
    pub fn resolved_client(&self) -> ClientKind {
        let client = self
            .client
            .or_else(|| ProviderSpec::find(&self.id).map(|spec| spec.client))
            .unwrap_or(ClientKind::OpenAiCompatible);
        if client == ClientKind::OpenAiCompatible && is_opencode_url(&self.base_url) {
            ClientKind::OpenCodeGo
        } else {
            client
        }
    }

    /// 展示名：自定义名 → 预设 label → id。
    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        if let Some(spec) = ProviderSpec::find(&self.id) {
            return spec.label.to_string();
        }
        self.id.clone()
    }
}

fn default_enabled() -> bool {
    true
}

/// 反序列化 `Option<ModelRef>`，兼容旧版裸字符串。
///
/// 旧配置里 `classifier_model_id` / `embedding_model_id` 是纯字符串，无法确定
/// provider；这里转成 `provider` 为空的 `ModelRef`，运行时按模型缓存推断。
fn de_opt_model_ref<'de, D>(deserializer: D) -> std::result::Result<Option<ModelRef>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(text)) if !text.trim().is_empty() => Some(ModelRef {
            provider: String::new(),
            model_id: text,
        }),
        Some(serde_json::Value::String(_)) => None,
        Some(other) => serde_json::from_value(other).ok(),
    })
}

/// 反序列化旧版按模型存储的 `models` 列表。
///
/// v1 配置里的模型条目没有 `client` / `headers` 字段；按 provider id 查预设
/// 补出协议，未匹配预设时回退 OpenAI 兼容，保证旧配置能加载。
fn de_legacy_models<'de, D>(deserializer: D) -> std::result::Result<Vec<ModelConfig>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let values: Vec<serde_json::Value> = Vec::deserialize(deserializer)?;
    let mut out = Vec::with_capacity(values.len());
    for mut value in values {
        if let Some(obj) = value.as_object_mut() {
            if !obj.contains_key("client") {
                let pid = obj
                    .get("provider")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let client = ProviderSpec::find(pid)
                    .map(|spec| spec.client)
                    .unwrap_or(ClientKind::OpenAiCompatible);
                if let Ok(client_value) = serde_json::to_value(client) {
                    obj.insert("client".to_string(), client_value);
                }
            }
            if !obj.contains_key("headers") {
                obj.insert("headers".to_string(), serde_json::json!({}));
            }
        }
        out.push(serde_json::from_value(value).map_err(serde::de::Error::custom)?);
    }
    Ok(out)
}

/// 应用级配置，序列化为 `<config_dir>/agent/config.json`。
///
/// 字段全部是「用户可见设置」；运行时状态（缓存、连接句柄）不放这里。
/// 写入只通过 [`AppConfig::save`]，避免并发调用方各自持有过期副本。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// 旧版按模型存的配置；仅用于 v1→v2 迁移，不再序列化。
    #[serde(
        default,
        rename = "models",
        skip_serializing,
        deserialize_with = "de_legacy_models"
    )]
    pub legacy_models: Vec<ModelConfig>,
    /// provider 凭证 + 模型缓存（v2 起为唯一数据源）。
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
    /// 系统默认模型；非聊天功能回退用。
    #[serde(default)]
    pub default_model: Option<ModelRef>,
    /// 全局启用的工具名，与 `ToolRegistry` 中的注册名一致。
    pub enabled_tools: Vec<String>,
    /// 配置 schema 版本，用于一次性迁移；缺字段视为 0（旧配置）。
    #[serde(default)]
    pub schema_version: u32,
    /// 已配置的 MCP server，启动时按 `startup` 策略决定是否自动连接。
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
    /// 工作流变量，注入到步骤参数时可见。
    #[serde(default)]
    pub workflow_vars: std::collections::HashMap<String, String>,
    /// 工作流密钥，只在执行期使用，读取接口永远不回传值。
    #[serde(default)]
    pub workflow_secrets: std::collections::HashMap<String, String>,
    /// 内置运行时的自定义安装目录。
    /// 为 None 时使用 `<app_data_dir>/agent/runtimes/`。
    #[serde(default)]
    pub runtime_install_dir: Option<String>,
    /// 下载运行时时使用的可选 HTTP 代理，例如 "http://127.0.0.1:7890"。
    #[serde(default)]
    pub download_proxy: Option<String>,
    /// 每种运行时的当前版本管理器。
    /// Key = 运行时类型字符串（如 "node"），Value = 管理器 id（如 "fnm"）。
    #[serde(default)]
    pub active_managers: std::collections::HashMap<String, String>,
    /// 每种运行时持久化的默认版本。
    /// Key = 运行时类型字符串（如 "node"），Value = 精确版本（如 "20.18.3"）。
    #[serde(default)]
    pub runtime_defaults: std::collections::HashMap<String, String>,
    /// 应用级意图路由开关。单个意图的配置存在 `intents` 表里，不在配置文件中。
    #[serde(default)]
    pub intent: IntentAppConfig,
    /// 统一回合执行器（TurnHarness）的预算配置。
    #[serde(default)]
    pub harness: HarnessAppConfig,
    /// 配置文件所在目录；仅在进程内使用，不序列化。
    ///
    /// 由 [`AppConfig::load_from`] 注入，`save()` 据此写回同一目录。为空时
    /// 回退到系统默认配置目录。
    #[serde(skip)]
    pub config_dir: Option<PathBuf>,
}

/// 应用级意图路由开关。
///
/// 这里的值对所有意图生效；单意图覆盖（模型、工具白名单等）在数据库里。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentAppConfig {
    /// 总开关：关闭时所有消息都按普通聊天处理，路由完全跳过。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 分类使用的模型；`None` 表示沿用默认模型。
    #[serde(default, deserialize_with = "de_opt_model_ref")]
    pub classifier_model_id: Option<ModelRef>,
    /// 意图召回使用的 embedding 模型。`None` 表示
    /// `text-embedding-3-small`。
    #[serde(default, deserialize_with = "de_opt_model_ref")]
    pub embedding_model_id: Option<ModelRef>,
    /// 已退役：embedding 双阈值不再参与拆解；仅为兼容旧 `config.json` 保留。
    #[serde(default = "default_embedding_floor")]
    pub embedding_floor: f32,
    /// 已退役：仅为兼容旧 `config.json` 保留。
    #[serde(default = "default_embedding_margin")]
    pub embedding_margin: f32,
    /// 已退役：`auto` 模式与领域先验排序加成已移除；仅为兼容旧配置保留。
    #[serde(default = "default_prior_boost")]
    pub prior_boost: f32,
    /// 是否启用意图拆解（沿用原名，默认开启）。
    #[serde(default = "default_true")]
    pub llm_rerank_enabled: bool,
    /// LLM 重排的硬超时（毫秒）。
    #[serde(default = "default_llm_timeout_ms")]
    pub llm_timeout_ms: u64,
    /// LLM 结果置信度偏低时，是否允许执行只读探针。
    #[serde(default = "default_true")]
    pub probe_enabled: bool,
    /// 只读探针的硬超时（毫秒）。
    #[serde(default = "default_probe_timeout_ms")]
    pub probe_timeout_ms: u64,
    /// 已退役：探针不再做二次重排；仅为兼容旧 `config.json` 保留。
    #[serde(default = "default_second_rerank_min_budget_ms")]
    pub second_rerank_min_budget_ms: u64,
    /// 单次路由决策的墙钟总预算（毫秒）。
    #[serde(default = "default_routing_budget_ms")]
    pub routing_budget_ms: u64,
    /// 单回合路由的硬超时（毫秒）；超时按 `Unavailable` 处理。
    #[serde(default = "default_route_timeout_ms")]
    pub route_timeout_ms: u64,
    /// 是否按回合路由（灰度开关）。关闭时不产出回合意图事件，也不生成计划预览。
    #[serde(default)]
    pub per_turn_routing: bool,
    /// 是否启用三级路由中的 `orchestrate`（默认关闭，关闭时行为不变）。
    #[serde(default)]
    pub orchestrate: bool,
    /// 单回合最多允许的澄清轮数。
    #[serde(default = "default_clarify_max_rounds")]
    pub clarify_max_rounds: u32,
}

/// 追加一个不重复的工具名。
fn push_unique(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|item| item == name) {
        list.push(name.to_string());
    }
}

fn default_embedding_floor() -> f32 {
    0.55
}

fn default_embedding_margin() -> f32 {
    0.05
}

fn default_prior_boost() -> f32 {
    0.04
}

/// 单次 LLM 拆解的默认超时。
///
/// 实测慢模型（如 deepseek-v4-pro）的拆解往返在 4s 左右，8s 及以下会周期性
/// 撞超时并把结果吞成零意图。这里留出足够余量，避免把「模型慢」误判成
/// 「模型说没有意图」。
fn default_llm_timeout_ms() -> u64 {
    20000
}

fn default_probe_timeout_ms() -> u64 {
    1500
}

fn default_second_rerank_min_budget_ms() -> u64 {
    1200
}

/// 单次路由的总预算；必须大于 [`default_llm_timeout_ms`]，给探针留空间。
fn default_routing_budget_ms() -> u64 {
    25000
}

/// 单回合路由的硬超时：宁可退回普通聊天，也不要卡住发送。
fn default_route_timeout_ms() -> u64 {
    3000
}

/// 澄清最多问三轮；到上限就按现有信息继续。
fn default_clarify_max_rounds() -> u32 {
    3
}

/// 上一版默认超时：会被旧配置原样写进 `config.json`，加载时迁移掉。
/// 2500 / 6000 是最早的一版，8000 / 12000 是上一版，都必须能迁移到当前值。
const LEGACY_LLM_TIMEOUT_MS: [u64; 2] = [2500, 8000];
const LEGACY_ROUTING_BUDGET_MS: [u64; 2] = [6000, 12000];

impl IntentAppConfig {
    /// 把历史默认超时迁移到当前默认值。
    ///
    /// 旧配置把 2500 / 8000 与 6000 / 12000 固化在文件里，只改 [`Default`] 对
    /// 已有安装无效。只迁移恰好等于旧默认值的字段：用户显式改过的值保持
    /// 不变。返回是否发生了迁移，调用方据此决定是否写回磁盘。
    pub fn migrate_legacy_timeouts(&mut self) -> bool {
        let mut migrated = false;

        if LEGACY_LLM_TIMEOUT_MS.contains(&self.llm_timeout_ms) {
            self.llm_timeout_ms = default_llm_timeout_ms();
            migrated = true;
        }
        if LEGACY_ROUTING_BUDGET_MS.contains(&self.routing_budget_ms) {
            self.routing_budget_ms = default_routing_budget_ms();
            migrated = true;
        }

        migrated
    }
}

impl Default for IntentAppConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            classifier_model_id: None,
            embedding_model_id: None,
            embedding_floor: default_embedding_floor(),
            embedding_margin: default_embedding_margin(),
            prior_boost: default_prior_boost(),
            llm_rerank_enabled: true,
            llm_timeout_ms: default_llm_timeout_ms(),
            probe_enabled: true,
            probe_timeout_ms: default_probe_timeout_ms(),
            second_rerank_min_budget_ms: default_second_rerank_min_budget_ms(),
            routing_budget_ms: default_routing_budget_ms(),
            route_timeout_ms: default_route_timeout_ms(),
            per_turn_routing: false,
            orchestrate: false,
            clarify_max_rounds: default_clarify_max_rounds(),
        }
    }
}

/// 统一回合执行器的预算配置。
///
/// 所有字段带 `#[serde(default)]`，缺失 `harness` 段的旧配置按默认值加载。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HarnessAppConfig {
    /// 单段工具循环允许的最大回合数。
    pub per_segment_turns: u32,
    /// 单次用户请求最多执行的段数。
    pub max_segments: u32,
    /// 单次用户请求累计的最大回合数。
    pub total_turns: u32,
    /// 墙钟总预算（秒）；0 表示不限制。
    pub wall_time_limit_secs: u64,
}

impl Default for HarnessAppConfig {
    fn default() -> Self {
        Self {
            per_segment_turns: 40,
            max_segments: 5,
            total_turns: 200,
            wall_time_limit_secs: 0,
        }
    }
}

impl HarnessAppConfig {
    /// 转换为执行内核使用的纯值预算。
    pub const fn to_budget(&self) -> crate::turn_harness::HarnessBudget {
        crate::turn_harness::HarnessBudget {
            per_segment_turns: self.per_segment_turns as usize,
            max_segments: self.max_segments as usize,
            total_turns: self.total_turns as usize,
            wall_time_limit_secs: self.wall_time_limit_secs,
        }
    }
}

fn default_true() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            legacy_models: vec![
                ModelConfig {
                    id: "default-openai".to_string(),
                    name: "gpt-5.5".to_string(),
                    display_name: "GPT-5.5".to_string(),
                    provider: "openai".to_string(),
                    client: ClientKind::OpenAi,
                    headers: BTreeMap::new(),
                    api_key: String::new(),
                    base_url: None,
                    is_default: true,
                    enabled: true,
                    context_window: Some(1_000_000),
                    max_tokens: Some(128_000),
                },
                ModelConfig {
                    id: "default-ollama".to_string(),
                    name: "llama3.3".to_string(),
                    display_name: "Llama 3.3 (Ollama)".to_string(),
                    provider: "ollama".to_string(),
                    client: ClientKind::Ollama,
                    headers: BTreeMap::new(),
                    api_key: String::new(),
                    base_url: None,
                    is_default: false,
                    enabled: false,
                    context_window: Some(131072),
                    max_tokens: Some(32768),
                },
            ],
            enabled_tools: vec![
                "read".to_string(),
                "write".to_string(),
                "edit".to_string(),
                "search".to_string(),
                "list".to_string(),
                "shell".to_string(),
                "delete".to_string(),
                "move".to_string(),
                "fetch".to_string(),
                "now".to_string(),
                "project_overview".to_string(),
            ],
            schema_version: 5,
            providers: Vec::new(),
            default_model: None,
            mcp_servers: vec![],
            workflow_vars: std::collections::HashMap::new(),
            workflow_secrets: std::collections::HashMap::new(),
            runtime_install_dir: None,
            download_proxy: None,
            active_managers: std::collections::HashMap::new(),
            runtime_defaults: std::collections::HashMap::new(),
            intent: IntentAppConfig::default(),
            harness: HarnessAppConfig::default(),
            config_dir: None,
        }
    }
}

/// 系统默认的配置目录：`<config_dir>/agent`。
pub fn default_config_dir() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("agent");
    path
}

/// 指定目录下的配置文件位置。
fn config_path_in(config_dir: &std::path::Path) -> PathBuf {
    config_dir.join("config.json")
}

/// 没有任何工作区设置时的兜底根目录：`<config_dir>/agent/workspace`，按需创建。
///
/// 绝不回退到进程 CWD（开发模式下那是 src-tauri），文件类工具与 shell 都以它为根。
pub fn fallback_workspace_dir(paths: &crate::state::Paths) -> PathBuf {
    let path = paths.config_dir.join("workspace");
    if let Err(error) = std::fs::create_dir_all(&path) {
        log::warn!(
            "failed to create fallback workspace {}: {error}",
            path.display()
        );
    }
    path
}

impl AppConfig {
    /// 投影出独立工具链引擎需要的纯设置值。
    ///
    /// CLI 侧不持有 `AppConfig`，只拿这份快照，避免把 Tauri 相关类型带进
    /// `runtime` 层。
    pub fn runtime_options(&self) -> agent_runtime::toolchain::RuntimeOptions {
        agent_runtime::toolchain::RuntimeOptions {
            install_dir: self
                .runtime_install_dir
                .as_ref()
                .map(std::path::PathBuf::from),
            download_proxy: self.download_proxy.clone(),
            defaults: self.runtime_defaults.clone(),
        }
    }

    /// 从磁盘加载配置；文件不存在时写出一份默认配置并返回它。
    ///
    /// 解析失败视为错误而不是静默重置：用户的模型与 key 配置不能被悄悄
    /// 覆盖。
    pub fn load() -> Result<Self> {
        Self::load_from(&default_config_dir())
    }

    /// 从指定目录加载 `config.json`；文件不存在时写出一份默认配置并返回它。
    pub fn load_from(config_dir: &std::path::Path) -> Result<Self> {
        let config_path = config_path_in(config_dir);
        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            let mut config: AppConfig = serde_json::from_str(&content)
                .map_err(|e| AppError::InvalidInput(e.to_string()))?;
            // `config_dir` 不序列化，反序列化后必须重新注入，否则迁移写回会落到默认目录。
            config.config_dir = Some(config_dir.to_path_buf());
            if config.intent.migrate_legacy_timeouts() {
                log::info!(
                    "config: migrated legacy intent timeouts to llm={}ms budget={}ms",
                    config.intent.llm_timeout_ms,
                    config.intent.routing_budget_ms
                );
                // 写回失败不影响启动：内存里已经是迁移后的值，下次启动会重试。
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist migrated intent timeouts: {error}");
                }
            }
            if config.migrate_legacy_tool_names() {
                log::info!(
                    "config: migrated legacy tool names to rig-tools: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist migrated tool names: {error}");
                }
            }
            if config.migrate_builtin_tools_v1() {
                log::info!(
                    "config: migrated builtin tools to schema v1: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist builtin tool migration: {error}");
                }
            }
            if config.schema_version < 3 {
                // 迁移前备份原配置，失败可回滚。
                let backup = config_path.with_extension("json.bak");
                if let Err(error) = std::fs::copy(&config_path, &backup) {
                    log::warn!("config: failed to back up before migration: {error}");
                }
                config.migrate_config();
                log::info!("config: migrated to schema v3 (providers)");
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist provider migration: {error}");
                }
            }
            if config.migrate_shell_control_tools() {
                log::info!(
                    "config: migrated shell control tools to schema v4: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist shell control tool migration: {error}");
                }
            }
            if config.migrate_project_overview_tool() {
                log::info!(
                    "config: migrated project overview tool to schema v5: {:?}",
                    config.enabled_tools
                );
                if let Err(error) = config.save() {
                    log::warn!("config: failed to persist project overview migration: {error}");
                }
            }
            Ok(config)
        } else {
            let mut config = Self {
                config_dir: Some(config_dir.to_path_buf()),
                ..Self::default()
            };
            config.migrate_config();
            config.migrate_shell_control_tools();
            config.migrate_project_overview_tool();
            config.save()?;
            Ok(config)
        }
    }

    /// 覆盖写回磁盘；父目录不存在时自动创建。
    /// 把旧的内置工具名迁移到 rig-tools 的名字；返回是否发生改动。
    ///
    /// `file_system` 拆成文件类工具，`code_executor` 落到 `shell`；
    /// `calculator` / `web_search` / `run_workflow` 没有替代，直接丢弃。
    fn migrate_legacy_tool_names(&mut self) -> bool {
        const LEGACY: [&str; 5] = [
            "file_system",
            "code_executor",
            "calculator",
            "web_search",
            "run_workflow",
        ];
        if !self
            .enabled_tools
            .iter()
            .any(|tool| LEGACY.contains(&tool.as_str()))
        {
            return false;
        }

        let mut migrated = Vec::new();
        for tool in std::mem::take(&mut self.enabled_tools) {
            match tool.as_str() {
                "file_system" => {
                    for name in ["read", "write", "edit", "search", "list", "delete", "move"] {
                        push_unique(&mut migrated, name);
                    }
                }
                "code_executor" => push_unique(&mut migrated, "shell"),
                "calculator" | "web_search" | "run_workflow" => {}
                other => push_unique(&mut migrated, other),
            }
        }
        self.enabled_tools = migrated;
        true
    }

    /// v0 → v1：把本版新增的内置工具加入启用列表；只跑一次。
    fn migrate_builtin_tools_v1(&mut self) -> bool {
        if self.schema_version >= 1 {
            return false;
        }
        for name in ["fetch", "now"] {
            if !self.enabled_tools.iter().any(|item| item == name) {
                self.enabled_tools.push(name.to_string());
            }
        }
        self.schema_version = 1;
        true
    }

    /// v3 → v4：把后台进程控制工具加入老用户的启用列表；只跑一次。
    fn migrate_shell_control_tools(&mut self) -> bool {
        if self.schema_version >= 4 {
            return false;
        }
        for name in ["shell_output", "shell_kill"] {
            if !self.enabled_tools.iter().any(|item| item == name) {
                self.enabled_tools.push(name.to_string());
            }
        }
        self.schema_version = 4;
        true
    }

    /// v4 → v5：把项目概况工具加入启用列表；只跑一次。
    fn migrate_project_overview_tool(&mut self) -> bool {
        if self.schema_version >= 5 {
            return false;
        }
        if !self
            .enabled_tools
            .iter()
            .any(|item| item == "project_overview")
        {
            self.enabled_tools.push("project_overview".to_string());
        }
        self.schema_version = 5;
        true
    }

    /// 按 id 取 provider。
    pub fn get_provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// 按 id 取可变 provider。
    pub fn get_provider_mut(&mut self, id: &str) -> Option<&mut ProviderConfig> {
        self.providers.iter_mut().find(|p| p.id == id)
    }

    /// 插入或覆盖 provider（按 id）。
    pub fn upsert_provider(&mut self, provider: ProviderConfig) {
        if let Some(slot) = self.providers.iter_mut().find(|p| p.id == provider.id) {
            *slot = provider;
        } else {
            self.providers.push(provider);
        }
    }

    /// v1→v2：把按模型存凭证的 `models` 归并为按 provider 存凭证的 `providers`；
    /// v2→v3：为已存 provider 补齐展示名与协议元数据。
    /// 幂等：`schema_version >= 3` 直接返回。
    pub fn migrate_config(&mut self) {
        if self.schema_version < 2 {
            let mut providers: Vec<ProviderConfig> = Vec::new();
            for model in &self.legacy_models {
                let pid = model.provider.clone();
                let cached = CachedModel {
                    id: model.name.clone(),
                    name: model.display_name.clone(),
                    context_window: model.context_window,
                };
                match providers.iter_mut().find(|p| p.id == pid) {
                    Some(p) => {
                        if p.api_key.is_empty() && !model.api_key.is_empty() {
                            p.api_key = model.api_key.clone();
                        }
                        if p.base_url.is_empty() {
                            if let Some(url) = model.base_url.as_ref().filter(|u| !u.is_empty()) {
                                p.base_url = url.clone();
                            }
                        }
                        p.models.push(cached);
                    }
                    None => providers.push(ProviderConfig {
                        id: pid,
                        name: String::new(),
                        client: None,
                        api_key: model.api_key.clone(),
                        base_url: model.base_url.clone().unwrap_or_default(),
                        headers: BTreeMap::new(),
                        enabled: true,
                        models: vec![cached],
                        models_fetched_at: None,
                    }),
                }
            }
            if self.default_model.is_none() {
                if let Some(dm) = agent_llm::model::default_model(&self.legacy_models) {
                    self.default_model = Some(ModelRef {
                        provider: dm.provider.clone(),
                        model_id: dm.name.clone(),
                    });
                }
            }
            self.legacy_models.clear();
            self.providers = providers;
            self.schema_version = 2;
        }
        if self.schema_version < 3 {
            for provider in &mut self.providers {
                let spec = ProviderSpec::find(&provider.id);
                if provider.name.trim().is_empty() {
                    provider.name = spec
                        .map(|s| s.label.to_string())
                        .unwrap_or_else(|| provider.id.clone());
                }
                if provider.client.is_none() {
                    provider.client = Some(
                        spec.map(|s| s.client)
                            .unwrap_or(ClientKind::OpenAiCompatible),
                    );
                }
            }
            self.schema_version = 3;
        }
    }

    /// 把 provider 凭证 + 缓存模型展开成瞬态 [`ModelConfig`]，供注册表构造。
    ///
    /// 每个 `(provider, 模型名)` 生成一条，`id` 与 `name` 都取模型名，使下游
    /// 以裸模型名为键的解析继续可用；provider 歧义在会话解析处再用缓存消解。
    pub fn resolved_model_configs(&self) -> Vec<ModelConfig> {
        let mut out = Vec::new();
        for provider in &self.providers {
            let client = provider.resolved_client();
            for model in &provider.models {
                let api_key = agent_core::keychain::resolve_provider_key(
                    &provider.id,
                    Some(&model.id),
                    &provider.api_key,
                );
                out.push(ModelConfig {
                    id: model.id.clone(),
                    name: model.id.clone(),
                    display_name: model.name.clone(),
                    provider: provider.id.clone(),
                    client,
                    headers: provider.headers.clone(),
                    api_key,
                    base_url: if provider.base_url.trim().is_empty() {
                        None
                    } else {
                        Some(provider.base_url.clone())
                    },
                    is_default: false,
                    enabled: provider.enabled,
                    context_window: model.context_window,
                    max_tokens: None,
                });
            }
        }
        out
    }

    /// 系统设置的默认模型，且必须存在于当前可用模型清单内。
    ///
    /// 运行时注册表的兜底模型只认这里；清单里找不到就返回 `None`，
    /// 不再回退到「列表里第一个可用模型」。
    pub fn default_model_id(&self, models: &[ModelConfig]) -> Option<String> {
        let reference = self.default_model.as_ref()?;
        models
            .iter()
            .any(|model| model.id == reference.model_id)
            .then(|| reference.model_id.clone())
    }
    pub fn save(&self) -> Result<()> {        let config_path =
            config_path_in(self.config_dir.as_deref().unwrap_or(&default_config_dir()));
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(self)
            .map_err(|e| AppError::InvalidInput(e.to_string()))?;
        std::fs::write(&config_path, content)?;
        Ok(())
    }

    /// 按 `(provider, 模型名)` 设置默认模型；返回该模型是否在 provider 缓存中。
    ///
    /// `provider` 为空时取第一个包含该模型名的 provider；找不到返回 `false`，
    /// 且不改动现有默认值。
    pub fn set_default_model_ref(&mut self, provider: &str, model_id: &str) -> bool {
        let resolved = if provider.is_empty() {
            self.providers
                .iter()
                .find(|entry| entry.models.iter().any(|model| model.id == model_id))
                .map(|entry| entry.id.clone())
        } else {
            self.providers
                .iter()
                .find(|entry| {
                    entry.id == provider && entry.models.iter().any(|m| m.id == model_id)
                })
                .map(|entry| entry.id.clone())
        };
        match resolved {
            Some(provider_id) => {
                self.default_model = Some(ModelRef {
                    provider: provider_id,
                    model_id: model_id.to_string(),
                });
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, IntentAppConfig, ProviderConfig};
    use agent_llm::catalog::ClientKind;

    #[test]
    fn intent_config_defaults_are_conservative() {
        // 灰度默认关闭：升级后行为与旧版本一致，用户显式开启才按回合路由。
        let cfg: IntentAppConfig = serde_json::from_str("{}").expect("空对象必须能反序列化");

        assert!(!cfg.per_turn_routing);
        assert_eq!(cfg.clarify_max_rounds, 3);
        assert_eq!(cfg.route_timeout_ms, 3000);
    }

    #[test]
    fn opencode_go_url_resolves_to_native_client() {
        // 旧配置把它存成了 openai-compatible + opencode.ai 地址；必须按地址
        // 识别为原生 OpenCode Go，否则请求缺少 x-opencode-session 被 400 拒绝。
        let mut provider = ProviderConfig {
            id: "opencode-go".to_string(),
            name: String::new(),
            client: Some(ClientKind::OpenAiCompatible),
            api_key: String::new(),
            base_url: "https://opencode.ai/inference/go/openai/v1/chat/completions".to_string(),
            headers: Default::default(),
            enabled: true,
            models: Vec::new(),
            models_fetched_at: None,
        };
        assert_eq!(provider.resolved_client(), ClientKind::OpenCodeGo);

        // 其它地址保持原协议不变。
        provider.base_url = "https://api.deepseek.com/v1/chat/completions".to_string();
        assert_eq!(provider.resolved_client(), ClientKind::OpenAiCompatible);
    }

    #[test]
    fn old_config_json_with_intent_routing_still_loads() {
        // `intent_routing` 已不存在；`AppConfig` 没有 `deny_unknown_fields`，
        // 因此这个键必须被忽略，而不是让用户的配置变成启动错误。
        let json = r#"{
            "models": [],
            "enabled_tools": [],
            "intent_routing": {
                "enabled": true,
                "classifier_model_id": null,
                "intents": { "code": { "auto_escalate": true } }
            }
        }"#;

        let config: AppConfig = serde_json::from_str(json).expect("旧配置必须仍然能加载");

        assert!(config.intent.enabled, "缺失的 intent 段必须默认开启");
        assert_eq!(config.intent.classifier_model_id, None);
    }

    #[test]
    fn legacy_routing_fields_are_tolerated_after_retirement() {
        // embedding 双阈值、prior_boost 与二次重排预算已不再参与决策；
        // 旧配置里的这些键必须被继续接受，不能让应用起不来。
        let json = r#"{
            "models": [],
            "enabled_tools": [],
            "intent": {
                "embedding_floor": 0.2,
                "embedding_margin": 0.9,
                "prior_boost": 0.5,
                "second_rerank_min_budget_ms": 5
            }
        }"#;

        let config: AppConfig = serde_json::from_str(json).expect("含已退役字段的旧配置必须能加载");

        assert!(config.intent.enabled);
        assert_eq!(config.intent.classifier_model_id, None);
        // 缺失的新字段保持默认值。
        assert_eq!(config.intent.llm_timeout_ms, 20000);
        assert_eq!(config.intent.routing_budget_ms, 25000);
    }

    #[test]
    fn empty_intent_section_defaults_to_enabled() {
        let json = r#"{
            "models": [],
            "enabled_tools": [],
            "intent": {}
        }"#;

        let config: AppConfig = serde_json::from_str(json).expect("intent 段缺省字段必须可加载");

        assert!(config.intent.enabled);
        assert_eq!(config.intent.classifier_model_id, None);
    }

    #[test]
    fn empty_intent_section_uses_routing_defaults() {
        let json = r#"{
            "models": [],
            "enabled_tools": [],
            "intent": {}
        }"#;

        let config: AppConfig = serde_json::from_str(json).expect("intent 段缺省字段必须可加载");
        let intent = config.intent;

        assert_eq!(intent.embedding_model_id, None);
        assert!((intent.embedding_floor - 0.55).abs() < f32::EPSILON);
        assert!((intent.embedding_margin - 0.05).abs() < f32::EPSILON);
        assert!((intent.prior_boost - 0.04).abs() < f32::EPSILON);
        assert!(intent.llm_rerank_enabled);
        assert_eq!(intent.llm_timeout_ms, 20000);
        assert!(intent.probe_enabled);
        assert_eq!(intent.probe_timeout_ms, 1500);
        assert_eq!(intent.second_rerank_min_budget_ms, 1200);
        assert_eq!(intent.routing_budget_ms, 25000);
    }

    /// 实测慢模型（deepseek-v4-pro）的拆解往返会稳定撞上 8s 超时，被吞成
    /// 零意图。默认超时必须留出足够余量；总预算还要大于超时，给探针留空间。
    #[test]
    fn routing_timeouts_cover_slow_classifier_latency() {
        let intent = IntentAppConfig::default();

        assert_eq!(intent.llm_timeout_ms, 20000);
        assert_eq!(intent.routing_budget_ms, 25000);
        assert!(intent.routing_budget_ms > intent.llm_timeout_ms);
    }

    #[test]
    fn router_config_defaults_match_app_config() {
        let app = IntentAppConfig::default();
        let router = agent_llm::intent::RouterConfig::default();

        assert_eq!(router.llm_timeout_ms, app.llm_timeout_ms);
        assert_eq!(router.routing_budget_ms, app.routing_budget_ms);
    }

    #[test]
    fn legacy_timeout_defaults_are_migrated() {
        let mut intent = IntentAppConfig {
            llm_timeout_ms: 2500,
            routing_budget_ms: 6000,
            ..IntentAppConfig::default()
        };

        assert!(intent.migrate_legacy_timeouts());
        assert_eq!(intent.llm_timeout_ms, 20000);
        assert_eq!(intent.routing_budget_ms, 25000);
    }

    /// 上一版默认值 8000 / 12000 同样会被写进旧 `config.json`，必须一起迁移。
    #[test]
    fn immediately_previous_timeout_defaults_are_migrated() {
        let mut intent = IntentAppConfig {
            llm_timeout_ms: 8000,
            routing_budget_ms: 12000,
            ..IntentAppConfig::default()
        };

        assert!(intent.migrate_legacy_timeouts());
        assert_eq!(intent.llm_timeout_ms, 20000);
        assert_eq!(intent.routing_budget_ms, 25000);
    }

    #[test]
    fn custom_timeouts_are_not_migrated() {
        let mut intent = IntentAppConfig {
            llm_timeout_ms: 4000,
            routing_budget_ms: 9000,
            ..IntentAppConfig::default()
        };

        assert!(!intent.migrate_legacy_timeouts());
        assert_eq!(intent.llm_timeout_ms, 4000);
        assert_eq!(intent.routing_budget_ms, 9000);
    }

    /// 用户显式调大过超时（如 30000）时必须原样保留，迁移只认旧默认值。
    #[test]
    fn explicitly_increased_timeouts_are_preserved() {
        let mut intent = IntentAppConfig {
            llm_timeout_ms: 30000,
            routing_budget_ms: 40000,
            ..IntentAppConfig::default()
        };

        assert!(!intent.migrate_legacy_timeouts());
        assert_eq!(intent.llm_timeout_ms, 30000);
        assert_eq!(intent.routing_budget_ms, 40000);
    }

    #[test]
    fn harness_defaults_apply_to_legacy_config() {
        // 旧配置没有 harness 段，必须按默认预算加载。
        let json = r#"{ "models": [], "enabled_tools": [], "intent": {} }"#;
        let config: AppConfig = serde_json::from_str(json).expect("旧配置必须能加载");
        assert_eq!(config.harness.per_segment_turns, 40);
        assert_eq!(config.harness.max_segments, 5);
        assert_eq!(config.harness.total_turns, 200);
        assert_eq!(config.harness.wall_time_limit_secs, 0);
        let budget = config.harness.to_budget();
        assert_eq!(budget.per_segment_turns, 40);
        assert_eq!(budget.max_segments, 5);
        assert_eq!(budget.total_turns, 200);
        assert_eq!(budget.wall_time_limit_secs, 0);
    }

    #[test]
    fn timeouts_are_migrated_independently() {
        let mut intent = IntentAppConfig {
            llm_timeout_ms: 2500,
            routing_budget_ms: 9000,
            ..IntentAppConfig::default()
        };

        assert!(intent.migrate_legacy_timeouts());
        assert_eq!(intent.llm_timeout_ms, 20000);
        assert_eq!(intent.routing_budget_ms, 9000);
    }

    #[test]
    fn v0_config_gains_fetch_and_now_once() {
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 0;

        assert!(config.migrate_builtin_tools_v1());
        assert!(config.enabled_tools.contains(&"fetch".to_string()));
        assert!(config.enabled_tools.contains(&"now".to_string()));
        assert_eq!(config.schema_version, 1);

        // 只跑一次：用户后来关掉不会被再次打开。
        config.enabled_tools.retain(|name| name != "now");
        assert!(!config.migrate_builtin_tools_v1());
        assert!(!config.enabled_tools.contains(&"now".to_string()));
    }

    #[test]
    fn config_migration_enables_shell_control_tools() {
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string(), "shell".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 3;

        assert!(config.migrate_shell_control_tools());
        assert!(config.enabled_tools.contains(&"shell_output".to_string()));
        assert!(config.enabled_tools.contains(&"shell_kill".to_string()));
        assert_eq!(config.schema_version, 4);

        // 幂等：已是 v4 时再跑一次不变，用户关掉后不会重新打开。
        config.enabled_tools.retain(|name| name != "shell_kill");
        assert!(!config.migrate_shell_control_tools());
        assert!(!config.enabled_tools.contains(&"shell_kill".to_string()));
        assert_eq!(config.schema_version, 4);
    }

    #[test]
    fn config_migration_adds_project_overview_tool_once() {
        // v4 旧配置缺失 project_overview：补齐并升到 5。
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 4;

        assert!(config.migrate_project_overview_tool());
        assert!(config.enabled_tools.contains(&"project_overview".to_string()));
        assert_eq!(config.schema_version, 5);

        // 幂等：v5 后再跑不再追加，用户关掉也不会被重新打开。
        config.enabled_tools.retain(|name| name != "project_overview");
        assert!(!config.migrate_project_overview_tool());
        assert!(!config.enabled_tools.contains(&"project_overview".to_string()));
        assert_eq!(config.schema_version, 5);
    }

    #[test]
    fn config_migration_does_not_duplicate_project_overview_tool() {
        // v4 旧配置已含 project_overview：不重复追加，仍升到 5。
        let mut config = AppConfig {
            enabled_tools: vec!["read".to_string(), "project_overview".to_string()],
            ..AppConfig::default()
        };
        config.schema_version = 4;

        assert!(config.migrate_project_overview_tool());
        let count = config
            .enabled_tools
            .iter()
            .filter(|name| name.as_str() == "project_overview")
            .count();
        assert_eq!(count, 1);
        assert_eq!(config.schema_version, 5);
    }

    #[test]
    fn default_config_enables_project_overview_at_schema_v5() {
        let config = AppConfig::default();
        assert!(config.enabled_tools.contains(&"project_overview".to_string()));
        assert_eq!(config.schema_version, 5);
    }
}

#[cfg(test)]
mod decouple_tests {
    use super::*;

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
        assert_eq!(cfg.schema_version, 3);
        let p = cfg.get_provider("openai").expect("openai provider");
        assert_eq!(p.api_key, "sk-1");
        assert_eq!(p.models.len(), 2);
        assert_eq!(p.display_name(), "OpenAI");
        assert_eq!(p.resolved_client(), ClientKind::OpenAi);
        assert_eq!(
            cfg.default_model,
            Some(ModelRef {
                provider: "openai".into(),
                model_id: "gpt-4o".into()
            })
        );
    }

    #[test]
    fn migration_is_idempotent() {
        let json =
            r#"{"models":[],"providers":[],"default_model":null,"enabled_tools":[],"schema_version":3,"intent":{}}"#;
        let mut cfg: AppConfig = serde_json::from_str(json).expect("v3 loads");
        cfg.migrate_config();
        assert_eq!(cfg.schema_version, 3);
        assert!(cfg.providers.is_empty());
    }

    #[test]
    fn migrates_v2_provider_to_v3_with_preset_metadata() {
        let mut config: AppConfig = serde_json::from_str(
            r#"{
            "providers": [
                {"id":"anthropic","api_key":"k","base_url":"","enabled":true,
                 "models":[{"id":"claude-sonnet-4-6","name":"Claude"}]},
                {"id":"my-gateway","api_key":"k2","base_url":"http://x/v1/chat/completions","enabled":true}
            ],
            "enabled_tools": [],
            "schema_version": 2
        }"#,
        )
        .unwrap();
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
            models: vec![CachedModel {
                id: "m1".into(),
                name: "M1".into(),
                context_window: Some(32000),
            }],
            models_fetched_at: None,
        });
        let models = config.resolved_model_configs();
        let m = models.iter().find(|m| m.id == "m1").unwrap();
        assert_eq!(m.provider, "my-gateway");
        assert_eq!(m.client, ClientKind::OpenAiCompatible);
        assert_eq!(m.headers.get("X-Org").map(String::as_str), Some("team"));
    }
}
