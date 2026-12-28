use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{internal, optional_str, required_str, serialization_failure};

pub async fn get_models(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let models = agent_api::model::get_models(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(models).map_err(|error| serialization_failure(&error))
}

pub async fn set_default_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::model::set_default_model(
        state,
        optional_str(params, "provider")?.unwrap_or_default(),
        required_str(params, "id")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn get_default_model(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let model = agent_api::model::get_default_model(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(model).map_err(|error| serialization_failure(&error))
}
