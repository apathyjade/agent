use agent_protocol::jsonrpc::{decode, encode, Message, Request};

#[test]
fn request_roundtrips_through_one_line() {
    let msg = Message::Request(Request {
        id: 7,
        method: "initialize".into(),
        params: serde_json::json!({}),
    });
    let line = encode(&msg);
    assert!(!line.contains('\n'));
    assert_eq!(decode(&line).unwrap(), msg);
}

#[test]
fn event_frame_carries_turn_id() {
    let line = r#"{"jsonrpc":"2.0","method":"event","params":{"topic":"stream_chunk","seq":3,"session_id":"s1","turn_id":"t1","payload":{"content":"hi"}}}"#;
    match decode(line).unwrap() {
        Message::Event(e) => {
            assert_eq!(e.seq, 3);
            assert_eq!(e.turn_id.as_deref(), Some("t1"));
        }
        other => panic!("expected event, got {other:?}"),
    }
}

#[test]
fn unknown_method_on_response_shape_is_rejected() {
    assert_eq!(
        decode(r#"{"jsonrpc":"2.0","id":1}"#).unwrap_err().code,
        -32600
    );
}

#[test]
fn bad_json_is_parse_error() {
    assert_eq!(decode("{not json").unwrap_err().code, -32700);
}
