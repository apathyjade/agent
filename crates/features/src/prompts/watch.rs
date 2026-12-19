//! 提示词目录热加载：监听全局与项目的 `prompts/`，变化后重载并回调新快照。

use std::path::PathBuf;
use std::sync::Arc;

use agent_core::prompts::PromptCatalog;

use crate::file_watch::{spawn_roots_watcher, WatcherHandle};

/// 监听 `<global_root>/prompts` 与 `<project_root>/prompts`；回调收到新快照。
///
/// 返回的关闭句柄在 `Drop` 或调用 [`WatcherHandle::stop`] 时通知后台线程退出；
/// 事件先防抖再重载，避免编辑器一次保存触发多次重建；目录尚不存在时先监听
/// 最近的已存在祖先，等目录创建后再补挂递归监听。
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
