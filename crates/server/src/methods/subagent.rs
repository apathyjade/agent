use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::{json, Value};

use super::params::required_str;

pub async fn cancel(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let cancelled = agent_api::subagent_runner::cancel_task(state, &session_id).await;
    Ok(json!({ "cancelled": cancelled }))
}
