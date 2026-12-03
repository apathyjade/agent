//! 方法分派。
//!
//! 每个协议方法最终落到 [`agent_api`] 的同一份实现上；本层只负责解包参数、
//! 把错误翻译成 JSON-RPC 错误码、以及决定是否需要写回响应。
//!
//! 分派结果用 [`Outcome`] 表达：响应与「本连接需要补发的事件」分开，调用方
//! 先写响应再写补发帧，客户端因此可以先完成握手再消费事件。

use std::sync::Arc;

use agent_api::state::AppState;
use agent_protocol::initialize::{InitializeParams, InitializeResult};
use agent_protocol::jsonrpc::{codes, EventFrame, Message, Request, RpcError};
use agent_protocol::methods;

use crate::methods::session as session_methods;
use crate::sink::ProtocolEventSink;

/// 一次分派的产物。
#[derive(Default)]
pub struct Outcome {
    /// 需要回给请求方的响应；非请求消息为 `None`。
    pub response: Option<Message>,
    /// 握手时按 `since_seq` 补发的历史事件帧，按序号升序。
    pub replay: Vec<EventFrame>,
}

/// 服务端实例：持有装配根与事件泵。
pub struct Server {
    state: Arc<AppState>,
    sink: Arc<ProtocolEventSink>,
}

impl Server {
    /// 绑定装配根与事件泵。
    pub fn new(state: Arc<AppState>, sink: Arc<ProtocolEventSink>) -> Self {
        Self { state, sink }
    }

    /// 装配根只读视图，供方法实现使用。
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// 事件泵，供需要写入历史的组件使用。
    pub fn sink(&self) -> &Arc<ProtocolEventSink> {
        &self.sink
    }

    /// 处理一帧消息。
    ///
    /// 只有请求需要响应；客户端发来的响应/事件一律忽略。
    pub async fn handle(&self, msg: Message) -> Outcome {
        match msg {
            Message::Request(request) => self.dispatch(request).await,
            Message::Response { .. } | Message::Error { .. } | Message::Event(_) => {
                Outcome::default()
            }
        }
    }

    async fn dispatch(&self, request: Request) -> Outcome {
        let id = request.id;
        let mut replay = Vec::new();
        let result = match request.method.as_str() {
            methods::INITIALIZE => self.initialize(&request.params, &mut replay),
            methods::SESSION_CREATE => {
                session_methods::create_session(&self.state, &request.params).await
            }
            methods::SESSION_LIST => {
                session_methods::list_sessions(&self.state, &request.params).await
            }
            methods::SESSION_SEND => {
                session_methods::send_message_stream(&self.state, &request.params).await
            }
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method `{other}`"),
            )),
        };

        let response = match result {
            Ok(result) => Message::Response { id, result },
            Err(error) => Message::Error { id, error },
        };
        Outcome {
            response: Some(response),
            replay,
        }
    }

    /// 握手：报告协议版本、是否有回合在进行、事件流末尾序号，并按需补发。
    fn initialize(
        &self,
        params: &serde_json::Value,
        replay: &mut Vec<EventFrame>,
    ) -> Result<serde_json::Value, RpcError> {
        let params: InitializeParams = if params.is_null() {
            InitializeParams::default()
        } else {
            serde_json::from_value(params.clone()).map_err(|error| {
                RpcError::new(
                    codes::INVALID_PARAMS,
                    format!("invalid initialize params: {error}"),
                )
            })?
        };

        let result = InitializeResult {
            protocol_version: agent_protocol::PROTOCOL_VERSION,
            server_version: env!("CARGO_PKG_VERSION").to_string(),
            busy: self.state.turn_logs.has_active_turns(),
            last_seq: self.sink.last_seq(),
        };
        if let Some(since) = params.since_seq {
            *replay = self.sink.since(since);
        }

        serde_json::to_value(result)
            .map_err(|error| RpcError::new(codes::INTERNAL, format!("encode result: {error}")))
    }
}
