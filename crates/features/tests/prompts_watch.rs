use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use agent_core::prompts::{self, PromptCatalog};

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "agent-prompts-watch-{}-{}",
        name,
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&root).expect("create temp root");
    root
}

#[test]
fn watcher_reloads_after_override_write() {
    let global = temp_root("global");
    let project = temp_root("project");
    fs::create_dir_all(global.join("prompts").join("task_protocol")).expect("create prompts dir");

    let (tx, rx) = mpsc::channel::<Arc<PromptCatalog>>();
    let _handle = agent_features::prompts::watch::spawn_prompts_watcher(
        project.clone(),
        global.clone(),
        Arc::new(move |catalog| {
            let _ = tx.send(catalog);
        }),
    );

    let body = "WATCHED OVERRIDE BODY";
    std::thread::sleep(Duration::from_millis(400));
    fs::write(
        global
            .join("prompts")
            .join("task_protocol")
            .join(format!("{}.md", prompts::ids::TASK_PROTOCOL_AUTO)),
        format!(
            "---\nid: {}\ntitle: t\ncategory: task_protocol\ndescription: d\n---\n{}\n",
            prompts::ids::TASK_PROTOCOL_AUTO,
            body
        ),
    )
    .expect("write override");

    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut seen = false;
    while !seen && std::time::Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(catalog) => {
                if catalog.get(prompts::ids::TASK_PROTOCOL_AUTO) == body {
                    seen = true;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    assert!(
        seen,
        "watcher did not deliver the overridden body within 10s"
    );
}
