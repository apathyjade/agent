use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use agent_core::db::models::Message;
use agent_core::error::{AppError, Result};
use agent_engine::tools::subagent::{SubagentRequest, SubagentRunner, SubagentSpawn};
use async_trait::async_trait;

use crate::state::AppState;

const DELIVERY_ATTEMPTS: usize = 600;

const MAX_TRACKED_TASKS: usize = 512;

#[derive(Debug, Clone)]
struct TaskSlot {
    session_id: String,
    parent_session_id: String,
    agent_id: String,
}

#[derive(Debug, Clone)]
pub struct CancelledTask {
    pub session_id: String,
    pub parent_session_id: String,
    pub agent_id: String,
}

#[derive(Default)]
pub struct BackgroundRuns {
    state: OnceLock<Weak<AppState>>,
    tasks: Mutex<HashMap<String, TaskSlot>>,
    handles: Mutex<HashMap<String, tokio::task::JoinHandle<()>>>,
    counter: AtomicU64,
}

impl BackgroundRuns {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn attach(&self, state: &Arc<AppState>) {
        let _ = self.state.set(Arc::downgrade(state));
    }

    pub fn cancel_all(&self) {
        if let Ok(mut handles) = self.handles.lock() {
            for (_, handle) in handles.drain() {
                handle.abort();
            }
        }
    }

    pub fn is_running(&self, session_id: &str) -> bool {
        let task_ids: Vec<String> = self
            .tasks
            .lock()
            .ok()
            .map(|tasks| {
                tasks
                    .iter()
                    .filter(|(_, slot)| slot.session_id == session_id)
                    .map(|(task_id, _)| task_id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if task_ids.is_empty() {
            return false;
        }
        self.handles
            .lock()
            .ok()
            .map(|handles| task_ids.iter().any(|id| handles.contains_key(id)))
            .unwrap_or(false)
    }

    pub fn cancel_session(&self, session_id: &str) -> Option<CancelledTask> {
        let (task_id, slot) = self.tasks.lock().ok().and_then(|tasks| {
            tasks
                .iter()
                .find(|(_, slot)| slot.session_id == session_id)
                .map(|(task_id, slot)| (task_id.clone(), slot.clone()))
        })?;
        let handle = self
            .handles
            .lock()
            .ok()
            .and_then(|mut handles| handles.remove(&task_id));
        let handle = handle?;
        handle.abort();
        log::info!("subagent task '{}' cancelled", task_id);
        Some(CancelledTask {
            session_id: slot.session_id,
            parent_session_id: slot.parent_session_id,
            agent_id: slot.agent_id,
        })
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
            agent_engine::agents_catalog::agent_def::AgentMode::Primary
        ) {
            return Err(AppError::Execution(format!(
                "agent '{}' is primary-only and cannot be started as a subagent",
                request.agent_id
            )));
        }

        let brief_json = request
            .brief
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| AppError::Execution(format!("invalid subagent brief: {error}")))?;

        let existing = request.task_id.as_deref().and_then(|task_id| {
            self.tasks.lock().ok().and_then(|tasks| {
                tasks
                    .get(task_id)
                    .map(|slot| (task_id.to_string(), slot.session_id.clone()))
            })
        });

        let (task_id, child_id) = match existing {
            Some(pair) => {
                if let Some(brief) = brief_json.as_deref() {
                    let db = state.db.lock().await;
                    db.update_subagent_brief(&pair.1, Some(brief))?;
                    log::info!("subagent brief replaced for session '{}'", pair.1);
                }
                pair
            }
            None => {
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
                        &format!(
                            "{} · {}",
                            request.agent_id,
                            request.prompt.chars().take(24).collect::<String>()
                        ),
                        &model_id,
                        &provider,
                        brief_json.as_deref(),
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
                            parent_session_id: request.parent_session_id.clone(),
                            agent_id: request.agent_id.clone(),
                        },
                    );
                    prune_tasks(&mut tasks);
                }
                (task_id, child.id)
            }
        };

        let spawn = SubagentSpawn {
            task_id: task_id.clone(),
            session_id: child_id.clone(),
        };
        let child_id_for_report = child_id.clone();

        let state_for_task = state.clone();
        let parent_id = request.parent_session_id.clone();
        let agent_id = request.agent_id.clone();
        let prompt = request.prompt.clone();
        let task_id_for_cleanup = task_id.clone();
        let handle = tokio::spawn(async move {
            let outcome = crate::session::send_message_stream(
                &state_for_task,
                child_id,
                prompt,
                Some(true),
                None,
                None,
            )
            .await;

            let report = match outcome {
                Ok(text) => format!("[{agent_id}] {text}"),
                Err(error) => format!("[{agent_id}] 失败：{error}"),
            };
            deliver_report(&state_for_task, &parent_id, &child_id_for_report, &report).await;

            if let Ok(mut handles) = state_for_task.background.handles.lock() {
                handles.remove(&task_id_for_cleanup);
            }
        });

        if let Ok(mut handles) = self.handles.lock() {
            handles.insert(task_id, handle);
        }

        Ok(spawn)
    }
}

fn prune_tasks(tasks: &mut HashMap<String, TaskSlot>) {
    if tasks.len() <= MAX_TRACKED_TASKS {
        return;
    }
    let mut keys: Vec<String> = tasks.keys().cloned().collect();
    keys.sort();
    for key in keys.into_iter().take(tasks.len() - MAX_TRACKED_TASKS) {
        tasks.remove(&key);
    }
}

pub async fn cancel_task(state: &AppState, session_id: &str) -> bool {
    let Some(cancelled) = state.background.cancel_session(session_id) else {
        return false;
    };
    let report = format!("[{}] 已取消", cancelled.agent_id);
    deliver_now(
        state,
        &cancelled.parent_session_id,
        &cancelled.session_id,
        &report,
    )
    .await;
    true
}

async fn deliver_report(
    state: &AppState,
    parent_session_id: &str,
    child_session_id: &str,
    report: &str,
) {
    for _ in 0..DELIVERY_ATTEMPTS {
        if state
            .turn_logs
            .turn_for_session(parent_session_id)
            .is_none()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    deliver_now(state, parent_session_id, child_session_id, report).await;
}

async fn deliver_now(
    state: &AppState,
    parent_session_id: &str,
    child_session_id: &str,
    report: &str,
) {
    let message = Message {
        id: uuid::Uuid::new_v4().to_string(),
        session_id: parent_session_id.to_string(),
        role: "assistant".to_string(),
        content: report.to_string(),
        tool_calls: None,
        tool_call_id: Some(child_session_id.to_string()),
        tool_name: Some("subagent_report".to_string()),
        tokens: None,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    {
        let db = state.db.lock().await;
        if let Err(error) = db.insert_message(&message) {
            log::warn!("failed to persist subagent report: {}", error);
        }
    }

    let payload = serde_json::json!({
        "session_id": parent_session_id,
        "child_session_id": child_session_id,
        "content": report,
    });
    state
        .events
        .emit("subagent_report", Some(parent_session_id), None, payload);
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
        AppState::new_shared(Arc::new(RecordingSink::default()), paths)
            .expect("AppState should build")
    }

    async fn git_project_id(state: &AppState, repo_dir: &std::path::Path) -> String {
        std::fs::create_dir_all(repo_dir).expect("repo dir");
        let run = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(repo_dir)
                .args(args)
                .output()
                .expect("run git");
            assert!(
                output.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&output.stderr)
            );
        };
        run(&["init", "-b", "main"]);
        run(&["config", "user.name", "Test"]);
        run(&["config", "user.email", "test@example.com"]);
        std::fs::write(repo_dir.join("README.md"), "init\n").expect("write readme");
        run(&["add", "-A"]);
        run(&["commit", "-m", "init"]);
        crate::project::create_project(
            state,
            "test-project".to_string(),
            repo_dir.to_string_lossy().into_owned(),
        )
        .await
        .expect("project")
        .id
    }

    fn request(agent: &str) -> SubagentRequest {
        SubagentRequest {
            parent_session_id: "parent-1".to_string(),
            agent_id: agent.to_string(),
            prompt: "do the task".to_string(),
            task_id: None,
            brief: None,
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
        state.background.tasks.lock().unwrap().insert(
            "task-existing".to_string(),
            TaskSlot {
                session_id: "child-7".to_string(),
                parent_session_id: "parent-1".to_string(),
                agent_id: "explorer".to_string(),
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

    #[test]
    fn cancel_unknown_session_returns_false() {
        let runs = BackgroundRuns::new();
        assert!(runs.cancel_session("ghost").is_none());
    }

    #[tokio::test]
    async fn cancel_session_aborts_a_running_task() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(async move {
            let _ = rx.await;
        });
        state.background.tasks.lock().unwrap().insert(
            "task-live".to_string(),
            TaskSlot {
                session_id: "child-live".to_string(),
                parent_session_id: "parent-1".to_string(),
                agent_id: "explorer".to_string(),
            },
        );
        state
            .background
            .handles
            .lock()
            .unwrap()
            .insert("task-live".to_string(), handle);

        assert!(state.background.cancel_session("child-live").is_some());
        assert!(
            !state
                .background
                .handles
                .lock()
                .unwrap()
                .contains_key("task-live"),
            "取消后句柄必须移出任务表"
        );
        assert!(state.background.cancel_session("child-live").is_none());
        drop(tx);
    }

    #[tokio::test]
    async fn cancelling_a_task_reports_to_the_parent_session() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let project_id = git_project_id(&state, &dir.path().join("repo")).await;
        let parent = crate::session::create_session(
            &state,
            "父会话".to_string(),
            "model-a".to_string(),
            "provider-a".to_string(),
            None,
            None,
            Some(project_id),
            None,
        )
        .await
        .expect("create parent session");
        let child = {
            let db = state.db.lock().await;
            db.create_subagent_session(
                &parent.id,
                "explorer",
                "子会话",
                "model-a",
                "provider-a",
                None,
            )
            .expect("create child session")
        };
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(async move {
            let _ = rx.await;
        });
        state.background.tasks.lock().unwrap().insert(
            "task-cancel".to_string(),
            TaskSlot {
                session_id: child.id.clone(),
                parent_session_id: parent.id.clone(),
                agent_id: "explorer".to_string(),
            },
        );
        state
            .background
            .handles
            .lock()
            .unwrap()
            .insert("task-cancel".to_string(), handle);

        assert!(cancel_task(&state, &child.id).await);

        let messages = {
            let db = state.db.lock().await;
            db.get_messages(&parent.id).unwrap_or_default()
        };
        let report = messages
            .iter()
            .find(|message| message.content.contains("[explorer] 已取消"))
            .expect("取消后父会话必须收到回报");
        assert_eq!(report.tool_name.as_deref(), Some("subagent_report"));
        assert_eq!(report.tool_call_id.as_deref(), Some(child.id.as_str()));
        drop(tx);
    }

    #[tokio::test]
    async fn resuming_a_task_runs_the_prompt_in_the_existing_child_session() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let project_id = git_project_id(&state, &dir.path().join("repo")).await;
        let parent = crate::session::create_session(
            &state,
            "父会话".to_string(),
            "model-a".to_string(),
            "provider-a".to_string(),
            None,
            None,
            Some(project_id),
            None,
        )
        .await
        .expect("create parent session");
        let child = {
            let db = state.db.lock().await;
            db.create_subagent_session(
                &parent.id,
                "explorer",
                "子会话",
                "model-a",
                "provider-a",
                None,
            )
            .expect("create child session")
        };
        state.background.tasks.lock().unwrap().insert(
            "task-resume".to_string(),
            TaskSlot {
                session_id: child.id.clone(),
                parent_session_id: parent.id.clone(),
                agent_id: "explorer".to_string(),
            },
        );

        let spawn = state
            .background
            .run(SubagentRequest {
                parent_session_id: parent.id.clone(),
                task_id: Some("task-resume".to_string()),
                ..request("explorer")
            })
            .await
            .expect("resume task");
        assert_eq!(spawn.session_id, child.id, "续跑必须复用原子会话");

        let mut executed = false;
        for _ in 0..100 {
            let messages = {
                let db = state.db.lock().await;
                db.get_messages(&child.id).unwrap_or_default()
            };
            if messages
                .iter()
                .any(|message| message.role == "user" && message.content.contains("do the task"))
            {
                executed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        state.background.cancel_all();
        assert!(executed, "续跑必须把提示词送进原子会话");
    }
}
