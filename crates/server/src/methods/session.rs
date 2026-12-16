//! `session.*` 方法。
//!
//! 参数校验集中在这里：缺失或类型不符统一返回 `-32602`；业务错误经
//! [`internal`] 映射，`Busy` 单独保留 `1001` 以便客户端区分「稍后重试」。

use agent_api::state::AppState;
use agent_core::error::AppError;
use agent_protocol::jsonrpc::{codes, RpcError};
use serde_json::Value;

/// 新建会话。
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

/// 列出会话。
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

/// 列出某个父会话的全部子会话（含运行状态）。
pub async fn list_children(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let children = agent_api::session::list_child_sessions(
        state,
        required_str(params, "session_id")?,
    )
    .await
    .map_err(internal)?;

    serde_json::to_value(children).map_err(|error| serialization_failure(&error))
}

/// 发送消息并流式接收回合。
///
/// 事件通过 `EventSink` 主动推送；本方法的返回值是回合结束时的最终文本，
/// 与桌面端 `invoke("send_message_stream")` 的语义一致。
pub async fn send_message_stream(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let text = agent_api::session::send_message_stream(
        state,
        required_str(params, "session_id")?,
        required_str(params, "content")?,
        optional_bool(params, "tools_enabled")?,
        optional_str(params, "active_persona_id")?,
        optional_str(params, "plan_id")?,
        optional_str(params, "turn_id")?,
    )
    .await
    .map_err(internal)?;

    Ok(Value::String(text))
}

/// 读取单个会话；不存在返回 `null`。
pub async fn get_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session = agent_api::session::get_session(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(session).map_err(|error| serialization_failure(&error))
}

/// 删除会话。
pub async fn delete_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let force = optional_bool(params, "force")?.unwrap_or(false);
    agent_api::session::delete_session(state, required_str(params, "id")?, force)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 归档会话；返回合并结果。
pub async fn archive_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let id = required_str(params, "id")?;
    let commit_message = optional_str(params, "commit_message")?;
    // 归档实现内部跨 await 持有 git2 Repository，返回的 future 不是 Send；
    // 在独立线程的单线程运行时上执行，避免连接任务的 Send 约束报错。
    let outcome = std::thread::scope(|scope| {
        scope
            .spawn(move || -> Result<agent_api::session::ArchiveOutcome, RpcError> {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| {
                        RpcError::new(
                            codes::INTERNAL,
                            format!("failed to build archive runtime: {error}"),
                        )
                    })?;
                runtime
                    .block_on(agent_api::session::archive_session(state, id, commit_message))
                    .map_err(internal)
            })
            .join()
            .map_err(|_| RpcError::new(codes::INTERNAL, "archive worker panicked".to_string()))?
    })?;
    serde_json::to_value(outcome).map_err(|error| serialization_failure(&error))
}

/// 查询会话 worktree 的 Git 状态。
pub async fn session_git_status(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let status = agent_api::project::session_git_status(state, &session_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(status).map_err(|error| serialization_failure(&error))
}

/// 删除会话前的风险预检。
pub async fn session_delete_preflight(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let session_id = required_str(params, "session_id")?;
    let risk = agent_api::session::session_delete_risk(state, &session_id)
        .await
        .map_err(internal)?;
    serde_json::to_value(risk).map_err(|error| serialization_failure(&error))
}

/// 取消归档。
pub async fn unarchive_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::session::unarchive_session(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 修改会话标题。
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

/// 修改会话模型。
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

/// 修改会话附加配置。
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

/// 修改会话任务模式（auto / todo / dag）。
pub async fn update_session_task_mode(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    agent_api::session::update_session_task_mode(
        state,
        required_str(params, "id")?,
        required_str(params, "mode")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取会话当前任务状态；没有记录返回 `null`。
pub async fn get_session_task_state(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let task = agent_api::session::get_session_task_state(
        state,
        required_str(params, "session_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(task).map_err(|error| serialization_failure(&error))
}

/// 清空会话消息。
pub async fn clear_session(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::session::clear_session(state, required_str(params, "session_id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 同步发送消息并等待完整回合。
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

/// 读取会话消息。
pub async fn get_messages(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let messages = agent_api::session::get_messages(state, required_str(params, "session_id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(messages).map_err(|error| serialization_failure(&error))
}

/// 读取上一次请求上下文；不存在返回 `null`。
pub async fn get_request_context(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let context =
        agent_api::session::get_request_context(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(context).map_err(|error| serialization_failure(&error))
}

/// 列出会话历史回合。
pub async fn get_session_turn_logs(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let logs =
        agent_api::session::get_session_turn_logs(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(logs).map_err(|error| serialization_failure(&error))
}

/// 读取单个回合日志；不存在返回 `null`。
pub async fn get_session_turn_log(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let log = agent_api::session::get_session_turn_log(state, required_str(params, "turn_id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(log).map_err(|error| serialization_failure(&error))
}

/// 列出某回合的全部 LLM 调用摘要。
pub async fn get_session_llm_traces(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let traces =
        agent_api::session::get_session_llm_traces(state, required_str(params, "turn_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(traces).map_err(|error| serialization_failure(&error))
}

/// 读取单次 LLM 调用的完整原文；不存在返回 `null`。
pub async fn get_session_llm_trace(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let trace = agent_api::session::get_session_llm_trace(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(trace).map_err(|error| serialization_failure(&error))
}

/// 取必需字符串参数。
fn required_str(params: &Value, key: &str) -> Result<String, RpcError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid_params(key))
}

/// 取可选字符串参数；缺省与 `null` 都视为未提供。
fn optional_str(params: &Value, key: &str) -> Result<Option<String>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid_params(key)),
    }
}

/// 取可选布尔参数；缺省与 `null` 都视为未提供。
fn optional_bool(params: &Value, key: &str) -> Result<Option<bool>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(invalid_params(key)),
    }
}

/// 构造参数错误。
fn invalid_params(key: &str) -> RpcError {
    RpcError::new(
        codes::INVALID_PARAMS,
        format!("invalid or missing parameter `{key}`"),
    )
}

/// 业务错误 → 协议错误：忙额外保留 `1001`，其余一律内部错误。
fn internal(error: AppError) -> RpcError {
    let code = match error {
        AppError::Busy(_) => codes::BUSY,
        _ => codes::INTERNAL,
    };
    RpcError::new(code, error.to_string())
}

/// 结果序列化失败只可能是内部缺陷。
fn serialization_failure(error: &serde_json::Error) -> RpcError {
    RpcError::new(
        codes::INTERNAL,
        format!("failed to serialize response: {error}"),
    )
}
