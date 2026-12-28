use std::path::PathBuf;
use std::sync::Arc;

use agent_core::prompts::PromptCatalog;

use crate::file_watch::{spawn_roots_watcher, WatcherHandle};

pub fn spawn_prompts_watcher(
    project_root: PathBuf,
    global_root: PathBuf,
    sink: Arc<dyn Fn(Arc<PromptCatalog>) + Send + Sync>,
) -> WatcherHandle {
    spawn_roots_watcher(
        [global_root.join("prompts"), project_root.join("prompts")],
        "prompt",
        move || {
            sink(Arc::new(PromptCatalog::load(
                Some(&global_root),
                Some(&project_root),
            )));
        },
    )
}
