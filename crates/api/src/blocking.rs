//! 把同步阻塞工作（SQLite IO、git2、文件清理）移出 Tokio worker 线程。
//!
//! 统一通过 `spawn_blocking` 执行：数据库连接用 `Arc<Mutex<Database>>` 的
//! `lock_owned()` 在 async 侧取得拥有所有权的守卫，再整体移进阻塞线程，
//! 避免在阻塞线程里再次 await 锁。

use std::sync::Arc;

use agent_core::db::repository::Database;
use agent_core::error::{AppError, Result};
use tokio::sync::Mutex;

/// 在阻塞线程池中持有数据库连接并执行闭包。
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

/// 在阻塞线程池中执行任意同步工作（常见是 git2 与文件系统清理）。
pub async fn run_blocking<T, F>(work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(join_error)?
}

/// 阻塞任务 panic 或被取消时转成统一错误。
fn join_error(error: tokio::task::JoinError) -> AppError {
    AppError::Execution(format!("blocking task failed: {error}"))
}
