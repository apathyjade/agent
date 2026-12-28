use agent_api::state::AppState;
use agent_core::error::AppError;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde_json::Value;

pub async fn create_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session = agent_api::session::create_session(
        state,
        required_str(params, "title")?,
        required_str(params, "model_id")?,
        optional_str(params, "provider")?.unwrap_or_default(),
        optional_str(params, "system_prompt")?,
        optional_str(params, "persona_id")?,
        Some(required_str(params, "project_id")?),
    )
    .await
    .map_err(internal)?;

    serde_json::to_value(session).map_err(|error| serialization_failure(&error))
}

pub async fn list_sessions(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let sessions = agent_api::session::list_sessions(
        state,
        optional_bool(params, "include_archived")?,
        optional_str(params, "project_id")?,
    )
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
    let text = agent_api::session::send_message_stream(
        state,
        required_str(params, "session_id")?,
        required_str(params, "content")?,
        optional_bool(params, "tools_enabled")?,
        optional_str(params, "active_persona_id")?,
        optional_str(params, "turn_id")?,
    )
    .await
    .map_err(internal)?;

    Ok(Value::String(text))
}

pub async fn get_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session = agent_api::session::get_session(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(session).map_err(|error| serialization_failure(&error))
}

pub async fn delete_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let force = optional_bool(params, "force")?.unwrap_or(false);
    agent_api::session::delete_session(state, required_str(params, "id")?, force)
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
    agent_api::session::update_session_config(
        state,
        required_str(params, "id")?,
        required_str(params, "config")?,
    )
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
    let id = match optional_str(params, "id")? {
        Some(id) => id,
        None => required_str(params, "session_id")?,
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
    let messages = agent_api::session::get_messages(state, required_str(params, "session_id")?)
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

fn required_str(params: &Value, key: &str) -> Result<String, RpcError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid_params(key))
}

fn optional_str(params: &Value, key: &str) -> Result<Option<String>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid_params(key)),
    }
}

fn optional_bool(params: &Value, key: &str) -> Result<Option<bool>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(invalid_params(key)),
    }
}

fn invalid_params(key: &str) -> RpcError {
    RpcError::new(
        codes::INVALID_PARAMS,
        format!("invalid or missing parameter `{key}`"),
    )
}

fn internal(error: AppError) -> RpcError {
    let code = match error {
        AppError::Busy(_) => codes::BUSY,
        _ => codes::INTERNAL,
    };
    RpcError::new(code, error.to_string())
}

fn serialization_failure(error: &serde_json::Error) -> RpcError {
    RpcError::new(
        codes::INTERNAL,
        format!("failed to serialize response: {error}"),
    )
}
