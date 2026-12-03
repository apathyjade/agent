//! 方法分派。
//!
//! 每个协议方法最终落到 [`agent_api`] 的同一份实现上；本层只负责解包参数、
//! 把错误翻译成 JSON-RPC 错误码、以及决定是否需要写回响应。

use std::sync::Arc;

use agent_api::state::AppState;
use agent_protocol::jsonrpc::{codes, Message, Request, RpcError};
use agent_protocol::methods;

use crate::methods::session as session_methods;
use crate::sink::LineWriter;

/// 服务端实例：持有装配根与协议出口。
pub struct Server {
    state: Arc<AppState>,
    out: Arc<dyn LineWriter>,
}

impl Server {
    /// 绑定装配根与出口。
    pub fn new(state: Arc<AppState>, out: Arc<dyn LineWriter>) -> Self {
        Self { state, out }
    }

    /// 装配根只读视图，供方法实现使用。
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// 协议出口，供主动推送使用。
    pub fn out(&self) -> &Arc<dyn LineWriter> {
        &self.out
    }

    /// 处理一帧消息。
    ///
    /// 只有请求需要响应；客户端发来的响应/事件一律忽略（返回 `None`）。
    pub async fn handle(&self, msg: Message) -> Option<Message> {
        match msg {
            Message::Request(request) => Some(self.dispatch(request).await),
            Message::Response { .. } | Message::Error { .. } | Message::Event(_) => None,
        }
    }

    async fn dispatch(&self, request: Request) -> Message {
        let id = request.id;
        let result = match request.method.as_str() {
            methods::INITIALIZE => Ok(serde_json::json!({
                "protocol_version": agent_protocol::PROTOCOL_VERSION,
                "server_version": env!("CARGO_PKG_VERSION"),
            })),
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

        match result {
            Ok(result) => Message::Response { id, result },
            Err(error) => Message::Error { id, error },
        }
    }
}
