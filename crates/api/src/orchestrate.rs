//! 分层 agent 编排的纯 Rust 实现。
//!
//! 与 `send_message` 的 fast/deep 路径不同，这里直接把目标交给
//! `OrchestratorAgent`（planner + 多 worker + critic），走完整的编排流程。

use tokio::sync::mpsc;

use agent_core::error::Result;
use agent_core::ipc::StreamChunk;
use agent_engine::orchestrator::agent::OrchestrationEvent;
use agent_engine::orchestrator::event_bridge::spawn_event_bridge;

use crate::state::AppState;
use crate::ui::Ui;

/// 用自然语言目标驱动 `OrchestratorAgent`，返回最终文本。
///
/// 编排事件通过 `spawn_event_bridge` 转发给前端（`orchestrator_*` 系列），
/// 结束时额外 emit 一个 `done` 阶段的 `stream_chunk`，让聊天窗口走统一的
/// 收尾逻辑。`_session_id` 目前不参与编排，仅保留给调用方标识来源。
pub async fn orchestrate_message(
    state: &AppState,
    goal: String,
    _session_id: String,
) -> Result<String> {
    let ui = Ui::from_state(state);
    // 建立事件通道并桥接到前端。
    let (tx, rx) = mpsc::channel::<OrchestrationEvent>(64);
    spawn_event_bridge(state.events.clone(), rx);

    state.orchestrator.set_event_tx(tx);

    // 执行。
    let result = state
        .orchestrator
        .process_goal(&goal, &_session_id, None)
        .await?;

    // 发出结束事件。
    ui.emit("orchestrator_done", &result);
    ui.emit(
        "stream_chunk",
        StreamChunk {
            content: result.clone(),
            done: true,
            tool_calls: None,
            phase: Some("done".to_string()),
        },
    );

    Ok(result)
}
