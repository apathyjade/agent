use agent_api::state::AppState;
use agent_core::clarify::ClarificationOutcome;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, invalid_params, required_str, serialization_failure};

pub async fn list_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let pending = agent_api::clarification::list_pending(&state.clarification, &session_id);
    serde_json::to_value(pending).map_err(|error| serialization_failure(&error))
}

pub async fn get_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let pending = agent_api::clarification::get_pending(state, &session_id)
        .await
        .map_err(internal)?;
    match pending {
        Some(pending) => {
            serde_json::to_value(pending).map_err(|error| serialization_failure(&error))
        }
        None => Ok(Value::Null),
    }
}

pub async fn respond(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let outcome = params
        .get("outcome")
        .cloned()
        .ok_or_else(|| invalid_params("outcome"))
        .and_then(|value| {
            serde_json::from_value::<ClarificationOutcome>(value)
                .map_err(|_| invalid_params("outcome"))
        })?;
    agent_api::clarification::respond(&state.clarification, id, outcome).map_err(internal)?;
    Ok(Value::Null)
}
