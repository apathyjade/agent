//! `initialize` 载荷与管道命名的契约测试。

use agent_protocol::initialize::{pipe_name_for, InitializeParams, InitializeResult};
use agent_protocol::PROTOCOL_VERSION;
use serde_json::json;

#[test]
fn params_default_to_no_replay() {
    let params: InitializeParams = serde_json::from_value(json!({})).unwrap();
    assert_eq!(params.client_version, "");
    assert_eq!(params.since_seq, None);
}

#[test]
fn pipe_name_is_sanitized() {
    assert_eq!(pipe_name_for("Alice Smith"), r"\\.\pipe\agent-alice-smith");
    assert_eq!(pipe_name_for(""), r"\\.\pipe\agent-default");
    assert_eq!(pipe_name_for("a.b/c"), r"\\.\pipe\agent-a-b-c");
}

#[test]
fn initialize_result_tolerates_missing_optional_fields() {
    let result: InitializeResult = serde_json::from_value(json!({
        "protocol_version": PROTOCOL_VERSION,
        "server_version": "x",
        "busy": false,
        "last_seq": 7
    }))
    .unwrap();
    assert_eq!(result.pid, 0);
    assert_eq!(result.last_seq, 7);
}

#[test]
fn compatibility_checks_protocol_version() {
    let mut result = InitializeResult {
        protocol_version: PROTOCOL_VERSION,
        server_version: "x".into(),
        pid: 0,
        busy: false,
        last_seq: 0,
    };
    assert!(result.is_compatible());
    result.protocol_version += 1;
    assert!(!result.is_compatible());
}
