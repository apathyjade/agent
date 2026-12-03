//! `orchestrate.*` 方法。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, required_str, serialization_failure};

/// 用编排器处理一条目标。
pub async fn orchestrate_message(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let result = agent_api::orchestrate::orchestrate_message(
        state,
        required_str(params, "goal")?,
        required_str(params, "session_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(result).map_err(|error| serialization_failure(&error))
}
