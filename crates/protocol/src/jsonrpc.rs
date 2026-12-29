use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub mod codes {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL: i64 = -32603;
    pub const BUSY: i64 = 1001;
    pub const UNIMPLEMENTED: i64 = 1002;
    pub const NOT_FOUND: i64 = 1003;
    pub const WORKSPACE_NOT_READY: i64 = 1004;
    pub const MODEL_NOT_CONFIGURED: i64 = 1005;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for RpcError {}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventFrame {
    pub topic: String,
    pub seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Request(Request),
    Response { id: u64, result: Value },
    Error { id: u64, error: RpcError },
    Event(EventFrame),
}

impl Message {
    pub fn to_value(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("jsonrpc".into(), Value::String("2.0".into()));
        match self {
            Message::Request(req) => {
                obj.insert("id".into(), Value::from(req.id));
                obj.insert("method".into(), Value::String(req.method.clone()));
                obj.insert("params".into(), req.params.clone());
            }
            Message::Response { id, result } => {
                obj.insert("id".into(), Value::from(*id));
                obj.insert("result".into(), result.clone());
            }
            Message::Error { id, error } => {
                obj.insert("id".into(), Value::from(*id));
                obj.insert(
                    "error".into(),
                    serde_json::to_value(error).unwrap_or(Value::Null),
                );
            }
            Message::Event(frame) => {
                obj.insert("method".into(), Value::String("event".into()));
                obj.insert(
                    "params".into(),
                    serde_json::to_value(frame).unwrap_or(Value::Null),
                );
            }
        }
        Value::Object(obj)
    }
}

pub const EVENT_METHOD: &str = "event";

pub fn encode(msg: &Message) -> String {
    let line = serde_json::to_string(&msg.to_value()).expect("message always serializes");
    debug_assert!(!line.contains('\n'), "encoded frame must be a single line");
    line
}

pub fn decode(line: &str) -> Result<Message, RpcError> {
    let value: Value = serde_json::from_str(line)
        .map_err(|e| RpcError::new(codes::PARSE_ERROR, format!("invalid JSON: {e}")))?;
    from_value(value)
}

fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::new(codes::INVALID_REQUEST, message)
}

fn take_id(obj: &Map<String, Value>) -> Result<u64, RpcError> {
    obj.get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("missing or invalid `id`"))
}

fn from_value(value: Value) -> Result<Message, RpcError> {
    let obj = match value {
        Value::Object(obj) => obj,
        _ => return Err(invalid("frame must be a JSON object")),
    };

    match obj.get("jsonrpc").and_then(Value::as_str) {
        Some("2.0") => {}
        Some(other) => return Err(invalid(format!("unsupported jsonrpc version: {other}"))),
        None => return Err(invalid("missing `jsonrpc`")),
    }

    if let Some(method) = obj.get("method").and_then(Value::as_str) {
        if method == EVENT_METHOD {
            let params = obj
                .get("params")
                .cloned()
                .ok_or_else(|| invalid("event frame requires `params`"))?;
            let frame: EventFrame = serde_json::from_value(params)
                .map_err(|e| invalid(format!("invalid event params: {e}")))?;
            return Ok(Message::Event(frame));
        }

        let id = take_id(&obj)?;
        let params = obj
            .get("params")
            .cloned()
            .unwrap_or_else(|| Value::Object(Map::new()));
        return Ok(Message::Request(Request {
            id,
            method: method.to_string(),
            params,
        }));
    }

    if obj.contains_key("result") {
        let id = take_id(&obj)?;
        let result = obj.get("result").cloned().unwrap_or(Value::Null);
        return Ok(Message::Response { id, result });
    }

    if let Some(error) = obj.get("error") {
        let id = take_id(&obj)?;
        let error: RpcError = serde_json::from_value(error.clone())
            .map_err(|e| invalid(format!("invalid error body: {e}")))?;
        return Ok(Message::Error { id, error });
    }

    Err(invalid("frame must carry `method`, `result`, or `error`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_and_error_roundtrip() {
        let response = Message::Response {
            id: 1,
            result: serde_json::json!({"ok": true}),
        };
        assert_eq!(decode(&encode(&response)).unwrap(), response);

        let error = Message::Error {
            id: 2,
            error: RpcError::new(codes::BUSY, "session busy")
                .with_data(serde_json::json!({"session_id": "s1"})),
        };
        assert_eq!(decode(&encode(&error)).unwrap(), error);
    }

    #[test]
    fn missing_params_defaults_to_empty_object() {
        let msg = decode(r#"{"jsonrpc":"2.0","id":3,"method":"initialize"}"#).unwrap();
        match msg {
            Message::Request(req) => assert_eq!(req.params, serde_json::json!({})),
            other => panic!("expected request, got {other:?}"),
        }
    }

    #[test]
    fn wrong_version_is_invalid_request() {
        assert_eq!(
            decode(r#"{"jsonrpc":"1.0","id":1,"method":"x"}"#)
                .unwrap_err()
                .code,
            codes::INVALID_REQUEST
        );
    }
}
