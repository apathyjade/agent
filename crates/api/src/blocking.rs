use std::sync::Arc;

use agent_core::db::repository::Database;
use agent_core::error::{AppError, Result};
use tokio::sync::Mutex;

pub async fn run_db<T, F>(db: &Arc<Mutex<Database>>, work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&Database) -> Result<T> + Send + 'static,
{
    let guard = db.clone().lock_owned().await;
    tokio::task::spawn_blocking(move || work(&guard))
        .await
        .map_err(join_error)?
}

pub async fn run_blocking<T, F>(work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(join_error)?
}

fn join_error(error: tokio::task::JoinError) -> AppError {
    AppError::Execution(format!("blocking task failed: {error}"))
}
