use std::path::Path;
use std::process::Command;

use agent_api::state::AppState;

pub fn init_git_repo(repo_dir: &Path) {
    std::fs::create_dir_all(repo_dir).expect("repo dir");
    let run = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(repo_dir)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run(&["init", "-b", "main"]);
    run(&["config", "user.name", "Test"]);
    run(&["config", "user.email", "test@example.com"]);
    std::fs::write(repo_dir.join("README.md"), "init\n").expect("write readme");
    run(&["add", "-A"]);
    run(&["commit", "-m", "init"]);
}

pub async fn git_project_id(state: &AppState, repo_dir: &Path) -> String {
    init_git_repo(repo_dir);
    agent_api::project::create_project(
        state,
        "test-project".to_string(),
        repo_dir.to_string_lossy().into_owned(),
    )
    .await
    .expect("create project")
    .id
}
