//! agent 目录热加载：监听全局与项目目录，变化后重解析并回调新目录。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agent_engine::workers::agent_def::AgentCatalog;

use super::discovery::load_catalog;

/// 监听两个目录；回调收到原子替换用目录。
///
/// 返回的后台线程在进程存活期间运行；事件经防抖后再解析，避免编辑器
/// 一次保存触发多次重建。
pub fn spawn_watcher(
    project_root: PathBuf,
    global_root: PathBuf,
    sink: Arc<dyn Fn(Arc<AgentCatalog>) + Send + Sync>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use notify::{Config, RecommendedWatcher, RecursiveMode, Watcher};

        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = match RecommendedWatcher::new(
            move |res| {
                let _ = tx.send(res);
            },
            Config::default(),
        ) {
            Ok(watcher) => watcher,
            Err(error) => {
                log::error!("failed to create agent watcher: {}", error);
                return;
            }
        };

        let mut watched = false;
        for root in [&global_root, &project_root] {
            if root.is_dir() {
                match watcher.watch(root, RecursiveMode::Recursive) {
                    Ok(()) => watched = true,
                    Err(error) => {
                        log::warn!("cannot watch agents dir '{}': {}", root.display(), error)
                    }
                }
            }
        }
        if !watched {
            log::warn!("agent watcher started with no existing directory");
        }

        // 持续消费事件；每次批量变化后防抖并重建目录。
        while rx.recv().is_ok() {
            while rx.try_recv().is_ok() {}
            std::thread::sleep(Duration::from_millis(150));
            while rx.try_recv().is_ok() {}
            sink(Arc::new(load_catalog(&project_root, &global_root)));
        }
    })
}
