//! Smoke tests for the Rig provider wiring.
//!
//! These build a provider for every configured backend without sending a
//! request: `create_rig_provider` must turn a [`ModelConfig`] into a Rig model
//! on every supported wire.

#![allow(clippy::disallowed_methods)]

use agent_llm::catalog::ClientKind;
use agent_llm::model::ModelConfig;
use agent_llm::rig::create_rig_provider;

fn model_config(
    provider: &str,
    client: ClientKind,
    name: &str,
    base_url: Option<&str>,
) -> ModelConfig {
    ModelConfig {
        id: format!("{}-{}", provider, name),
        name: name.to_string(),
        display_name: name.to_string(),
        provider: provider.to_string(),
        client,
        headers: std::collections::BTreeMap::new(),
        api_key: "test-key".to_string(),
        base_url: base_url.map(|url| url.to_string()),
        is_default: false,
        enabled: true,
        context_window: None,
        max_tokens: None,
    }
}

#[test]
fn builds_a_provider_for_every_native_backend() {
    let cases = [
        ("openai", ClientKind::OpenAi, "gpt-4o"),
        ("anthropic", ClientKind::Anthropic, "claude-sonnet-4-5"),
        ("google", ClientKind::Gemini, "gemini-2.5-pro"),
        ("groq", ClientKind::Groq, "llama-3.3-70b-versatile"),
        ("deepseek", ClientKind::DeepSeek, "deepseek-chat"),
        ("moonshot", ClientKind::Moonshot, "kimi-k2"),
        ("ollama", ClientKind::Ollama, "llama3.2"),
    ];

    for (provider, client, name) in cases {
        let config = model_config(provider, client, name, None);
        let built = create_rig_provider(&config)
            .unwrap_or_else(|e| panic!("{provider} provider failed to build: {e}"));
        assert_eq!(built.model_id(), name);
    }
}

#[test]
fn builds_openai_compatible_provider_from_a_full_chat_completions_url() {
    let config = model_config(
        "zhipu",
        ClientKind::OpenAiCompatible,
        "glm-4-flash",
        Some("https://open.bigmodel.cn/api/paas/v4/chat/completions"),
    );

    let built = create_rig_provider(&config).expect("openai-compatible provider should build");
    assert_eq!(built.model_id(), "glm-4-flash");
}

#[test]
fn builds_openai_compatible_provider_without_a_config_path() {
    let config = model_config(
        "lmstudio",
        ClientKind::OpenAiCompatible,
        "local-model",
        None,
    );

    let built =
        create_rig_provider(&config).expect("default openai-compatible provider should build");
    assert_eq!(built.model_id(), "local-model");
}

#[test]
fn builds_custom_provider_from_configured_base_url() {
    let config = model_config(
        "my-gateway",
        ClientKind::OpenAiCompatible,
        "custom-model",
        Some("https://gw.example.com/v1/chat/completions"),
    );

    let built = create_rig_provider(&config).expect("custom provider should build");
    assert_eq!(built.model_id(), "custom-model");
}

#[test]
fn builds_llamacpp_provider_from_default_url() {
    let config = model_config(
        "llamacpp",
        ClientKind::OpenAiCompatible,
        "local-model",
        None,
    );

    let built = create_rig_provider(&config).expect("llamacpp should build");
    assert_eq!(built.model_id(), "local-model");
}
