//! 热加载必须覆盖「目录后创建」：启动时 `agents/` 还不存在，用户新建后也要生效。

use std::sync::Arc;
use std::time::Duration;

use agent_features::agents::watch::spawn_watcher;

#[test]
fn creating_the_agents_dir_after_startup_triggers_a_reload() {
    let dir = tempfile::tempdir().expect("tempdir");
    let workspace = dir.path().join("workspace");
    let config = dir.path().join("config");
    std::fs::create_dir_all(&workspace).expect("create workspace");
    std::fs::create_dir_all(&config).expect("create config");
    let project_agents = workspace.join("agents");
    let global_agents = config.join("agents");

    let (tx, rx) = std::sync::mpsc::channel();
    let _handle = spawn_watcher(
        project_agents.clone(),
        global_agents,
        Arc::new(move |catalog| {
            let _ = tx.send(catalog);
        }),
    );

    // 等监听线程挂上祖先目录，再创建 agent 目录并写入定义。
    std::thread::sleep(Duration::from_millis(400));
    std::fs::create_dir_all(&project_agents).expect("create agents dir");
    std::fs::write(
        project_agents.join("reviewer.md"),
        "---\ndescription: 审阅代码\nmode: subagent\n---\n你是审阅者。\n",
    )
    .expect("write agent file");

    let mut found = false;
    while let Ok(catalog) = rx.recv_timeout(Duration::from_secs(10)) {
        if catalog.get("reviewer").is_some() {
            found = true;
            break;
        }
    }
    assert!(found, "后创建的 agents 目录必须触发重载");
}
