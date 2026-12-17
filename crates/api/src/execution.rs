//! 计划执行状态查询。
//!
//! 旧的计划执行器与计划详情查询已随意图计划链移除，本模块只保留会话执行
//! 状态的只读查询，供历史数据展示兼容。

use agent_core::error::Result;

use crate::state::AppState;

/// 读取会话持久化的执行状态 JSON（`{"type":"idle"}` 等）；会话不存在时返回 `Ok(None)`。
pub async fn get_execution_status(state: &AppState, session_id: String) -> Result<Option<String>> {
    let db = state.db.lock().await;
    let sess = db.get_session(&session_id)?;
    Ok(sess.map(|s| s.execution_status))
}
