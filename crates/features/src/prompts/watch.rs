//! 提示词目录热加载：监听全局与项目的 `prompts/`，变化后重载并回调新快照。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agent_core::prompts::PromptCatalog;

/// 监听 `<global_root>/prompts` 与 `<project_root>/prompts`；回调收到新快照。
///
/// 返回的后台线程在进程存活期间运行。事件先防抖再重载，避免编辑器
/// 一次保存触发多次重建；目录尚不存在时先监听最近的已存在祖先，
/// 等目录创建后再补挂递归监听。
pub fn spawn_prompts_watcher(
    project_root: PathBuf,
    global_root: PathBuf,
    sink: Arc<dyn Fn(Arc<PromptCatalog>) + Send + Sync>,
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
                log::error!("failed to create prompt watcher: {}", error);
                return;
            }
        };

        let roots = [
            global_root.join("prompts"),
            project_root.join("prompts"),
        ];
        // 已经递归监听成功的根：后续事件里不再重复挂载。
        let mut recursive: [bool; 2] = [false, false];
        for (index, root) in roots.iter().enumerate() {
            recursive[index] = watch_root(&mut watcher, root, &mut Vec::new());
        }
        if !recursive.iter().any(|watched| *watched) {
            log::warn!("prompt watcher started with no existing prompts directory");
        }

        while rx.recv().is_ok() {
            while rx.try_recv().is_ok() {}
            std::thread::sleep(Duration::from_millis(150));
            while rx.try_recv().is_ok() {}

            for (index, root) in roots.iter().enumerate() {
                if !recursive[index] && root.is_dir() {
                    recursive[index] = watch_root(&mut watcher, root, &mut Vec::new());
                }
            }

            sink(Arc::new(PromptCatalog::load(
                Some(&global_root),
                Some(&project_root),
            )));
        }
    })
}

/// 监听一个 `prompts/` 目录；不存在时改监听最近的已存在祖先（非递归）。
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
                log::warn!("cannot watch prompts dir '{}': {}", root.display(), error);
                false
            }
        };
    }

    let Some(ancestor) = root.ancestors().skip(1).find(|path| path.is_dir()) else {
        return false;
    };
    if watched_ancestors.iter().any(|seen| seen == ancestor) {
        return false;
    }
    match watcher.watch(ancestor, RecursiveMode::NonRecursive) {
        Ok(()) => watched_ancestors.push(ancestor.to_path_buf()),
        Err(error) => log::warn!(
            "cannot watch prompts parent '{}': {}",
            ancestor.display(),
            error
        ),
    }
    false
}
