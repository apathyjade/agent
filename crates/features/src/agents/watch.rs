use std::path::PathBuf;
use std::sync::Arc;

use agent_engine::agents_catalog::agent_def::AgentCatalog;

use super::discovery::load_catalog;
use crate::file_watch::{spawn_roots_watcher, WatcherHandle};

pub fn spawn_watcher(
    project_root: PathBuf,
    global_root: PathBuf,
    sink: Arc<dyn Fn(Arc<AgentCatalog>) + Send + Sync>,
) -> WatcherHandle {
    spawn_roots_watcher(
        [global_root.clone(), project_root.clone()],
        "agent",
        move || {
            sink(Arc::new(load_catalog(&project_root, &global_root)));
        },
    )
}
