//! `intent.*` 方法。

use agent_api::intent::IntentInput;
use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::{
    internal, invalid_params, optional_bool, optional_str, optional_u32, required_bool,
    required_str, serialization_failure,
};

/// 反序列化指定 key 下的结构体参数。
fn struct_field<T: serde::de::DeserializeOwned>(params: &Value, key: &str) -> Result<T, RpcError> {
    params
        .get(key)
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| invalid_params(key))
}

/// 列出全部意图领域。
pub async fn list_intent_domains(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let domains = agent_api::intent::list_intent_domains(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(domains).map_err(|error| serialization_failure(&error))
}

/// 读取当前激活领域。
pub async fn get_active_intent_domain(
    state: &AppState,
    _params: &Value,
) -> Result<Value, RpcError> {
    let domain = agent_api::intent::get_active_intent_domain(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(domain).map_err(|error| serialization_failure(&error))
}

/// 新建意图领域。
pub async fn create_intent_domain(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let domain = agent_api::intent::create_intent_domain(
        state,
        required_str(params, "name")?,
        required_str(params, "description")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(domain).map_err(|error| serialization_failure(&error))
}

/// 更新意图领域。
pub async fn update_intent_domain(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let domain = agent_api::intent::update_intent_domain(
        state,
        required_str(params, "id")?,
        required_str(params, "name")?,
        required_str(params, "description")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(domain).map_err(|error| serialization_failure(&error))
}

/// 删除意图领域。
pub async fn delete_intent_domain(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::intent::delete_intent_domain(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 设置全局激活领域。
pub async fn set_active_intent_domain(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::intent::set_active_intent_domain(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 读取会话的领域绑定状态。
pub async fn get_session_intent_state(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let value =
        agent_api::intent::get_session_intent_state(state, required_str(params, "session_id")?)
            .await
            .map_err(internal)?;
    serde_json::to_value(value).map_err(|error| serialization_failure(&error))
}

/// 设置会话的领域绑定。
pub async fn set_session_intent_domain(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let value = agent_api::intent::set_session_intent_domain(
        state,
        required_str(params, "session_id")?,
        optional_str(params, "domain_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(value).map_err(|error| serialization_failure(&error))
}

/// 最近的意图路由轨迹。
pub async fn get_recent_route_traces(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let traces = agent_api::intent::get_recent_route_traces(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(traces).map_err(|error| serialization_failure(&error))
}

/// 收窄指标聚合。
pub async fn get_scope_metrics(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let metrics = agent_api::intent::get_scope_metrics(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(metrics).map_err(|error| serialization_failure(&error))
}

/// 资源使用反馈聚合。
pub async fn get_scope_usage(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let usage = agent_api::intent::get_scope_usage(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(usage).map_err(|error| serialization_failure(&error))
}

/// 列出领域下的意图。
pub async fn list_intents(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let intents = agent_api::intent::list_intents(state, required_str(params, "domain_id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(intents).map_err(|error| serialization_failure(&error))
}

/// 按 id 读取意图。
pub async fn get_intent(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let intent = agent_api::intent::get_intent(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(intent).map_err(|error| serialization_failure(&error))
}

/// 新建意图。
pub async fn create_intent(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let intent: IntentInput = struct_field(params, "intent")?;
    let created =
        agent_api::intent::create_intent(state, required_str(params, "domain_id")?, intent)
            .await
            .map_err(internal)?;
    serde_json::to_value(created).map_err(|error| serialization_failure(&error))
}

/// 更新意图。
pub async fn update_intent(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let intent: IntentInput = struct_field(params, "intent")?;
    let updated = agent_api::intent::update_intent(state, required_str(params, "id")?, intent)
        .await
        .map_err(internal)?;
    serde_json::to_value(updated).map_err(|error| serialization_failure(&error))
}

/// 删除意图。
pub async fn delete_intent(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::intent::delete_intent(state, required_str(params, "id")?)
        .await
        .map_err(internal)?;
    Ok(Value::Null)
}

/// 启用或禁用意图。
pub async fn set_intent_enabled(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    agent_api::intent::set_intent_enabled(
        state,
        required_str(params, "id")?,
        required_bool(params, "enabled")?,
    )
    .await
    .map_err(internal)?;
    Ok(Value::Null)
}

/// 导入意图领域。
pub async fn import_intent_domain(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let domain = agent_api::intent::import_intent_domain(
        state,
        required_str(params, "json")?,
        required_str(params, "name")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(domain).map_err(|error| serialization_failure(&error))
}

/// 导出意图领域。
pub async fn export_intent_domain(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let json = agent_api::intent::export_intent_domain(state, required_str(params, "domain_id")?)
        .await
        .map_err(internal)?;
    serde_json::to_value(json).map_err(|error| serialization_failure(&error))
}

/// 读取应用级路由配置。
pub async fn get_routing_config(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let config = agent_api::intent::get_routing_config(state)
        .await
        .map_err(internal)?;
    serde_json::to_value(config).map_err(|error| serialization_failure(&error))
}

/// 更新应用级路由配置，返回更新后的值。
pub async fn set_routing_config(state: &AppState, params: &Value) -> Result<Value, RpcError> {
    let route_timeout_ms = match params.get("route_timeout_ms") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_u64().ok_or_else(|| invalid_params("route_timeout_ms"))?),
    };
    let config = agent_api::intent::set_routing_config(
        state,
        optional_bool(params, "per_turn_routing")?,
        optional_bool(params, "orchestrate")?,
        optional_u32(params, "clarify_max_rounds")?,
        route_timeout_ms,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(config).map_err(|error| serialization_failure(&error))
}

/// 读取会话当前待答澄清；没有时返回 `null`。
pub async fn get_pending_clarification(
    state: &AppState,
    params: &Value,
) -> Result<Value, RpcError> {
    let pending = agent_api::intent::get_pending_clarification(
        state,
        required_str(params, "session_id")?,
    )
    .await
    .map_err(internal)?;
    serde_json::to_value(pending).map_err(|error| serialization_failure(&error))
}
