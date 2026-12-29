use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const POLL_SLICE: Duration = Duration::from_millis(50);
const DEBOUNCE: Duration = Duration::from_millis(150);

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

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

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

pub fn spawn_roots_watcher<F>(
    roots: [PathBuf; 2],
    label: &'static str,
    on_change: F,
) -> WatcherHandle
where
    F: Fn() + Send + 'static,
{
    spawn_paths_watcher(roots.to_vec(), label, move |_| on_change())
}

pub fn spawn_paths_watcher<F>(
    roots: Vec<PathBuf>,
    label: &'static str,
    on_change: F,
) -> WatcherHandle
where
    F: Fn(&[PathBuf]) + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = stop.clone();
    let handle = std::thread::spawn(move || {
        use notify::{Config, RecommendedWatcher, Watcher};

        let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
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

        let mut recursive = vec![false; roots.len()];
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
            let mut changed: Vec<PathBuf> = Vec::new();
            match rx.recv_timeout(POLL_SLICE) {
                Ok(Ok(event)) => changed.extend(event.paths),
                Ok(Err(error)) => {
                    log::warn!("{} watcher event error: {}", label, error);
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let deadline = Instant::now() + DEBOUNCE;
            while Instant::now() < deadline {
                if stop_worker.load(Ordering::SeqCst) {
                    return;
                }
                while let Ok(result) = rx.try_recv() {
                    if let Ok(event) = result {
                        changed.extend(event.paths);
                    }
                }
                std::thread::sleep(POLL_SLICE);
            }
            while let Ok(result) = rx.try_recv() {
                if let Ok(event) = result {
                    changed.extend(event.paths);
                }
            }

            if stop_worker.load(Ordering::SeqCst) {
                break;
            }

            for (index, root) in roots.iter().enumerate() {
                if !recursive[index] && root.is_dir() {
                    recursive[index] = watch_root(&mut watcher, root, label, &mut Vec::new());
                }
            }

            let mut unique: Vec<PathBuf> = Vec::new();
            for path in changed {
                if !unique.contains(&path) {
                    unique.push(path);
                }
            }
            on_change(&unique);
        }
        drop(watcher);
    });
    WatcherHandle::new(stop, handle)
}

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
        let root =
            std::env::temp_dir().join(format!("file-watch-stop-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&root);
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_worker = calls.clone();
        let mut handle = spawn_roots_watcher([root.clone(), root.clone()], "test", move || {
            calls_worker.fetch_add(1, Ordering::SeqCst);
        });
        assert!(handle.is_running());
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
        let root =
            std::env::temp_dir().join(format!("file-watch-drop-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&root);
        let handle = spawn_roots_watcher([root.clone(), root.clone()], "test", || {});
        let stop = Arc::clone(&handle.stop);
        drop(handle);
        assert!(stop.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn paths_watcher_reports_changed_paths() {
        let root =
            std::env::temp_dir().join(format!("file-watch-paths-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(&root);
        let seen = Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
        let seen_worker = seen.clone();
        let mut handle = spawn_paths_watcher(vec![root.clone()], "test", move |paths| {
            if let Ok(mut guard) = seen_worker.lock() {
                guard.extend(paths.iter().cloned());
            }
        });
        let target = root.join("changed.txt");
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut found = false;
        while Instant::now() < deadline {
            let _ = std::fs::write(&target, b"v1");
            if let Ok(guard) = seen.lock() {
                if guard.iter().any(|path| path.ends_with("changed.txt")) {
                    found = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        handle.stop();
        let _ = std::fs::remove_dir_all(&root);
        assert!(found, "path watcher should report changed file path");
    }
}
