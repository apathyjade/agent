use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, oneshot};

use agent_client::daemon::{ensure_daemon, handshake, DaemonLaunch, EventCursor};
use agent_client::{Client, ClientError};
use agent_core::clarify::ClarificationOutcome;
use agent_core::paths::Paths;
use agent_protocol::events::{CLARIFICATION_REQUEST, TOOL_APPROVAL_REQUEST};
use agent_protocol::initialize::default_pipe_name;
use agent_protocol::jsonrpc::{codes, EventFrame};
use agent_protocol::methods;
use agent_protocol::params::{
    CancelSessionParams, CreateProjectParams, CreateSessionParams, ProjectIdParams,
    RespondClarificationParams, RespondToolApprovalParams, SendMessageStreamParams,
    SessionIdParams,
};

const EVENT_BUFFER: usize = 1024;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("rpc error {code}: {message}")]
    Rpc { code: i64, message: String },
    #[error("transport error: {0}")]
    Transport(String),
    #[error("connection closed")]
    Closed,
    #[error("decode error: {0}")]
    Decode(String),
    #[error("model not configured: {0}")]
    ModelNotConfigured(String),
    #[error("workspace not ready: {0}")]
    WorkspaceNotReady(String),
}

impl EngineError {
    pub fn code(&self) -> Option<i64> {
        match self {
            EngineError::Rpc { code, .. } => Some(*code),
            EngineError::ModelNotConfigured(_) => Some(codes::MODEL_NOT_CONFIGURED),
            EngineError::WorkspaceNotReady(_) => Some(codes::WORKSPACE_NOT_READY),
            EngineError::Transport(_) | EngineError::Closed | EngineError::Decode(_) => None,
        }
    }
}

impl From<ClientError> for EngineError {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Rpc(rpc) => EngineError::Rpc {
                code: rpc.code,
                message: rpc.message,
            },
            ClientError::Closed => EngineError::Closed,
            other => EngineError::Transport(other.to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EngineOptions {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub resource_dir: PathBuf,
    pub binary: Option<PathBuf>,
    pub endpoint: Option<String>,
    pub client_name: String,
    pub client_version: String,
}

impl Default for EngineOptions {
    fn default() -> Self {
        let paths = Paths::defaults();
        Self {
            data_dir: paths.data_dir,
            config_dir: paths.config_dir,
            resource_dir: paths.resource_dir,
            binary: None,
            endpoint: None,
            client_name: "agent-sdk".to_string(),
            client_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

impl EngineOptions {
    pub fn with_paths(mut self, paths: &Paths) -> Self {
        self.data_dir = paths.data_dir.clone();
        self.config_dir = paths.config_dir.clone();
        self.resource_dir = paths.resource_dir.clone();
        self
    }

    pub fn with_binary(mut self, binary: PathBuf) -> Self {
        self.binary = Some(binary);
        self
    }

    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn with_client_name(mut self, name: impl Into<String>) -> Self {
        self.client_name = name.into();
        self
    }

    pub fn with_client_version(mut self, version: impl Into<String>) -> Self {
        self.client_version = version.into();
        self
    }

    fn launch(&self) -> DaemonLaunch {
        let mut launch = DaemonLaunch::from_paths(
            self.data_dir.clone(),
            self.config_dir.clone(),
            self.resource_dir.clone(),
        );
        if let Some(binary) = &self.binary {
            launch = launch.with_binary(binary.clone());
        }
        if let Some(endpoint) = &self.endpoint {
            launch = launch.with_endpoint(endpoint.clone());
        }
        launch
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ModelRef {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub project_id: String,
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct CreateSessionOptions {
    pub title: Option<String>,
    pub model_id: Option<String>,
    pub provider: Option<String>,
    pub system_prompt: Option<String>,
    pub persona_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Session {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub worktree_path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitStatus {
    #[serde(default)]
    initialized: bool,
    #[serde(default)]
    head: Option<String>,
}

#[derive(Clone)]
struct ReconnectPlan {
    options: EngineOptions,
    spawn: bool,
}

struct EngineInner {
    client: Mutex<Arc<Client>>,
    plan: Option<ReconnectPlan>,
    client_version: String,
    cursor: Arc<Mutex<EventCursor>>,
    events: broadcast::Sender<EventFrame>,
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<EngineInner>,
}

impl Engine {
    pub fn from_client(client: Arc<Client>, client_version: impl Into<String>) -> Self {
        Self::build(client, client_version.into(), None)
    }

    fn build(client: Arc<Client>, client_version: String, plan: Option<ReconnectPlan>) -> Self {
        let initial = client.last_seq();
        let cursor = Arc::new(Mutex::new(EventCursor::new(initial)));
        let (events, _) = broadcast::channel(EVENT_BUFFER);
        let inner = Arc::new(EngineInner {
            client: Mutex::new(client.clone()),
            plan,
            client_version,
            cursor: cursor.clone(),
            events: events.clone(),
        });
        spawn_pump(&client, cursor, events);
        Self { inner }
    }

    pub async fn connect(options: EngineOptions) -> Result<Self, EngineError> {
        let endpoint = options.endpoint.clone().unwrap_or_else(default_pipe_name);
        let client = Arc::new(Client::connect_pipe(&endpoint).await?);
        let result = handshake(&client, &options.client_version, None)
            .await
            .map_err(EngineError::Transport)?;
        ensure_compatible(&result)?;
        log::info!(
            "{} {} connected to agent-server {} (pid {})",
            options.client_name,
            options.client_version,
            result.server_version,
            result.pid
        );
        let version = options.client_version.clone();
        Ok(Self::build(
            client,
            version,
            Some(ReconnectPlan {
                options,
                spawn: false,
            }),
        ))
    }

    pub async fn connect_or_spawn(options: EngineOptions) -> Result<Self, EngineError> {
        let launch = options.launch();
        let client = ensure_daemon(&launch, &options.client_version)
            .await
            .map_err(EngineError::Transport)?;
        log::info!(
            "{} {} ensured agent-server",
            options.client_name,
            options.client_version
        );
        let version = options.client_version.clone();
        Ok(Self::build(
            client,
            version,
            Some(ReconnectPlan {
                options,
                spawn: true,
            }),
        ))
    }

    fn client(&self) -> Arc<Client> {
        match self.inner.client.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn last_seq(&self) -> u64 {
        self.inner
            .cursor
            .lock()
            .map(|cursor| cursor.last_seq())
            .unwrap_or(0)
    }

    pub fn subscribe_session(&self, session_id: impl Into<String>) -> SessionSubscription {
        SessionSubscription {
            session_id: session_id.into(),
            rx: self.inner.events.subscribe(),
        }
    }

    pub async fn reconnect(
        &self,
    ) -> Result<agent_protocol::initialize::InitializeResult, EngineError> {
        let since = self.last_seq();
        let current = self.client();
        let failure = match handshake(&current, &self.inner.client_version, Some(since)).await {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        let Some(plan) = self.inner.plan.clone() else {
            return Err(EngineError::Transport(failure));
        };
        let replacement = if plan.spawn {
            let launch = plan.options.launch();
            ensure_daemon(&launch, &plan.options.client_version)
                .await
                .map_err(EngineError::Transport)?
        } else {
            let endpoint = plan
                .options
                .endpoint
                .clone()
                .unwrap_or_else(default_pipe_name);
            Arc::new(
                Client::connect_pipe(&endpoint)
                    .await
                    .map_err(|error| EngineError::Transport(error.to_string()))?,
            )
        };
        match self.inner.client.lock() {
            Ok(mut guard) => *guard = replacement.clone(),
            Err(poisoned) => *poisoned.into_inner() = replacement.clone(),
        }
        spawn_pump(
            &replacement,
            self.inner.cursor.clone(),
            self.inner.events.clone(),
        );
        handshake(&replacement, &self.inner.client_version, Some(since))
            .await
            .map_err(EngineError::Transport)
    }

    pub async fn request_value(&self, method: &str, params: Value) -> Result<Value, EngineError> {
        Ok(self.client().request(method, params).await?)
    }

    pub async fn default_model(&self) -> Result<Option<ModelRef>, EngineError> {
        let value = self
            .request_value(methods::MODEL_GET_DEFAULT, json!({}))
            .await?;
        decode(value, "default model")
    }

    pub async fn list_models(&self) -> Result<Vec<Value>, EngineError> {
        let value = self.request_value(methods::MODEL_LIST, json!({})).await?;
        decode(value, "models")
    }

    pub async fn open_workspace(
        &self,
        path: impl AsRef<Path>,
        init_git: bool,
    ) -> Result<Workspace, EngineError> {
        let raw = path.as_ref().to_path_buf();
        let canonical = std::fs::canonicalize(&raw).unwrap_or(raw);
        let canonical_string = canonical.to_string_lossy().into_owned();
        let projects_value = self.request_value(methods::PROJECT_LIST, json!({})).await?;
        let projects: Vec<Project> = decode(projects_value, "projects")?;
        let existing = projects
            .into_iter()
            .find(|project| same_path(&project.path, &canonical_string));
        let project = match existing {
            Some(project) => project,
            None => {
                let name = canonical
                    .file_name()
                    .and_then(|name| name.to_str())
                    .filter(|name| !name.is_empty())
                    .unwrap_or("workspace")
                    .to_string();
                let params = CreateProjectParams {
                    name,
                    path: canonical_string.clone(),
                };
                let value = self
                    .request_value(
                        methods::PROJECT_CREATE,
                        serde_json::to_value(params).map_err(encode_error)?,
                    )
                    .await?;
                decode(value, "project")?
            }
        };

        let project_params = serde_json::to_value(ProjectIdParams {
            project_id: project.id.clone(),
        })
        .map_err(encode_error)?;
        if init_git {
            self.request_value(methods::PROJECT_GIT_INIT, project_params)
                .await?;
        } else {
            let value = self
                .request_value(methods::PROJECT_GIT_STATUS, project_params)
                .await?;
            let status: GitStatus = decode(value, "git status")?;
            if !status.initialized || status.head.is_none() {
                return Err(EngineError::WorkspaceNotReady(
                    "workspace is not a git repository with commits".to_string(),
                ));
            }
        }

        Ok(Workspace {
            project_id: project.id,
            name: project.name,
            path: canonical,
        })
    }

    pub async fn create_session(
        &self,
        workspace: &Workspace,
        options: CreateSessionOptions,
    ) -> Result<Session, EngineError> {
        let (model_id, provider) = match options.model_id {
            Some(model_id) => (model_id, options.provider.unwrap_or_default()),
            None => {
                let model = self.default_model().await?.ok_or_else(|| {
                    EngineError::ModelNotConfigured("no default model configured".to_string())
                })?;
                if model.model_id.is_empty() || model.provider.is_empty() {
                    return Err(EngineError::ModelNotConfigured(
                        "default model is missing provider or model_id".to_string(),
                    ));
                }
                (model.model_id, model.provider)
            }
        };

        let params = CreateSessionParams {
            title: options.title.unwrap_or_else(|| "New Session".to_string()),
            model_id,
            provider: Some(provider),
            system_prompt: options.system_prompt,
            persona_id: options.persona_id,
            project_id: workspace.project_id.clone(),
            anchor_branch: None,
        };
        let value = self
            .request_value(
                methods::SESSION_CREATE,
                serde_json::to_value(params).map_err(encode_error)?,
            )
            .await?;
        decode(value, "session")
    }

    pub async fn send_message_stream(
        &self,
        session_id: impl Into<String>,
        content: impl Into<String>,
    ) -> Result<TurnHandle, EngineError> {
        let session_id = session_id.into();
        let events = self.subscribe_session(session_id.clone());
        let params = SendMessageStreamParams {
            session_id: session_id.clone(),
            content: content.into(),
            tools_enabled: None,
            active_persona_id: None,
            turn_id: None,
        };
        let params = serde_json::to_value(params).map_err(encode_error)?;
        let client = self.client();
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            let outcome = match client.request(methods::SESSION_SEND, params).await {
                Ok(value) => serde_json::from_value::<String>(value)
                    .map_err(|error| EngineError::Decode(error.to_string())),
                Err(error) => Err(EngineError::from(error)),
            };
            let _ = tx.send(outcome);
        });
        Ok(TurnHandle {
            engine: self.clone(),
            session_id,
            events,
            response: rx,
        })
    }

    pub async fn cancel_session(&self, session_id: &str) -> Result<(), EngineError> {
        let params = CancelSessionParams {
            id: None,
            session_id: Some(session_id.to_string()),
        };
        self.request_value(
            methods::SESSION_CANCEL,
            serde_json::to_value(params).map_err(encode_error)?,
        )
        .await?;
        Ok(())
    }

    pub async fn respond_tool_approval(
        &self,
        id: impl Into<String>,
        approved: bool,
    ) -> Result<(), EngineError> {
        let params = RespondToolApprovalParams {
            id: id.into(),
            approved,
        };
        self.request_value(
            methods::TOOL_RESPOND_APPROVAL,
            serde_json::to_value(params).map_err(encode_error)?,
        )
        .await?;
        Ok(())
    }

    pub async fn respond_clarification(
        &self,
        id: impl Into<String>,
        outcome: ClarificationOutcome,
    ) -> Result<(), EngineError> {
        let params = RespondClarificationParams {
            id: id.into(),
            outcome: serde_json::to_value(outcome).map_err(encode_error)?,
        };
        self.request_value(
            methods::CLARIFICATION_RESPOND,
            serde_json::to_value(params).map_err(encode_error)?,
        )
        .await?;
        Ok(())
    }

    pub async fn get_pending_clarifications(
        &self,
        session_id: &str,
    ) -> Result<Vec<agent_core::clarify::ClarificationRequestEvent>, EngineError> {
        let params = SessionIdParams {
            session_id: session_id.to_string(),
        };
        let value = self
            .request_value(
                methods::CLARIFICATION_LIST_PENDING,
                serde_json::to_value(params).map_err(encode_error)?,
            )
            .await?;
        decode(value, "pending clarifications")
    }
}

pub struct SessionSubscription {
    session_id: String,
    rx: broadcast::Receiver<EventFrame>,
}

impl SessionSubscription {
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub async fn recv(&mut self) -> Option<EventFrame> {
        loop {
            match self.rx.recv().await {
                Ok(frame) => {
                    if frame_matches_session(&frame, &self.session_id) {
                        return Some(frame);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    log::warn!("sdk session subscription lagged {skipped} events");
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}

pub struct TurnHandle {
    engine: Engine,
    session_id: String,
    events: SessionSubscription,
    response: oneshot::Receiver<Result<String, EngineError>>,
}

impl TurnHandle {
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub async fn next_event(&mut self) -> Option<EventFrame> {
        self.events.recv().await
    }

    pub async fn wait(self) -> Result<String, EngineError> {
        match self.response.await {
            Ok(outcome) => outcome,
            Err(_) => Err(EngineError::Closed),
        }
    }

    pub async fn cancel(&self) -> Result<(), EngineError> {
        self.engine.cancel_session(&self.session_id).await
    }

    pub async fn respond_approval(
        &self,
        id: impl Into<String>,
        approved: bool,
    ) -> Result<(), EngineError> {
        self.engine.respond_tool_approval(id, approved).await
    }

    pub async fn respond_clarification(
        &self,
        id: impl Into<String>,
        outcome: ClarificationOutcome,
    ) -> Result<(), EngineError> {
        self.engine.respond_clarification(id, outcome).await
    }
}

fn spawn_pump(
    client: &Arc<Client>,
    cursor: Arc<Mutex<EventCursor>>,
    events: broadcast::Sender<EventFrame>,
) {
    let mut rx = client.subscribe();
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(frame) => {
                    let accepted = cursor
                        .lock()
                        .map(|mut cursor| cursor.accept(frame.seq))
                        .unwrap_or(false);
                    if accepted {
                        let _ = events.send(frame);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    log::warn!("sdk event pump lagged {skipped} events");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

fn ensure_compatible(
    result: &agent_protocol::initialize::InitializeResult,
) -> Result<(), EngineError> {
    if result.is_compatible() {
        return Ok(());
    }
    Err(EngineError::Transport(format!(
        "daemon protocol v{} is incompatible with client v{}",
        result.protocol_version,
        agent_protocol::PROTOCOL_VERSION
    )))
}

fn frame_matches_session(frame: &EventFrame, session_id: &str) -> bool {
    if frame.session_id.as_deref() == Some(session_id) {
        return true;
    }
    frame.payload.get("session_id").and_then(Value::as_str) == Some(session_id)
}

fn same_path(left: &str, right: &str) -> bool {
    let left = std::fs::canonicalize(left)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| left.to_string());
    left == right
}

fn decode<T: for<'de> Deserialize<'de>>(value: Value, what: &str) -> Result<T, EngineError> {
    serde_json::from_value(value).map_err(|error| EngineError::Decode(format!("{what}: {error}")))
}

fn encode_error(error: serde_json::Error) -> EngineError {
    EngineError::Decode(error.to_string())
}

pub const APPROVAL_TOPIC: &str = TOOL_APPROVAL_REQUEST;

pub const CLARIFICATION_TOPIC: &str = CLARIFICATION_REQUEST;
