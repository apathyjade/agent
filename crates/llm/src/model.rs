use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::catalog::{ClientKind, ProviderSpec};

/// 一个已配置模型的完整信息。
///
/// `id` 是配置内的唯一键（用于注册表查找），`name` 是发给供应商的模型名，
/// `display_name` 只用于界面展示。`provider` 是 provider 配置 id（字符串，
/// 不仅限于预设）；`client` 决定实际使用的协议；`headers` 是附加请求头。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub provider: String,
    pub client: ClientKind,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub api_key: String,
    pub base_url: Option<String>,
    pub is_default: bool,
    pub enabled: bool,
    pub context_window: Option<u32>,
    pub max_tokens: Option<u32>,
}

impl ModelConfig {
    /// 该供应商的内置 API 地址；未匹配预设（自定义 provider）时返回空串。
    pub fn default_base_url(&self) -> String {
        ProviderSpec::find(&self.provider)
            .map(|s| s.default_base_url.to_string())
            .unwrap_or_default()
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
        !matches!(self.client, ClientKind::Anthropic)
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

    fn sample(provider: &str, client: ClientKind, base_url: Option<&str>) -> ModelConfig {
        ModelConfig {
            id: "m".into(),
            name: "gpt-4o".into(),
            display_name: "GPT".into(),
            provider: provider.into(),
            client,
            headers: BTreeMap::new(),
            api_key: "".into(),
            base_url: base_url.map(str::to_string),
            is_default: true,
            enabled: true,
            context_window: None,
            max_tokens: None,
        }
    }

    #[test]
    fn anthropic_is_the_only_incompatible_client() {
        let kinds = [
            ClientKind::OpenAi,
            ClientKind::Anthropic,
            ClientKind::Gemini,
            ClientKind::Groq,
            ClientKind::DeepSeek,
            ClientKind::Moonshot,
            ClientKind::Ollama,
            ClientKind::OpenAiCompatible,
            ClientKind::OpenCodeGo,
        ];
        for kind in kinds {
            let m = sample("p", kind, None);
            assert_eq!(
                m.is_compatible_with_openai_api(),
                kind != ClientKind::Anthropic
            );
        }
    }

    #[test]
    fn default_base_urls_are_unchanged_for_key_providers() {
        assert_eq!(
            sample("openai", ClientKind::OpenAi, None).default_base_url(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            sample("anthropic", ClientKind::Anthropic, None).default_base_url(),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            sample("ollama", ClientKind::Ollama, None).default_base_url(),
            "http://localhost:11434/v1/chat/completions"
        );
        assert_eq!(
            sample("lmstudio", ClientKind::OpenAiCompatible, None).default_base_url(),
            "http://localhost:1234/v1/chat/completions"
        );
        // 自定义 provider 没有预设，默认地址为空串。
        assert_eq!(
            sample("my-gateway", ClientKind::OpenAiCompatible, None).default_base_url(),
            ""
        );
    }

    #[test]
    fn old_config_json_without_llamacpp_still_deserializes() {
        let json = r#"{"id":"m","name":"gpt-4o","display_name":"GPT","provider":"openai","client":"openai","api_key":"","base_url":null,"is_default":true,"enabled":true,"context_window":null,"max_tokens":null}"#;
        let m: ModelConfig = serde_json::from_str(json).expect("old config must load");
        assert_eq!(m.provider, "openai");
        assert_eq!(m.client, ClientKind::OpenAi);
        assert!(m.headers.is_empty());
        assert!(m.is_default);
    }

    #[test]
    fn model_config_round_trips_provider_client_and_headers() {
        let mut m = sample(
            "my-gateway",
            ClientKind::OpenAiCompatible,
            Some("https://gw/v1/chat/completions"),
        );
        m.headers
            .insert("X-Org".into(), "a".into());
        assert_eq!(m.effective_base_url(), "https://gw/v1/chat/completions");
        assert!(m.is_compatible_with_openai_api());
        assert_eq!(m.default_base_url(), "");
        let json = serde_json::to_string(&m).expect("serialize");
        let back: ModelConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.provider, "my-gateway");
        assert_eq!(back.client, ClientKind::OpenAiCompatible);
        assert_eq!(back.headers.get("X-Org").map(String::as_str), Some("a"));
    }
}
