//! agent 目录热加载：监听全局与项目目录，变化后重解析并回调新目录。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agent_engine::agents_catalog::agent_def::AgentCatalog;

use super::discovery::load_catalog;

/// 监听两个目录；回调收到原子替换用目录。
///
/// 返回的后台线程在进程存活期间运行；事件经防抖后再解析，避免编辑器
/// 一次保存触发多次重建。
///
/// 目录可能启动时还不存在，因此先监听最近的已存在祖先（非递归），
/// 等目录被创建后再补挂递归监听——否则用户新建 `agents/` 必须重启才生效。
pub fn spawn_watcher(
    project_root: PathBuf,
    global_root: PathBuf,
    sink: Arc<dyn Fn(Arc<AgentCatalog>) + Send + Sync>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use notify::{Config, RecommendedWatcher, Watcher};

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

        let roots = [global_root.clone(), project_root.clone()];
        // 已经递归监听成功的根：后续事件里不再重复挂载。
        let mut recursive: [bool; 2] = [false, false];
        for (index, root) in roots.iter().enumerate() {
            recursive[index] = watch_root(&mut watcher, root, &mut Vec::new());
        }
        if !recursive.iter().any(|watched| *watched) {
            log::warn!("agent watcher started with no existing directory");
        }

        // 持续消费事件；每次批量变化后防抖并重建目录。
        while rx.recv().is_ok() {
            while rx.try_recv().is_ok() {}
            std::thread::sleep(Duration::from_millis(150));
            while rx.try_recv().is_ok() {}

            // 目录可能是刚被创建的，补齐递归监听。
            for (index, root) in roots.iter().enumerate() {
                if !recursive[index] && root.is_dir() {
                    recursive[index] = watch_root(&mut watcher, root, &mut Vec::new());
                }
            }

            sink(Arc::new(load_catalog(&project_root, &global_root)));
        }
    })
}

/// 监听一个根目录；目录不存在时改监听最近的已存在祖先（非递归）。
///
/// 返回该根是否已进入递归监听。
fn watch_root(
    watcher: &mut notify::RecommendedWatcher,
    root: &Path,
    watched_ancestors: &mut Vec<PathBuf>,
) -> bool {
    use notify::{RecursiveMode, Watcher};

    if root.is_dir() {
        return match watcher.watch(root, RecursiveMode::Recursive) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("cannot watch agents dir '{}': {}", root.display(), error);
                false
            }
        };
    }

    // 目录还没建：监听最近的已存在祖先的非递归变动，等待创建事件。
    let Some(ancestor) = root.ancestors().skip(1).find(|path| path.is_dir()) else {
        return false;
    };
    if watched_ancestors.iter().any(|seen| seen == ancestor) {
        return false;
    }
    match watcher.watch(ancestor, RecursiveMode::NonRecursive) {
        Ok(()) => watched_ancestors.push(ancestor.to_path_buf()),
        Err(error) => log::warn!(
            "cannot watch agents parent '{}': {}",
            ancestor.display(),
            error
        ),
    }
    false
}
