use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use agent_protocol::params::{
    CancelSessionParams, CreateSessionParams, DeleteSessionParams, IdParams, ListSessionsParams,
    SendMessageStreamParams, SessionIdParams,
};
use serde_json::Value;

use super::params::{
    internal, invalid_params, optional_bool, optional_str, parse, required_str,
    serialization_failure,
};

pub async fn create_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: CreateSessionParams = parse(params)?;
    let session = agent_api::session::create_session(
        state,
        params.title,
        params.model_id,
        params.provider.unwrap_or_default(),
        params.system_prompt,
        params.persona_id,
        Some(params.project_id),
        params.anchor_branch,
    )
    .await
    .map_err(internal)?;

    serde_json::to_value(session).map_err(|error| serialization_failure(&error))
}

pub async fn list_sessions(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: ListSessionsParams = parse(params)?;
    let sessions =
        agent_api::session::list_sessions(state, params.include_archived, params.project_id)
            .await
            .map_err(internal)?;

    serde_json::to_value(sessions).map_err(|error| serialization_failure(&error))
}

pub async fn list_children(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let children =
        agent_api::session::list_child_sessions(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;

    serde_json::to_value(children).map_err(|error| serialization_failure(&error))
}

pub async fn send_message_stream(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: SendMessageStreamParams = parse(params)?;
    let text = agent_api::session::send_message_stream(
        state,
        params.session_id,
        params.content,
        params.tools_enabled,
        params.active_persona_id,
        params.turn_id,
    )
    .await
    .map_err(internal)?;

    Ok(Value::String(text))
}

pub async fn get_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: IdParams = parse(params)?;
    let session = agent_api::session::get_session(state, params.id)
        .await
        .map_err(internal)?;
    serde_json::to_value(session).map_err(|error| serialization_failure(&error))
}

pub async fn delete_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: DeleteSessionParams = parse(params)?;
    let force = params.force.unwrap_or(false);
    agent_api::session::delete_session(state, params.id, force)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn archive_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let commit_message = optional_str(params, "commit_message")?;
    let outcome = agent_api::session::archive_session(state, id, commit_message)
        .await
        .map_err(internal)?;
    serde_json::to_value(outcome).map_err(|error| serialization_failure(&error))
}

pub async fn unarchive_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::session::unarchive_session(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn list_archived_sessions(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let sessions = agent_api::session::list_archived_sessions(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(sessions).map_err(|error| serialization_failure(&error))
}

pub async fn session_git_status(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let status = agent_api::project::session_git_status(state, &session_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(status).map_err(|error| serialization_failure(&error))
}

pub async fn session_delete_preflight(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let risk = agent_api::session::session_delete_risk(state, &session_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(risk).map_err(|error| serialization_failure(&error))
}

pub async fn update_session_title(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::session::update_session_title(
        state,
        required_str(params, "id")?,
        required_str(params, "title")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn update_session_model(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::session::update_session_model(
        state,
        required_str(params, "id")?,
        optional_str(params, "provider")?.unwrap_or_default(),
        required_str(params, "model_id")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn update_session_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let config_value = params.get("config").cloned().unwrap_or(Value::Null);
    let config: agent_core::db::models::SessionConfig =
        serde_json::from_value(config_value).map_err(|_| invalid_params("config"))?;
    agent_api::session::update_session_config(state, required_str(params, "id")?, config)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn update_session_task_mode(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::session::update_session_task_mode(
        state,
        required_str(params, "id")?,
        required_str(params, "mode")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn get_session_task_state(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let task =
        agent_api::session::get_session_task_state(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(task).map_err(|error| serialization_failure(&error))
}

pub async fn clear_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::session::clear_session(state, required_str(params, "session_id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn cancel_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: CancelSessionParams = parse(params)?;
    let id = match params.id.or(params.session_id) {
        Some(id) => id,
        None => return Err(invalid_params("id")),
    };
    agent_api::session::cancel_session(state, &id)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

pub async fn send_message(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let message = agent_api::session::send_message(
        state,
        required_str(params, "session_id")?,
        required_str(params, "content")?,
        optional_bool(params, "tools_enabled")?,
        optional_str(params, "active_persona_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(message).map_err(|error| serialization_failure(&error))
}

pub async fn get_messages(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let params: SessionIdParams = parse(params)?;
    let messages = agent_api::session::get_messages(state, params.session_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(messages).map_err(|error| serialization_failure(&error))
}

pub async fn get_request_context(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let context =
        agent_api::session::get_request_context(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(context).map_err(|error| serialization_failure(&error))
}

pub async fn get_session_turn_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let logs =
        agent_api::session::get_session_turn_logs(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(logs).map_err(|error| serialization_failure(&error))
}

pub async fn get_session_turn_log(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let log = agent_api::session::get_session_turn_log(state, required_str(params, "turn_id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(log).map_err(|error| serialization_failure(&error))
}

pub async fn get_session_llm_traces(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let traces =
        agent_api::session::get_session_llm_traces(state, required_str(params, "turn_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(traces).map_err(|error| serialization_failure(&error))
}

pub async fn get_session_llm_trace(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let trace = agent_api::session::get_session_llm_trace(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(trace).map_err(|error| serialization_failure(&error))
}
