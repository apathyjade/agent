//! 意图域（intent / intent_plan）的协议方法：happy path 与参数校验。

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
async fn create_domain_then_list_domains() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "intent.create_intent_domain",
            json!({ "name": "测试领域", "description": "测试用" }),
        ))
        .await;
    let domain = result_of(&created);
    assert_eq!(domain["name"], "测试领域");
    assert_eq!(domain["is_active"], false);

    let listed = server
        .handle(request("intent.list_intent_domains", json!({})))
        .await;
    let domains = result_of(&listed)
        .as_array()
        .expect("domains array")
        .clone();
    assert!(domains.iter().any(|item| item["name"] == "测试领域"));
}

#[tokio::test]
async fn active_domain_is_null_or_an_object() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("intent.get_active_intent_domain", json!({})))
        .await;
    let value = result_of(&outcome);
    assert!(value.is_null() || value["id"].is_string());
}

#[tokio::test]
async fn cancelling_a_missing_plan_is_a_business_error() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request(
            "intent_plan.cancel_plan",
            json!({ "plan_id": "no-such-plan" }),
        ))
        .await;
    // 计划不存在是业务错误（内部错误码），不是 panic，也不是未知方法。
    assert_eq!(error_code(&outcome), -32603);
}

#[tokio::test]
async fn malformed_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let missing = server
        .handle(request("intent.list_intents", json!({})))
        .await;
    assert_eq!(error_code(&missing), -32602);

    let bad_type = server
        .handle(request(
            "intent.set_intent_enabled",
            json!({ "id": "i1", "enabled": "yes" }),
        ))
        .await;
    assert_eq!(error_code(&bad_type), -32602);

    let bad_intent = server
        .handle(request(
            "intent.create_intent",
            json!({ "domain_id": "d1", "intent": 1 }),
        ))
        .await;
    assert_eq!(error_code(&bad_intent), -32602);
}
