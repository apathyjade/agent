//! 配置域（model / provider / settings）的协议方法：happy path 与参数校验。

use std::sync::{Arc, Mutex};

use agent_api::state::{AppState, Paths};
use agent_protocol::jsonrpc::{Message, Request};
use agent_server::dispatch::Server;
use agent_server::sink::{LineWriter, ProtocolEventSink};
use serde_json::{json, Value};

#[derive(Default)]
struct MemoryWriter {
    lines: Mutex<Vec<String>>,
}

impl LineWriter for MemoryWriter {
    fn write_line(&self, line: String) {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(line);
    }
}

fn test_server(dir: &std::path::Path) -> Arc<Server> {
    let paths = Paths {
        data_dir: dir.join("data"),
        config_dir: dir.join("config"),
        resource_dir: dir.join("resource"),
    };
    let sink = Arc::new(ProtocolEventSink::new(
        Arc::new(MemoryWriter::default()),
        10,
    ));
    let state = Arc::new(AppState::new(sink.clone(), paths).expect("AppState should build"));
    Arc::new(Server::new(state, sink))
}

fn request(method: &str, params: Value) -> Message {
    Message::Request(Request {
        id: 1,
        method: method.to_string(),
        params,
    })
}

fn result_of(outcome: &agent_server::dispatch::Outcome) -> Value {
    match outcome.response.as_ref().expect("response") {
        Message::Response { result, .. } => result.clone(),
        other => panic!("expected response, got {other:?}"),
    }
}

fn error_code(outcome: &agent_server::dispatch::Outcome) -> i64 {
    match outcome.response.as_ref().expect("response") {
        Message::Error { error, .. } => error.code,
        other => panic!("expected error, got {other:?}"),
    }
}

#[tokio::test]
async fn provider_setup_then_read_default_model() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let setup = server
        .handle(request(
            "provider.setup_provider",
            json!({
                "provider": "custom-provider",
                "api_key": "k",
                "client": "openai-compatible",
                "models": [{ "id": "m1", "name": "Model One" }],
            }),
        ))
        .await;
    assert_eq!(result_of(&setup), Value::Null);

    let set = server
        .handle(request(
            "model.set_default_model",
            json!({ "provider": "custom-provider", "id": "m1" }),
        ))
        .await;
    assert_eq!(result_of(&set), Value::Null);

    let read = server
        .handle(request("model.get_default_model", json!({})))
        .await;
    let model = result_of(&read);
    assert_eq!(model["provider"], "custom-provider");
    assert_eq!(model["model_id"], "m1");
}

#[tokio::test]
async fn provider_list_returns_builtin_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("provider.list_providers", json!({})))
        .await;
    let providers = result_of(&outcome)
        .as_array()
        .expect("providers array")
        .clone();
    assert!(!providers.is_empty());
    assert!(providers.iter().all(|p| p["id"].is_string()));
}

#[tokio::test]
async fn custom_provider_setup_lists_metadata_without_header_values() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let setup = server
        .handle(request(
            "provider.setup_provider",
            json!({
                "provider": "my-gw",
                "api_key": "secret-key",
                "base_url": "http://127.0.0.1:1/v1/chat/completions",
                "name": "My Gateway",
                "client": "openai-compatible",
                "headers": { "Authorization": "Bearer secret" },
                "models": [{ "id": "m1", "name": "M1", "context_window": 8192 }]
            }),
        ))
        .await;
    assert_eq!(result_of(&setup), Value::Null);

    let list = server
        .handle(request("provider.list_providers", json!({})))
        .await;
    let providers = result_of(&list)
        .as_array()
        .expect("providers array")
        .clone();
    let custom = providers
        .iter()
        .find(|p| p["id"] == "my-gw")
        .expect("custom provider listed");
    assert_eq!(custom["name"], "My Gateway");
    assert_eq!(custom["client"], "openai-compatible");
    assert_eq!(custom["is_custom"], true);
    assert_eq!(custom["requires_api_key"], false);
    assert_eq!(custom["configured"], true);
    assert_eq!(custom["header_keys"], json!(["Authorization"]));
    assert_eq!(custom["available_models"][0]["id"], "m1");

    let text = serde_json::to_string(&providers).unwrap();
    assert!(!text.contains("Bearer secret"), "响应不得暴露 header 值");
    assert!(!text.contains("secret-key"), "响应不得暴露 api_key");
}

#[tokio::test]
async fn setup_provider_rejects_invalid_client() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request(
            "provider.update_provider_config",
            json!({ "provider": "openai", "client": "bogus" }),
        ))
        .await;
    assert_eq!(error_code(&outcome), -32602);
}

#[tokio::test]
async fn fetch_models_for_unknown_provider_errors() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request(
            "provider.fetch_models",
            json!({ "provider": "nope" }),
        ))
        .await;
    let message = match outcome.response.as_ref().expect("response") {
        Message::Error { error, .. } => error.message.clone(),
        other => panic!("expected error, got {other:?}"),
    };
    assert!(
        message.contains("unknown provider"),
        "expected unknown provider error, got: {message}"
    );
}

#[tokio::test]
async fn settings_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let update = server
        .handle(request(
            "settings.update_settings",
            json!({ "settings": { "theme": "dark" } }),
        ))
        .await;
    assert_eq!(result_of(&update), Value::Null);

    let read = server
        .handle(request("settings.get_settings", json!({})))
        .await;
    let settings = result_of(&read);
    assert_eq!(settings["theme"], "dark");
}

#[tokio::test]
async fn malformed_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let missing = server
        .handle(request(
            "model.set_default_model",
            json!({ "provider": "openai" }),
        ))
        .await;
    assert_eq!(error_code(&missing), -32602);

    let bad_type = server
        .handle(request(
            "settings.update_settings",
            json!({ "settings": 1 }),
        ))
        .await;
    assert_eq!(error_code(&bad_type), -32602);
}
