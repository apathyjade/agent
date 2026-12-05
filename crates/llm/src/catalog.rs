use serde::{Deserialize, Serialize};

/// 底层用哪个 Rig client 构造；决定 `rig.rs` 的分派。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKind {
    OpenAi,
    Anthropic,
    Gemini,
    Groq,
    DeepSeek,
    Moonshot,
    Ollama,
    /// 用 Rig 的 OpenAI Chat Completions client + 自定义 base_url。
    OpenAiCompatible,
}

/// 单个 provider 的元数据（唯一事实源）。
pub struct ProviderSpec {
    /// 供应商标识（小写，序列化名）。
    pub id: &'static str,
    /// 展示名。
    pub label: &'static str,
    /// 默认 API 地址（OpenAI 风格完整 `/chat/completions` 路径）。
    pub default_base_url: &'static str,
    /// 没有配置模型时的默认模型名。
    pub default_model: &'static str,
    /// 已知候选模型，未配置时作为回退列表。
    pub models: &'static [&'static str],
    /// 是否必须提供 API key。
    pub requires_api_key: bool,
    /// 底层客户端类型。
    pub client: ClientKind,
}

impl ProviderSpec {
    /// 按 id 查找；未知名返回 `None`。
    pub fn find(id: &str) -> Option<&'static ProviderSpec> {
        PROVIDER_SPECS.iter().find(|s| s.id == id)
    }
}

/// 全部内置 provider 的元数据。
pub const PROVIDER_SPECS: &[ProviderSpec] = &[
    ProviderSpec {
        id: "openai",
        label: "OpenAI",
        default_base_url: "https://api.openai.com/v1/chat/completions",
        default_model: "gpt-5.5",
        models: &[
            "gpt-5.5",
            "gpt-5.4-mini",
            "gpt-5.4-nano",
            "gpt-4o",
            "gpt-4o-mini",
            "o3",
            "o4-mini",
        ],
        requires_api_key: true,
        client: ClientKind::OpenAi,
    },
    ProviderSpec {
        id: "anthropic",
        label: "Anthropic",
        default_base_url: "https://api.anthropic.com/v1/messages",
        default_model: "claude-sonnet-4-6",
        models: &[
            "claude-opus-4-7",
            "claude-sonnet-4-6",
            "claude-haiku-4-5",
            "claude-opus-4-6",
            "claude-sonnet-4-5",
        ],
        requires_api_key: true,
        client: ClientKind::Anthropic,
    },
    ProviderSpec {
        id: "google",
        label: "Google (Gemini)",
        default_base_url: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        default_model: "gemini-2.5-flash",
        models: &[
            "gemini-2.5-pro",
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
            "gemini-2.0-flash",
            "gemini-2.0-flash-lite",
        ],
        requires_api_key: true,
        client: ClientKind::Gemini,
    },
    ProviderSpec {
        id: "groq",
        label: "Groq",
        default_base_url: "https://api.groq.com/openai/v1/chat/completions",
        default_model: "llama-3.3-70b-versatile",
        models: &[
            "llama-3.3-70b-versatile",
            "llama-3.1-8b-instant",
            "llama-4-scout-17b-16e-instruct",
            "qwen/qwen3-32b",
            "mixtral-8x7b-32768",
            "gemma2-9b-it",
            "openai/gpt-oss-120b",
            "openai/gpt-oss-20b",
        ],
        requires_api_key: true,
        client: ClientKind::Groq,
    },
    ProviderSpec {
        id: "deepseek",
        label: "DeepSeek",
        default_base_url: "https://api.deepseek.com/v1/chat/completions",
        default_model: "deepseek-v4-flash",
        models: &[
            "deepseek-v4-pro",
            "deepseek-v4-flash",
            "deepseek-chat",
            "deepseek-reasoner",
        ],
        requires_api_key: true,
        client: ClientKind::DeepSeek,
    },
    ProviderSpec {
        id: "zhipu",
        label: "智谱清言",
        default_base_url: "https://open.bigmodel.cn/api/paas/v4/chat/completions",
        default_model: "glm-5",
        models: &["glm-5", "glm-5.1", "glm-4-plus", "glm-4-air", "glm-4-flash"],
        requires_api_key: true,
        client: ClientKind::OpenAiCompatible,
    },
    ProviderSpec {
        id: "moonshot",
        label: "月之暗面",
        default_base_url: "https://api.moonshot.cn/v1/chat/completions",
        default_model: "kimi-k2.6",
        models: &[
            "kimi-k2.6",
            "kimi-k2.5",
            "moonshot-v1-128k",
            "moonshot-v1-32k",
            "moonshot-v1-8k",
        ],
        requires_api_key: true,
        client: ClientKind::Moonshot,
    },
    ProviderSpec {
        id: "siliconflow",
        label: "硅基流动",
        default_base_url: "https://api.siliconflow.cn/v1/chat/completions",
        default_model: "Qwen/Qwen2.5-72B-Instruct",
        models: &[
            "Qwen/Qwen2.5-72B-Instruct",
            "Qwen/Qwen2.5-32B-Instruct",
            "Qwen/Qwen3-35B-Instruct",
            "deepseek-ai/DeepSeek-V4-Pro",
            "deepseek-ai/DeepSeek-V4-Flash",
            "Z-ai/GLM-5",
            "Z-ai/GLM-5.1",
        ],
        requires_api_key: true,
        client: ClientKind::OpenAiCompatible,
    },
    ProviderSpec {
        id: "ollama",
        label: "Ollama (本地)",
        default_base_url: "http://localhost:11434/v1/chat/completions",
        default_model: "llama3.3",
        models: &[
            "llama3.3",
            "llama3.2",
            "qwen3",
            "qwen2.5",
            "deepseek-r1",
            "deepseek-v4-flash",
            "gemma3",
            "mistral",
            "phi4",
        ],
        requires_api_key: false,
        client: ClientKind::Ollama,
    },
    ProviderSpec {
        id: "lmstudio",
        label: "LM Studio (本地)",
        default_base_url: "http://localhost:1234/v1/chat/completions",
        default_model: "local-model",
        models: &["local-model"],
        requires_api_key: false,
        client: ClientKind::OpenAiCompatible,
    },
    ProviderSpec {
        id: "custom",
        label: "自定义",
        default_base_url: "",
        default_model: "custom-model",
        models: &["custom-model"],
        requires_api_key: true,
        client: ClientKind::OpenAiCompatible,
    },
    ProviderSpec {
        id: "llamacpp",
        label: "Llama / llama.cpp (本地)",
        default_base_url: "http://localhost:9931/v1/chat/completions",
        default_model: "local-model",
        models: &["local-model"],
        requires_api_key: false,
        client: ClientKind::OpenAiCompatible,
    },
];

/// 暴露给前端配置界面的模型信息。
///
/// 它是 [`crate::model::ModelConfig`] 的投影，字段一一对应；`provider` 在这里
/// 是字符串，便于 IPC 直接序列化。
#[derive(Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    /// 配置内唯一 id，也是注册表查找键。
    pub id: String,
    /// 发给供应商的模型名。
    pub name: String,
    /// 界面展示名。
    pub display_name: String,
    /// 供应商标识（小写，如 `openai`）。
    pub provider: String,
    pub api_key: String,
    /// 自定义 API 地址；`None` 表示使用供应商默认地址。
    pub base_url: Option<String>,
    pub is_default: bool,
    pub enabled: bool,
    pub context_window: Option<u32>,
    pub max_tokens: Option<u32>,
}

impl From<&crate::model::ModelConfig> for ModelInfo {
    fn from(m: &crate::model::ModelConfig) -> Self {
        Self {
            id: m.id.clone(),
            name: m.name.clone(),
            display_name: m.display_name.clone(),
            provider: m.provider.to_string(),
            api_key: m.api_key.clone(),
            base_url: m.base_url.clone(),
            is_default: m.is_default,
            enabled: m.enabled,
            context_window: m.context_window,
            max_tokens: m.max_tokens,
        }
    }
}

/// 前端下拉框里的供应商预设。
///
/// 每个元组依次是：供应商标识、展示名、默认 API 地址、默认模型名。`custom`
/// 的地址为空，表示必须由用户填写。
pub const PROVIDER_OPTIONS: &[(&str, &str, &str, &str)] = &[
    (
        "openai",
        "OpenAI",
        "https://api.openai.com/v1/chat/completions",
        "gpt-5.5",
    ),
    (
        "anthropic",
        "Anthropic",
        "https://api.anthropic.com/v1/messages",
        "claude-sonnet-4-6",
    ),
    (
        "google",
        "Google (Gemini)",
        "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        "gemini-2.5-flash",
    ),
    (
        "groq",
        "Groq",
        "https://api.groq.com/openai/v1/chat/completions",
        "llama-3.3-70b-versatile",
    ),
    (
        "deepseek",
        "DeepSeek",
        "https://api.deepseek.com/v1/chat/completions",
        "deepseek-v4-flash",
    ),
    (
        "zhipu",
        "智谱清言",
        "https://open.bigmodel.cn/api/paas/v4/chat/completions",
        "glm-5",
    ),
    (
        "moonshot",
        "月之暗面",
        "https://api.moonshot.cn/v1/chat/completions",
        "kimi-k2.6",
    ),
    (
        "siliconflow",
        "硅基流动",
        "https://api.siliconflow.cn/v1/chat/completions",
        "Qwen/Qwen2.5-72B-Instruct",
    ),
    (
        "ollama",
        "Ollama (本地)",
        "http://localhost:11434/v1/chat/completions",
        "llama3.3",
    ),
    (
        "lmstudio",
        "LM Studio (本地)",
        "http://localhost:1234/v1/chat/completions",
        "local-model",
    ),
    ("custom", "自定义", "", "custom-model"),
];

/// 各供应商已知的模型 id，在没有配置任何模型时作为回退列表。
pub const PROVIDER_MODELS: &[(&str, &[&str])] = &[
    (
        "openai",
        &[
            "gpt-5.5",
            "gpt-5.4-mini",
            "gpt-5.4-nano",
            "gpt-4o",
            "gpt-4o-mini",
            "o3",
            "o4-mini",
        ],
    ),
    (
        "anthropic",
        &[
            "claude-opus-4-7",
            "claude-sonnet-4-6",
            "claude-haiku-4-5",
            "claude-opus-4-6",
            "claude-sonnet-4-5",
        ],
    ),
    (
        "google",
        &[
            "gemini-2.5-pro",
            "gemini-2.5-flash",
            "gemini-2.5-flash-lite",
            "gemini-2.0-flash",
            "gemini-2.0-flash-lite",
        ],
    ),
    (
        "groq",
        &[
            "llama-3.3-70b-versatile",
            "llama-3.1-8b-instant",
            "llama-4-scout-17b-16e-instruct",
            "qwen/qwen3-32b",
            "mixtral-8x7b-32768",
            "gemma2-9b-it",
            "openai/gpt-oss-120b",
            "openai/gpt-oss-20b",
        ],
    ),
    (
        "deepseek",
        &[
            "deepseek-v4-pro",
            "deepseek-v4-flash",
            "deepseek-chat",
            "deepseek-reasoner",
        ],
    ),
    (
        "zhipu",
        &["glm-5", "glm-5.1", "glm-4-plus", "glm-4-air", "glm-4-flash"],
    ),
    (
        "moonshot",
        &[
            "kimi-k2.6",
            "kimi-k2.5",
            "moonshot-v1-128k",
            "moonshot-v1-32k",
            "moonshot-v1-8k",
        ],
    ),
    (
        "siliconflow",
        &[
            "Qwen/Qwen2.5-72B-Instruct",
            "Qwen/Qwen2.5-32B-Instruct",
            "Qwen/Qwen3-35B-Instruct",
            "deepseek-ai/DeepSeek-V4-Pro",
            "deepseek-ai/DeepSeek-V4-Flash",
            "Z-ai/GLM-5",
            "Z-ai/GLM-5.1",
        ],
    ),
    (
        "ollama",
        &[
            "llama3.3",
            "llama3.2",
            "qwen3",
            "qwen2.5",
            "deepseek-r1",
            "deepseek-v4-flash",
            "gemma3",
            "mistral",
            "phi4",
        ],
    ),
    ("lmstudio", &["local-model"]),
    ("custom", &["custom-model"]),
];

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
        assert_eq!(
            s.default_base_url,
            "http://localhost:9931/v1/chat/completions"
        );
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
