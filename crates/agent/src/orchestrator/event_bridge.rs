//! 把编排事件从内部通道转发为对外事件，供前端消费。
//!
//! 事件名属于前端契约，改动必须同步修改 `crates/desktop/frontend`。

use std::sync::Arc;

use serde_json::json;
use tokio::sync::mpsc;

use crate::orchestrator::agent::{OrchestrationEvent, OrchestrationPhase};
use agent_core::events::{emit_serde, EventSink};
use agent_core::ipc::StreamChunk;

/// 启动一个后台任务，把通道里的编排事件转发成对外事件。
///
/// 事件映射：
/// - PhaseChanged → `orchestrator_phase`
/// - Thinking { content } → `stream_chunk`（复用已有的流式事件）
/// - TaskStarted / TaskCompleted / TaskFailed → `orchestrator_task_*`
/// - CritiqueReceived → `orchestrator_critique`
/// - SynthesizedOutput → `orchestrator_done`
pub fn spawn_event_bridge(events: Arc<dyn EventSink>, mut rx: mpsc::Receiver<OrchestrationEvent>) {
    tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            let sink = events.as_ref();
            match event {
                OrchestrationEvent::PhaseChanged(phase) => {
                    let phase_str = match phase {
                        OrchestrationPhase::Idle => "idle",
                        OrchestrationPhase::Analyzing => "analyzing",
                        OrchestrationPhase::Planning => "planning",
                        OrchestrationPhase::Executing => "executing",
                        OrchestrationPhase::Verifying => "verifying",
                        OrchestrationPhase::Reflecting => "reflecting",
                        OrchestrationPhase::Synthesizing => "synthesizing",
                        OrchestrationPhase::Done => "done",
                    };
                    emit_serde(sink, "orchestrator_phase", None, None, &phase_str);
                }
                OrchestrationEvent::Thinking { content } => {
                    emit_serde(
                        sink,
                        "stream_chunk",
                        None,
                        None,
                        &StreamChunk {
                            content,
                            done: false,
                            tool_calls: None,
                            phase: Some("thinking".to_string()),
                        },
                    );
                }
                OrchestrationEvent::TaskStarted {
                    task_id,
                    label,
                    worker,
                } => {
                    emit_serde(
                        sink,
                        "orchestrator_task_start",
                        None,
                        None,
                        &json!({
                            "task_id": task_id,
                            "label": label,
                            "worker": format!("{:?}", worker),
                        }),
                    );
                }
                OrchestrationEvent::TaskCompleted {
                    task_id,
                    label,
                    result_summary,
                    duration_ms,
                } => {
                    emit_serde(
                        sink,
                        "orchestrator_task_complete",
                        None,
                        None,
                        &json!({
                            "task_id": task_id,
                            "label": label,
                            "summary": result_summary,
                            "duration_ms": duration_ms,
                        }),
                    );
                }
                OrchestrationEvent::TaskFailed {
                    task_id,
                    label,
                    error,
                } => {
                    emit_serde(
                        sink,
                        "orchestrator_task_fail",
                        None,
                        None,
                        &json!({
                            "task_id": task_id,
                            "label": label,
                            "error": error,
                        }),
                    );
                }
                OrchestrationEvent::CritiqueReceived {
                    task_id,
                    decision,
                    issues,
                } => {
                    emit_serde(
                        sink,
                        "orchestrator_critique",
                        None,
                        None,
                        &json!({
                            "task_id": task_id,
                            "decision": format!("{:?}", decision),
                            "issues": issues,
                        }),
                    );
                }
                OrchestrationEvent::SynthesizedOutput(output) => {
                    emit_serde(sink, "orchestrator_done", None, None, &output);
                }
            }
        }
    });
}
