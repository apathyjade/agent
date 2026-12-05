use serde::{Deserialize, Serialize};

/// 支持的模型供应商。序列化名为小写字符串，与配置文件中的 `provider` 字段一致。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelProvider {
    OpenAI,
    Anthropic,
    Google,
    Groq,
    DeepSeek,
    Zhipu,
    Moonshot,
    SiliconFlow,
    Ollama,
    LlamaCpp,
    LMStudio,
    Custom,
}

impl std::fmt::Display for ModelProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ModelProvider {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "openai" => Ok(ModelProvider::OpenAI),
            "anthropic" => Ok(ModelProvider::Anthropic),
            "google" => Ok(ModelProvider::Google),
            "groq" => Ok(ModelProvider::Groq),
            "deepseek" => Ok(ModelProvider::DeepSeek),
            "zhipu" => Ok(ModelProvider::Zhipu),
            "moonshot" => Ok(ModelProvider::Moonshot),
            "siliconflow" => Ok(ModelProvider::SiliconFlow),
            "ollama" => Ok(ModelProvider::Ollama),
            "lmstudio" => Ok(ModelProvider::LMStudio),
            "llamacpp" => Ok(ModelProvider::LlamaCpp),
            "custom" => Ok(ModelProvider::Custom),
            _ => Err(format!("Unknown provider: {}", s)),
        }
    }
}

/// 全部 provider 变体（顺序即展示顺序）。
const ALL_PROVIDERS: &[ModelProvider] = &[
    ModelProvider::OpenAI,
    ModelProvider::Anthropic,
    ModelProvider::Google,
    ModelProvider::Groq,
    ModelProvider::DeepSeek,
    ModelProvider::Zhipu,
    ModelProvider::Moonshot,
    ModelProvider::SiliconFlow,
    ModelProvider::Ollama,
    ModelProvider::LlamaCpp,
    ModelProvider::LMStudio,
    ModelProvider::Custom,
];

impl ModelProvider {
    /// 序列化名（小写字符串）。
    pub fn as_str(&self) -> &'static str {
        match self {
            ModelProvider::OpenAI => "openai",
            ModelProvider::Anthropic => "anthropic",
            ModelProvider::Google => "google",
            ModelProvider::Groq => "groq",
            ModelProvider::DeepSeek => "deepseek",
            ModelProvider::Zhipu => "zhipu",
            ModelProvider::Moonshot => "moonshot",
            ModelProvider::SiliconFlow => "siliconflow",
            ModelProvider::Ollama => "ollama",
            ModelProvider::LlamaCpp => "llamacpp",
            ModelProvider::LMStudio => "lmstudio",
            ModelProvider::Custom => "custom",
        }
    }

    /// 该 provider 的元数据（单一事实源）。
    pub fn spec(&self) -> &'static crate::catalog::ProviderSpec {
        crate::catalog::ProviderSpec::find(self.as_str())
            .expect("每个 ModelProvider 都必须有 ProviderSpec")
    }

    /// 是否必须提供 API key。
    pub fn requires_api_key(&self) -> bool {
        self.spec().requires_api_key
    }

    /// 内置默认 API 地址。
    pub fn default_base_url(&self) -> String {
        self.spec().default_base_url.to_string()
    }

    /// 是否使用 OpenAI 风格的 Chat Completions 协议（Anthropic 是唯一例外）。
    pub fn is_compatible_with_openai_api(&self) -> bool {
        !matches!(self.spec().client, crate::catalog::ClientKind::Anthropic)
    }

    /// 全部变体。
    pub fn all() -> &'static [ModelProvider] {
        ALL_PROVIDERS
    }
}

/// 一个已配置模型的完整信息。
///
/// `id` 是配置内的唯一键（用于注册表查找），`name` 是发给供应商的模型名，
/// `display_name` 只用于界面展示。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub provider: ModelProvider,
    pub api_key: String,
    pub base_url: Option<String>,
    pub is_default: bool,
    pub enabled: bool,
    pub context_window: Option<u32>,
    pub max_tokens: Option<u32>,
}

impl ModelConfig {
    /// 该供应商的内置 API 地址；`Custom` 没有默认值，返回空串。
    pub fn default_base_url(&self) -> String {
        self.provider.default_base_url()
    }

    /// 实际生效的地址：用户配置的 `base_url` 优先，否则回退到内置默认值。
    pub fn effective_base_url(&self) -> String {
        self.base_url
            .clone()
            .unwrap_or_else(|| self.default_base_url())
    }

    /// 该供应商是否说 OpenAI 风格的 Chat Completions 协议。
    ///
    /// 注意 Anthropic 是唯一不兼容的例外。
    pub fn is_compatible_with_openai_api(&self) -> bool {
        self.provider.is_compatible_with_openai_api()
    }
}

/// 默认模型：第一个 `is_default && enabled`，否则第一个 `enabled`。
pub fn default_model(models: &[ModelConfig]) -> Option<&ModelConfig> {
    models
        .iter()
        .find(|m| m.is_default && m.enabled)
        .or_else(|| models.iter().find(|m| m.enabled))
}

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
            assert_eq!(
                p.is_compatible_with_openai_api(),
                *p != ModelProvider::Anthropic
            );
        }
    }

    #[test]
    fn default_base_urls_are_unchanged_for_key_providers() {
        assert_eq!(
            ModelProvider::OpenAI.default_base_url(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            ModelProvider::Anthropic.default_base_url(),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            ModelProvider::Ollama.default_base_url(),
            "http://localhost:11434/v1/chat/completions"
        );
        assert_eq!(
            ModelProvider::LMStudio.default_base_url(),
            "http://localhost:1234/v1/chat/completions"
        );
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
