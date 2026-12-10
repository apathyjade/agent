//! `agents.*` 方法：agent 目录的只读查询。

use agent_api::state::AppState;
use agent_protocol::jsonrpc::RpcError;
use serde_json::Value;

use super::params::serialization_failure;

/// 列出当前生效的 agent 定义（内置 + 全局 + 项目）。
pub async fn list_agents(state: &AppState, _params: &Value) -> Result<Value, RpcError> {
    let agents = agent_api::agents::list_agents(state);
    serde_json::to_value(agents).map_err(|error| serialization_failure(&error))
}
