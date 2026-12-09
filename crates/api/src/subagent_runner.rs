//! 子代理后台运行：创建子会话、后台跑一个完整回合，并把结果回报父会话。
//!
//! `agent` 层只认识 [`SubagentRunner`] 抽象；真正的执行依赖整个 `AppState`，
//! 因此实现放在 `api`。`AppState` 与运行器之间用 `Weak` 反向引用，避免
//! 「状态持有运行器、运行器持有状态」的引用环。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use agent_core::db::models::Message;
use agent_core::error::{AppError, Result};
use agent_core::ipc::StreamChunk;
use agent_engine::tools::subagent::{SubagentRequest, SubagentRunner, SubagentSpawn};
use async_trait::async_trait;

use crate::state::AppState;

/// 父会话忙碌时，回报最多等待的轮次（每轮 200ms）。
const DELIVERY_ATTEMPTS: usize = 600;

/// 一个子任务的内存登记项。
#[derive(Debug, Clone)]
struct TaskSlot {
    session_id: String,
}

/// 子代理后台任务表。
#[derive(Default)]
pub struct BackgroundRuns {
    /// 装配完成后回填：运行器需要 `AppState` 才能跑完整回合。
    state: OnceLock<Weak<AppState>>,
    /// `task_id → 子会话登记`；同时充当续跑索引。
    tasks: Mutex<HashMap<String, TaskSlot>>,
    /// `task_id → 后台句柄`；退出时统一 abort。
    handles: Mutex<HashMap<String, tokio::task::JoinHandle<()>>>,
    counter: AtomicU64,
}

impl BackgroundRuns {
    /// 新建一个空的运行表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 回填宿主状态；重复调用只保留第一次。
    pub fn attach(&self, state: &Arc<AppState>) {
        let _ = self.state.set(Arc::downgrade(state));
    }

    /// 取消全部在跑的子任务；用于进程退出与测试收尾。
    pub fn cancel_all(&self) {
        if let Ok(mut handles) = self.handles.lock() {
            for (_, handle) in handles.drain() {
                handle.abort();
            }
        }
    }

    fn app(&self) -> Result<Arc<AppState>> {
        self.state
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| AppError::Execution("subagent runtime is not attached".to_string()))
    }
}

#[async_trait]
impl SubagentRunner for BackgroundRuns {
    async fn run(&self, request: SubagentRequest) -> Result<SubagentSpawn> {
        let state = self.app()?;

        // 未知 agent 或不允许的 mode 一律失败关闭，不创建子会话。
        let resolved = state
            .agents
            .read()
            .ok()
            .and_then(|catalog| {
                catalog
                    .get(&request.agent_id)
                    .map(|agent| (agent.def.mode, agent.def.model.clone()))
            })
            .ok_or_else(|| {
                AppError::Execution(format!("unknown subagent '{}'", request.agent_id))
            })?;
        if matches!(
            resolved.0,
            agent_engine::workers::agent_def::AgentMode::Primary
        ) {
            return Err(AppError::Execution(format!(
                "agent '{}' is primary-only and cannot be started as a subagent",
                request.agent_id
            )));
        }

        // 续跑：同一 task_id 复用原会话；否则新建。
        if let Some(task_id) = request.task_id.as_deref() {
            if let Ok(tasks) = self.tasks.lock() {
                if let Some(slot) = tasks.get(task_id) {
                    return Ok(SubagentSpawn {
                        task_id: task_id.to_string(),
                        session_id: slot.session_id.clone(),
                    });
                }
            }
        }

        let parent = state
            .db
            .lock()
            .await
            .get_session(&request.parent_session_id)?
            .ok_or_else(|| {
                AppError::Execution(format!(
                    "parent session '{}' not found",
                    request.parent_session_id
                ))
            })?;

        let (model_id, provider) = resolved
            .1
            .as_ref()
            .map(|spec| (spec.model.clone(), spec.provider.clone()))
            .unwrap_or((parent.model_id.clone(), parent.provider.clone()));

        let child = {
            let db = state.db.lock().await;
            db.create_subagent_session(
                &request.parent_session_id,
                &request.agent_id,
                &format!("{} · {}", request.agent_id, request.prompt.chars().take(24).collect::<String>()),
                &model_id,
                &provider,
            )?
        };

        let task_id = format!(
            "task-{}-{}",
            chrono::Utc::now().timestamp_millis(),
            self.counter.fetch_add(1, Ordering::SeqCst)
        );
        if let Ok(mut tasks) = self.tasks.lock() {
            tasks.insert(
                task_id.clone(),
                TaskSlot {
                    session_id: child.id.clone(),
                },
            );
        }

        let spawn = SubagentSpawn {
            task_id: task_id.clone(),
            session_id: child.id.clone(),
        };

        let state_for_task = state.clone();
        let parent_id = request.parent_session_id.clone();
        let child_id = child.id.clone();
        let agent_id = request.agent_id.clone();
        let prompt = request.prompt.clone();
        let handle = tokio::spawn(async move {
            let outcome = crate::session::send_message_stream(
                &state_for_task,
                child_id,
                prompt,
                Some(true),
                None,
                None,
                None,
            )
            .await;

            let report = match outcome {
                Ok(text) => format!("[{agent_id}] {text}"),
                Err(error) => format!("[{agent_id}] failed: {error}"),
            };
            deliver_report(&state_for_task, &parent_id, &report).await;
        });

        if let Ok(mut handles) = self.handles.lock() {
            handles.insert(task_id, handle);
        }

        Ok(spawn)
    }
}

/// 把子代理结果写进父会话并通知前端；父回合进行中时排队等待。
async fn deliver_report(state: &AppState, parent_session_id: &str, report: &str) {
    for _ in 0..DELIVERY_ATTEMPTS {
        if state.turn_logs.turn_for_session(parent_session_id).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let message = Message {
        id: uuid::Uuid::new_v4().to_string(),
        session_id: parent_session_id.to_string(),
        role: "assistant".to_string(),
        content: report.to_string(),
        tool_calls: None,
        tool_call_id: None,
        tool_name: None,
        tokens: None,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    {
        let db = state.db.lock().await;
        if let Err(error) = db.insert_message(&message) {
            log::warn!("failed to persist subagent report: {}", error);
        }
    }

    let chunk = StreamChunk {
        content: report.to_string(),
        done: false,
        tool_calls: None,
        phase: None,
    };
    if let Ok(payload) = serde_json::to_value(chunk) {
        state
            .events
            .emit("stream_chunk", Some(parent_session_id), None, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::events::RecordingSink;

    fn test_state(dir: &std::path::Path) -> Arc<AppState> {
        let paths = crate::state::Paths {
            data_dir: dir.join("data"),
            config_dir: dir.join("config"),
            resource_dir: dir.join("resource"),
        };
        AppState::new_shared(Arc::new(RecordingSink::default()), paths).expect("AppState should build")
    }

    fn request(agent: &str) -> SubagentRequest {
        SubagentRequest {
            parent_session_id: "parent-1".to_string(),
            agent_id: agent.to_string(),
            prompt: "do the task".to_string(),
            task_id: None,
        }
    }

    #[tokio::test]
    async fn fails_closed_when_not_attached() {
        let runs = BackgroundRuns::new();
        let error = runs
            .run(request("explorer"))
            .await
            .expect_err("unattached runner must fail");
        assert!(error.to_string().contains("not attached"), "{error}");
    }

    #[tokio::test]
    async fn unknown_agent_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let error = state
            .background
            .run(request("ghost"))
            .await
            .expect_err("unknown agent must fail");
        assert!(error.to_string().contains("unknown subagent"), "{error}");
    }

    #[tokio::test]
    async fn primary_agent_cannot_be_started_as_subagent() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        // 内置 planner 是 primary-only。
        let error = state
            .background
            .run(request("planner"))
            .await
            .expect_err("primary agent must fail");
        assert!(error.to_string().contains("primary-only"), "{error}");
    }

    #[tokio::test]
    async fn known_task_id_reuses_existing_child_session() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        // 直接登记一个已完成的任务，验证续跑不再新建子会话。
        state.background.tasks.lock().unwrap().insert(
            "task-existing".to_string(),
            TaskSlot {
                session_id: "child-7".to_string(),
            },
        );

        let spawn = state
            .background
            .run(SubagentRequest {
                task_id: Some("task-existing".to_string()),
                ..request("explorer")
            })
            .await
            .expect("reuse existing task");
        assert_eq!(spawn.task_id, "task-existing");
        assert_eq!(spawn.session_id, "child-7");
    }
}

