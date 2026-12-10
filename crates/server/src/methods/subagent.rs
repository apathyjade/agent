//! `subagent.*` 方法：后台子代理任务管理。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::{json, Value};

use super::params::required_str;

/// 按子会取消尚在跑的 subagent 任务。
///
/// 返回 `cancelled: false` 表示该会话当前没有在跑的任务（已结束或从未开始），
/// 不是错误。
pub async fn cancel(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let cancelled = agent_api::subagent_runner::cancel_task(state, &session_id).await;
    Ok(json!({ "cancelled": cancelled }))
}
