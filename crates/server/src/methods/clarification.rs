use agent_api::state::AppState;
use agent_core::clarify::ClarificationOutcome;
use agent_protocol::jsonrpc::RpcError;
use agent_protocol::params::{RespondClarificationParams, SessionIdParams};
use serde_json::Value;

use super::params::{internal, invalid_params, parse, serialization_failure};

pub async fn list_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: SessionIdParams = parse(params)?;
    let pending = agent_api::clarification::list_pending(&state.clarification, &params.session_id);
    serde_json::to_value(pending).map_err(|error| serialization_failure(&error))
}

pub async fn get_pending(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: SessionIdParams = parse(params)?;
    let pending = agent_api::clarification::get_pending(state, &params.session_id)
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
    let params: RespondClarificationParams = parse(params)?;
    let outcome = serde_json::from_value::<ClarificationOutcome>(params.outcome)
        .map_err(|_| invalid_params("outcome"))?;
    agent_api::clarification::respond(&state.clarification, params.id, outcome)
        .map_err(internal)?;
    Ok(Value::Null)
}
