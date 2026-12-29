use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Config error: {0}")]
    Config(#[from] config::ConfigError),

    #[error("Provider error: {0}")]
    Provider(String),

    #[error("Rig error: {0}")]
    RigError(String),

    #[error("Tool error: {0}")]
    Tool(String),

    #[error("Approval denied: {0}")]
    ApprovalDenied(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Skill error: {0}")]
    Skill(String),

    #[error("Skill validation error: {0}")]
    SkillValidation(String),

    #[error("Execution error: {0}")]
    Execution(String),

    #[error("Orchestrator error: {0}")]
    Orchestrator(String),

    #[error("Worker error: {0}")]
    Worker(String),

    #[error("Critic error: {0}")]
    Critic(String),

    #[error("Workspace error: {0}")]
    Workspace(String),

    #[error("Model not configured: {0}")]
    ModelNotConfigured(String),

    #[error("MCP error: {0}")]
    Mcp(String),

    #[error("Turn limit reached: {0}")]
    TurnLimitReached(String),

    #[error("{0}")]
    Busy(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::ser::Serializer,
    {
        serializer.serialize_str(self.to_string().as_str())
    }
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn is_retryable(&self) -> bool {
        match self {
            AppError::Http(e) => {
                if e.is_timeout() || e.is_connect() || e.is_request() {
                    return true;
                }
                if let Some(status) = e.status() {
                    return status.as_u16() >= 500;
                }
                true
            }
            AppError::Io(_) => true,
            AppError::Provider(_) => false,
            AppError::RigError(_) => false,
            AppError::Database(_) => false,
            AppError::Serialization(_) => false,
            AppError::Config(_) => false,
            AppError::NotFound(_) => false,
            AppError::InvalidInput(_) => false,
            AppError::Tool(_) => false,
            AppError::ApprovalDenied(_) => false,
            AppError::Skill(_) => false,
            AppError::SkillValidation(_) => false,
            AppError::Execution(_) => false,
            AppError::Orchestrator(_) => false,
            AppError::Worker(_) => false,
            AppError::Critic(_) => false,
            AppError::Workspace(_) => false,
            AppError::ModelNotConfigured(_) => false,
            AppError::Mcp(_) => false,
            AppError::TurnLimitReached(_) => false,
            AppError::Busy(_) => false,
        }
    }

    pub fn code(&self) -> i64 {
        match self {
            AppError::Busy(_) => 1001,
            AppError::NotFound(_) => 1003,
            AppError::Workspace(_) => 1004,
            AppError::ModelNotConfigured(_) => 1005,
            AppError::InvalidInput(_) => -32602,
            _ => -32603,
        }
    }
}
