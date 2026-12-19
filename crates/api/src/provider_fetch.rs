//! 从 provider 的 `/models` 拉取模型清单并规范化。
//!
//! 各家返回形状不同：OpenAI 兼容是 `{"data":[{"id":..}]}`，Gemini 是
//! `{"models":[{"name":"models/.."}]}`，Ollama 是 `{"models":[{"name":".."}]}`。

use std::collections::BTreeMap;

use agent_llm::catalog::ClientKind;
use serde_json::Value;

use crate::config::CachedModel;

/// 把 provider 返回的模型清单 JSON 规范化成 [`CachedModel`]。
///
/// 按 [`ClientKind`] 分派形状：OpenAI 系（含 Anthropic 的 `data[].id`）用
/// `data[].id`；Gemini 用 `models[].name`（去掉 `models/` 前缀）；Ollama 用
/// `models[].name`。字段缺失或形状不符时返回空 vec，不 panic。
pub fn normalize_models(client: ClientKind, body: &Value) -> Vec<CachedModel> {
    let pick = |arr: &[Value], key: &str, strip: Option<&str>| -> Vec<CachedModel> {
        arr.iter()
            .filter_map(|item| {
                let raw = item.get(key)?.as_str()?;
                let id = match strip {
                    Some(prefix) => raw.strip_prefix(prefix).unwrap_or(raw),
                    None => raw,
                };
                Some(CachedModel {
                    id: id.to_string(),
                    name: id.to_string(),
                    context_window: None,
                })
            })
            .collect()
    };

    match client {
        ClientKind::Gemini => body
            .get("models")
            .and_then(Value::as_array)
            .map(|arr| pick(arr, "name", Some("models/")))
            .unwrap_or_default(),
        ClientKind::Ollama => body
            .get("models")
            .and_then(Value::as_array)
            .map(|arr| pick(arr, "name", None))
            .unwrap_or_default(),
        // OpenAI / Anthropic / Groq / DeepSeek / Moonshot / OpenAiCompatible / OpenCodeGo 都用 `data[].id`。
        ClientKind::OpenAi
        | ClientKind::Anthropic
        | ClientKind::Groq
        | ClientKind::DeepSeek
        | ClientKind::Moonshot
        | ClientKind::OpenAiCompatible
        | ClientKind::OpenCodeGo => body
            .get("data")
            .and_then(Value::as_array)
            .map(|arr| pick(arr, "id", None))
            .unwrap_or_default(),
    }
}

/// 从 URL 取出 `scheme://host[:port]`，用于拼接原生模型清单端点。
fn origin_of(url: &str) -> String {
    match url.find("://") {
        Some(scheme_end) => {
            let after = scheme_end + 3;
            match url[after..].find('/') {
                Some(path_start) => url[..after + path_start].to_string(),
                None => url.to_string(),
            }
        }
        None => url.to_string(),
    }
}

/// OpenAI 兼容的模型清单前缀：去掉已知的 `/chat/completions` 后缀。
fn openai_models_base(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    match trimmed.strip_suffix("/chat/completions") {
        Some(base) => base.trim_end_matches('/').to_string(),
        None => trimmed.to_string(),
    }
}

/// Anthropic 的模型清单前缀：去掉 `/messages` 后缀。
fn anthropic_models_base(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    match trimmed.strip_suffix("/messages") {
        Some(base) => base.trim_end_matches('/').to_string(),
        None => trimmed.to_string(),
    }
}

/// 把附加请求头追加到请求构造器上（后写覆盖同名头）。
///
/// header 值属于只写凭证，调用方不得把它写入日志或错误信息。
fn apply_headers(
    mut request: reqwest::RequestBuilder,
    headers: &BTreeMap<String, String>,
) -> reqwest::RequestBuilder {
    for (key, value) in headers {
        request = request.header(key.as_str(), value.as_str());
    }
    request
}

/// 从 provider 的 `/models` 拉取模型清单。
///
/// `base_url` 为空时直接报错（预设默认地址由调用方补齐）。失败返回错误，
/// 调用方应保留旧缓存。
pub async fn fetch_models(
    client_kind: ClientKind,
    base_url: &str,
    api_key: &str,
    headers: &BTreeMap<String, String>,
) -> Result<Vec<CachedModel>, String> {
    let effective = base_url.trim();
    if effective.is_empty() {
        return Err("provider has no base URL".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let request = match client_kind {
        ClientKind::OpenAi
        | ClientKind::Groq
        | ClientKind::DeepSeek
        | ClientKind::Moonshot
        | ClientKind::OpenAiCompatible
        | ClientKind::OpenCodeGo => {
            let url = format!("{}/models", openai_models_base(effective));
            client.get(url).bearer_auth(api_key)
        }
        ClientKind::Anthropic => {
            let url = format!("{}/models", anthropic_models_base(effective));
            client
                .get(url)
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01")
        }
        ClientKind::Gemini => {
            let url = format!("{}/v1beta/models", origin_of(effective));
            client.get(url).query(&[("key", api_key)])
        }
        ClientKind::Ollama => {
            let url = format!("{}/api/tags", origin_of(effective));
            client.get(url)
        }
    };
    let request = apply_headers(request, headers);

    let response = request
        .send()
        .await
        .map_err(|e| format!("failed to reach provider: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("provider returned status {}", response.status()));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|e| format!("failed to parse provider response: {e}"))?;
    Ok(normalize_models(client_kind, &body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_openai_shape() {
        let body: Value =
            serde_json::from_str(r#"{"data":[{"id":"gpt-4o"},{"id":"gpt-4o-mini"}]}"#).unwrap();
        let out = normalize_models(ClientKind::OpenAi, &body);
        assert_eq!(
            out.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["gpt-4o", "gpt-4o-mini"]
        );
    }

    #[test]
    fn normalizes_anthropic_and_gemini_and_ollama() {
        let a: Value = serde_json::from_str(r#"{"data":[{"id":"claude-x"}]}"#).unwrap();
        assert_eq!(
            normalize_models(ClientKind::Anthropic, &a)[0].id,
            "claude-x"
        );

        let g: Value =
            serde_json::from_str(r#"{"models":[{"name":"models/gemini-2.5-flash"}]}"#).unwrap();
        assert_eq!(
            normalize_models(ClientKind::Gemini, &g)[0].id,
            "gemini-2.5-flash"
        );

        let o: Value = serde_json::from_str(r#"{"models":[{"name":"llama3.3"}]}"#).unwrap();
        assert_eq!(normalize_models(ClientKind::Ollama, &o)[0].id, "llama3.3");
    }

    #[test]
    fn bad_body_is_empty_not_panic() {
        let body: Value = serde_json::from_str(r#"{"nope":1}"#).unwrap();
        assert!(normalize_models(ClientKind::OpenAi, &body).is_empty());
    }
}
