//! agent 目录热加载：监听全局与项目目录，变化后重解析并回调新目录。

use std::path::PathBuf;
use std::sync::Arc;

use agent_engine::agents_catalog::agent_def::AgentCatalog;

use super::discovery::load_catalog;
use crate::file_watch::{spawn_roots_watcher, WatcherHandle};

/// 监听两个目录；回调收到原子替换用目录。
///
/// 返回的关闭句柄在 `Drop` 或调用 [`WatcherHandle::stop`] 时通知后台线程退出；
/// 事件经防抖后再解析，避免编辑器一次保存触发多次重建。
///
/// 目录可能启动时还不存在，因此先监听最近的已存在祖先（非递归），
/// 等目录被创建后再补挂递归监听——否则用户新建 `agents/` 必须重启才生效。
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
