//! JSON-RPC 2.0 信封与 NDJSON 帧。
//!
//! 与 `agent-server` 之间的每一行都是一条完整消息：请求、响应、错误或事件。
//! 事件复用 JSON-RPC 的「服务端通知」形状（有 `method`、无 `id`），这样客户端
//! 只需要一个解析器就能同时处理调用结果和推送。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// 协议规定的错误码。
pub mod codes {
    /// 帧不是合法 JSON。
    pub const PARSE_ERROR: i64 = -32700;
    /// 帧形状不合法（缺字段、类型错误、`jsonrpc` 版本不对）。
    pub const INVALID_REQUEST: i64 = -32600;
    /// 方法名未注册。
    pub const METHOD_NOT_FOUND: i64 = -32601;
    /// 参数不符合方法签名。
    pub const INVALID_PARAMS: i64 = -32602;
    /// 服务端内部故障。
    pub const INTERNAL: i64 = -32603;
    /// 会话已有进行中的回合。
    pub const BUSY: i64 = 1001;
    /// 方法已声明但尚未实现。
    pub const UNIMPLEMENTED: i64 = 1002;
}

/// 客户端发起的一次调用。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// 调用方生成的递增 id，用于匹配响应。
    pub id: u64,
    /// 方法名，取值见 [`crate::methods`]。
    pub method: String,
    /// 方法参数；无参数时为 `{}`。
    #[serde(default)]
    pub params: Value,
}

/// 调用失败时返回的错误体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    /// 见 [`codes`]。
    pub code: i64,
    /// 可直接展示的错误描述。
    pub message: String,
    /// 结构化补充信息，可选。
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
    /// 用错误码与描述构造。
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// 附加结构化数据。
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

/// 服务端推送的一条业务事件。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventFrame {
    /// 事件主题（与 Tauri 时代的事件名一致）。
    pub topic: String,
    /// 同一进程内单调递增，用于客户端检测丢帧。
    pub seq: u64,
    /// 归属会话，可选。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// 归属回合，可选。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    /// 业务负载，原样透传。
    pub payload: Value,
}

/// 一帧 NDJSON 消息。
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// 客户端调用。
    Request(Request),
    /// 调用成功结果。
    Response {
        /// 对应的请求 id。
        id: u64,
        /// 方法返回值。
        result: Value,
    },
    /// 调用失败结果。
    Error {
        /// 对应的请求 id。
        id: u64,
        /// 错误体。
        error: RpcError,
    },
    /// 服务端推送。
    Event(EventFrame),
}

impl Message {
    /// 序列化成 JSON 值（NDJSON 的一行）。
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

/// 事件通知使用的方法名。
pub const EVENT_METHOD: &str = "event";

/// 把一帧消息编码成单行 JSON。
///
/// 序列化结果不会包含裸换行（JSON 字符串里的换行会被转义），因此可以直接
/// 按行写入 stdout / 管道。
pub fn encode(msg: &Message) -> String {
    let line = serde_json::to_string(&msg.to_value()).expect("message always serializes");
    debug_assert!(!line.contains('\n'), "encoded frame must be a single line");
    line
}

/// 从一行 JSON 解码出一帧消息。
///
/// 解析失败映射为 [`codes::PARSE_ERROR`]，形状不合法映射为
/// [`codes::INVALID_REQUEST`]。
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
