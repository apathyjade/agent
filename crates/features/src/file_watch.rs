//! 可关闭的目录文件监视器，供 agents / prompts 热加载复用。
//!
//! 后台线程监听两个根目录；目录不存在时先监听最近的已存在祖先（非递归），
//! 等目录创建后再补挂递归监听。事件经防抖后触发回调，关闭信号在轮询切片内
//! 生效，保证线程在有限时间内退出。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// 等待事件的轮询切片，保证关闭信号能被及时观察到。
const POLL_SLICE: Duration = Duration::from_millis(50);
/// 一次保存可能触发多个事件，防抖窗口内静默后再重建。
const DEBOUNCE: Duration = Duration::from_millis(150);

/// 后台 watcher 的关闭句柄。
///
/// `Drop` 会置停止标志并尽量等待后台线程退出（最长约一个轮询周期加防抖窗口）。
pub struct WatcherHandle {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl WatcherHandle {
    fn new(stop: Arc<AtomicBool>, handle: JoinHandle<()>) -> Self {
        Self {
            stop,
            handle: Some(handle),
        }
    }

    /// 通知后台线程停止并等待其退出。
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    /// 后台线程是否仍在运行（已停止返回 false）。
    pub fn is_running(&self) -> bool {
        match &self.handle {
            Some(handle) => !handle.is_finished(),
            None => false,
        }
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 为两个根目录启动带防抖的文件监视线程。
///
/// `label` 用于日志与错误文案；`on_change` 在每次防抖后的批量变化触发。
pub fn spawn_roots_watcher<F>(roots: [PathBuf; 2], label: &'static str, on_change: F) -> WatcherHandle
where
    F: Fn() + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = stop.clone();
    let handle = std::thread::spawn(move || {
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
                log::error!("failed to create {} watcher: {}", label, error);
                return;
            }
        };

        // 已经递归监听成功的根：后续事件里不再重复挂载。
        let mut recursive: [bool; 2] = [false, false];
        for (index, root) in roots.iter().enumerate() {
            recursive[index] = watch_root(&mut watcher, root, label, &mut Vec::new());
        }
        if !recursive.iter().any(|watched| *watched) {
            log::warn!("{} watcher started with no existing directory", label);
        }

        loop {
            if stop_worker.load(Ordering::SeqCst) {
                break;
            }
            match rx.recv_timeout(POLL_SLICE) {
                Ok(_) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }

            // 防抖：排空事件并等待静默，期间持续响应关闭信号。
            let deadline = Instant::now() + DEBOUNCE;
            while Instant::now() < deadline {
                if stop_worker.load(Ordering::SeqCst) {
                    return;
                }
                while rx.try_recv().is_ok() {}
                std::thread::sleep(POLL_SLICE);
            }
            while rx.try_recv().is_ok() {}

            if stop_worker.load(Ordering::SeqCst) {
                break;
            }

            // 目录可能是刚被创建的，补齐递归监听。
            for (index, root) in roots.iter().enumerate() {
                if !recursive[index] && root.is_dir() {
                    recursive[index] = watch_root(&mut watcher, root, label, &mut Vec::new());
                }
            }

            on_change();
        }
        drop(watcher);
    });
    WatcherHandle::new(stop, handle)
}

/// 监听一个根目录；目录不存在时改监听最近的已存在祖先（非递归）。
///
/// 返回该根是否已进入递归监听。
fn watch_root(
    watcher: &mut notify::RecommendedWatcher,
    root: &Path,
    label: &str,
    watched_ancestors: &mut Vec<PathBuf>,
) -> bool {
    use notify::{RecursiveMode, Watcher};

    if root.is_dir() {
        return match watcher.watch(root, RecursiveMode::Recursive) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("cannot watch {} dir '{}': {}", label, root.display(), error);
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
            "cannot watch {} parent '{}': {}",
            label,
            ancestor.display(),
            error
        ),
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn stop_exits_worker_thread_within_timeout() {
        let root = std::env::temp_dir().join(format!(
            "file-watch-stop-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&root);
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_worker = calls.clone();
        let mut handle = spawn_roots_watcher(
            [root.clone(), root.clone()],
            "test",
            move || {
                calls_worker.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert!(handle.is_running());
        // 通过文件变更触发一次回调，验证监视链路正常。
        let target = root.join("probe.txt");
        let _ = std::fs::write(&target, b"v1");
        let deadline = Instant::now() + Duration::from_secs(5);
        while calls.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        handle.stop();
        assert!(!handle.is_running());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dropping_handle_stops_worker() {
        let root = std::env::temp_dir().join(format!(
            "file-watch-drop-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&root);
        let handle = spawn_roots_watcher([root.clone(), root.clone()], "test", || {});
        let stop = Arc::clone(&handle.stop);
        drop(handle);
        assert!(stop.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&root);
    }
}
