use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClientKind {
    OpenAi,
    Anthropic,
    Gemini,
    Groq,
    DeepSeek,
    Moonshot,
    Ollama,
    #[serde(rename = "openai-compatible")]
    OpenAiCompatible,
    #[serde(rename = "opencode-go")]
    OpenCodeGo,
}

pub struct ProviderSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub default_base_url: &'static str,
    pub default_model: &'static str,
    pub models: &'static [&'static str],
    pub requires_api_key: bool,
    pub client: ClientKind,
}

impl ProviderSpec {
    pub fn find(id: &str) -> Option<&'static ProviderSpec> {
        PROVIDER_SPECS.iter().find(|s| s.id == id)
    }
}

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
        default_base_url:
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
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
        id: "llamacpp",
        label: "Llama / llama.cpp (本地)",
        default_base_url: "http://localhost:9931/v1/chat/completions",
        default_model: "local-model",
        models: &["local-model"],
        requires_api_key: false,
        client: ClientKind::OpenAiCompatible,
    },
    ProviderSpec {
        id: "opencode-go",
        label: "OpenCode Go",
        default_base_url: "https://opencode.ai/inference/go/openai/v1/chat/completions",
        default_model: "deepseek-v4.1-flash",
        models: &["deepseek-v4.1-flash"],
        requires_api_key: true,
        client: ClientKind::OpenCodeGo,
    },
];

#[derive(Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub provider: String,
    pub api_key: String,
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
            provider: m.provider.clone(),
            api_key: m.api_key.clone(),
            base_url: m.base_url.clone(),
            is_default: m.is_default,
            enabled: m.enabled,
            context_window: m.context_window,
            max_tokens: m.max_tokens,
        }
    }
}

#[cfg(test)]
mod spec_tests {
    use super::*;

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
            (ClientKind::OpenCodeGo, "\"opencode-go\""),
        ];
        for (kind, json) in pairs {
            assert_eq!(serde_json::to_string(&kind).unwrap(), json);
            assert_eq!(serde_json::from_str::<ClientKind>(json).unwrap(), kind);
        }
        assert!(ProviderSpec::find("custom").is_none());
    }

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
    fn opencode_go_spec_uses_native_client() {
        let s = ProviderSpec::find("opencode-go").expect("opencode-go spec");
        assert_eq!(s.client, ClientKind::OpenCodeGo);
        assert!(s.requires_api_key);
        assert_eq!(s.default_model, "deepseek-v4.1-flash");
        assert!(s
            .default_base_url
            .starts_with("https://opencode.ai/inference/go"));
    }

    #[test]
    fn legacy_requires_key_semantics_are_preserved() {
        assert!(ProviderSpec::find("openai").unwrap().requires_api_key);
        assert!(!ProviderSpec::find("ollama").unwrap().requires_api_key);
        assert!(!ProviderSpec::find("lmstudio").unwrap().requires_api_key);
    }
}
