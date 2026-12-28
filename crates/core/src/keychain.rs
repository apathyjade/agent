use keyring::{Entry, Error};

const SERVICE_NAME: &str = "agent-ai-client";

pub fn store_api_key(model_id: &str, api_key: &str) -> Result<(), String> {
    let entry = Entry::new(SERVICE_NAME, model_id)
        .map_err(|e| format!("Failed to create keychain entry: {e}"))?;
    entry
        .set_password(api_key)
        .map_err(|e| format!("Failed to store API key: {e}"))
}

pub fn get_api_key(model_id: &str) -> Result<Option<String>, String> {
    let entry = match Entry::new(SERVICE_NAME, model_id) {
        Ok(e) => e,
        Err(_) => return Ok(None),
    };
    match entry.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Failed to read API key: {e}")),
    }
}

pub fn delete_api_key(model_id: &str) -> Result<(), String> {
    let entry = match Entry::new(SERVICE_NAME, model_id) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    entry
        .delete_credential()
        .map_err(|e| format!("Failed to delete API key: {e}"))
}

pub fn resolve_api_key(model_id: &str, fallback: &str) -> String {
    if !fallback.is_empty() {
        return fallback.to_string();
    }
    get_api_key(model_id).ok().flatten().unwrap_or_default()
}

const PROVIDER_PREFIX: &str = "provider:";

pub fn delete_provider_key(provider_id: &str) -> Result<(), String> {
    delete_api_key(&format!("{PROVIDER_PREFIX}{provider_id}"))
}

pub fn store_provider_key(provider_id: &str, api_key: &str) -> Result<(), String> {
    store_api_key(&format!("{PROVIDER_PREFIX}{provider_id}"), api_key)
}

pub fn resolve_provider_key(
    provider_id: &str,
    legacy_model_id: Option<&str>,
    fallback: &str,
) -> String {
    let scoped = format!("{PROVIDER_PREFIX}{provider_id}");
    if let Ok(Some(key)) = get_api_key(&scoped) {
        if !key.is_empty() {
            return key;
        }
    }
    if let Some(mid) = legacy_model_id {
        if let Ok(Some(key)) = get_api_key(mid) {
            if !key.is_empty() {
                return key;
            }
        }
    }
    fallback.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_provider_key_prefers_fallback_when_keyring_empty() {
        assert_eq!(
            resolve_provider_key("nonexistent-provider-xyz", None, "plain"),
            "plain"
        );
    }
}
