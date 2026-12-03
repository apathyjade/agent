//! 服务端方法名常量。
//!
//! 客户端与 `agent-server` 都用这里的字符串，避免两侧各写一遍字面量后漂移。

/// 握手：交换协议版本与服务端能力。
pub const INITIALIZE: &str = "initialize";
/// 新建会话。
pub const SESSION_CREATE: &str = "session.create_session";
/// 列出会话。
pub const SESSION_LIST: &str = "session.list_sessions";
/// 发送消息并流式接收回合。
pub const SESSION_SEND: &str = "session.send_message_stream";
/// 取消正在进行的回合。
pub const SESSION_CANCEL: &str = "session.cancel";
