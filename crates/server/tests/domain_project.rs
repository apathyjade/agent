use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use agent_api::state::{AppState, Paths};
use agent_protocol::jsonrpc::{Message, Request};
use agent_server::dispatch::Server;
use agent_server::sink::{LineWriter, ProtocolEventSink};
use serde_json::{json, Value};

#[derive(Default)]
struct MemoryWriter {
    lines: Mutex<Vec<String>>,
}

impl LineWriter for MemoryWriter {
    fn write_line(&self, line: String) {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(line);
    }
}

fn test_server(dir: &std::path::Path) -> Arc<Server> {
    let paths = Paths {
        data_dir: dir.join("data"),
        config_dir: dir.join("config"),
        resource_dir: dir.join("resource"),
    };
    let sink = Arc::new(ProtocolEventSink::new(
        Arc::new(MemoryWriter::default()),
        10,
    ));
    let state = Arc::new(AppState::new(sink.clone(), paths).expect("AppState should build"));
    Arc::new(Server::new(state, sink))
}

fn request(method: &str, params: Value) -> Message {
    Message::Request(Request {
        id: 1,
        method: method.to_string(),
        params,
    })
}

fn result_of(outcome: &agent_server::dispatch::Outcome) -> Value {
    match outcome.response.as_ref().expect("response") {
        Message::Response { result, .. } => result.clone(),
        other => panic!("expected response, got {other:?}"),
    }
}

fn error_code(outcome: &agent_server::dispatch::Outcome) -> i64 {
    match outcome.response.as_ref().expect("response") {
        Message::Error { error, .. } => error.code,
        other => panic!("expected error, got {other:?}"),
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {:?} failed: stdout={} stderr={}",
        args,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[tokio::test]
async fn project_create_then_list() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "project.create_project",
            json!({ "name": "demo", "path": dir.path().to_string_lossy() }),
        ))
        .await;
    let project = result_of(&created);
    assert_eq!(project["name"], "demo");
    assert!(project["id"].is_string());

    let listed = server
        .handle(request("project.list_projects", json!({})))
        .await;
    let projects = result_of(&listed)
        .as_array()
        .expect("projects array")
        .clone();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0]["name"], "demo");
}

#[tokio::test]
async fn project_env_list_starts_empty() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("project_env.list_bound_projects", json!({})))
        .await;
    let bound = result_of(&outcome);
    assert_eq!(bound.as_array().expect("bound array").len(), 0);
}

#[tokio::test]
async fn project_env_write_runtime_version_file_creates_and_updates() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(".nvmrc"), "20.18.3\n").unwrap();
    std::fs::write(project.join(".python-version"), "3.12.2\n").unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "project_env.write_runtime_version_file",
            json!({ "path": project.to_string_lossy() }),
        ))
        .await;
    let result = result_of(&created);
    assert_eq!(result["created"], true);
    assert_eq!(result["runtimes"]["node"], "20.18.3");
    assert_eq!(result["runtimes"]["python"], "3.12.2");
    assert!(result["path"]
        .as_str()
        .unwrap_or_default()
        .ends_with(".runtime-version"));
    assert!(result["content"]
        .as_str()
        .unwrap_or_default()
        .contains("version: 1"));
    assert!(project.join(".runtime-version").exists());

    std::fs::write(project.join(".nvmrc"), "22.0.0\n").unwrap();
    let updated = server
        .handle(request(
            "project_env.write_runtime_version_file",
            json!({ "path": project.to_string_lossy() }),
        ))
        .await;
    let updated_result = result_of(&updated);
    assert_eq!(updated_result["created"], false);
    assert_eq!(updated_result["runtimes"]["node"], "22.0.0");
    assert_eq!(updated_result["runtimes"]["python"], "3.12.2");
}

#[tokio::test]
async fn malformed_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let missing_project = server
        .handle(request("project.get_project_tree", json!({})))
        .await;
    assert_eq!(error_code(&missing_project), -32602);

    let bad_path = server
        .handle(request("project_env.scan_project", json!({ "path": 1 })))
        .await;
    assert_eq!(error_code(&bad_path), -32602);

    let bad_push = server.handle(request("project.git_push", json!({}))).await;
    assert_eq!(error_code(&bad_push), -32602);
}

#[tokio::test]
async fn project_git_rpc_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("note.txt"), "one\n").unwrap();
    let server = test_server(dir.path());

    let created = server
        .handle(request(
            "project.create_project",
            json!({ "name": "demo", "path": repo.to_string_lossy() }),
        ))
        .await;
    let project_id = result_of(&created)["id"].as_str().unwrap().to_string();

    let before = server
        .handle(request(
            "project.git_status",
            json!({ "project_id": project_id }),
        ))
        .await;
    assert_eq!(result_of(&before)["initialized"], false);

    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.com"]);

    let init = server
        .handle(request(
            "project.git_init",
            json!({ "project_id": project_id }),
        ))
        .await;
    let init_result = result_of(&init);
    assert_eq!(init_result["initialized"], true);
    assert_eq!(init_result["branch"], "main");
    assert!(init_result["head"].is_string());
    assert!(repo.join("note.txt").exists());

    std::fs::write(repo.join("note.txt"), "two\n").unwrap();
    let commit = server
        .handle(request(
            "project.git_commit",
            json!({ "project_id": project_id, "message": "update note" }),
        ))
        .await;
    assert!(result_of(&commit).is_string());

    let after = server
        .handle(request(
            "project.git_status",
            json!({ "project_id": project_id }),
        ))
        .await;
    assert_eq!(result_of(&after)["dirty_count"], 0);

    let log = server
        .handle(request(
            "project.git_log",
            json!({ "project_id": project_id, "limit": 5 }),
        ))
        .await;
    assert!(!result_of(&log).as_array().unwrap().is_empty());

    let branches = server
        .handle(request(
            "project.git_branches",
            json!({ "project_id": project_id }),
        ))
        .await;
    assert!(!result_of(&branches).as_array().unwrap().is_empty());

    let created_branch = server
        .handle(request(
            "project.git_branch_create",
            json!({ "project_id": project_id, "name": "feature" }),
        ))
        .await;
    assert_eq!(result_of(&created_branch), Value::Null);

    let switched = server
        .handle(request(
            "project.git_branch_switch",
            json!({ "project_id": project_id, "name": "feature" }),
        ))
        .await;
    assert_eq!(result_of(&switched), Value::Null);

    let back = server
        .handle(request(
            "project.git_branch_switch",
            json!({ "project_id": project_id, "name": "main" }),
        ))
        .await;
    assert_eq!(result_of(&back), Value::Null);

    let deleted = server
        .handle(request(
            "project.git_branch_delete",
            json!({ "project_id": project_id, "name": "feature" }),
        ))
        .await;
    assert_eq!(result_of(&deleted), Value::Null);
}

#[tokio::test]
async fn project_git_anchor_branch_rpcs_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "--bare"]);
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    std::fs::write(repo.join("note.txt"), "one\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-m", "init"]);
    git(
        &repo,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    git(&repo, &["push", "-u", "origin", "main"]);
    git(&repo, &["branch", "ai/hidden"]);

    let other = dir.path().join("other");
    git(
        dir.path(),
        &[
            "clone",
            remote.to_string_lossy().as_ref(),
            other.to_string_lossy().as_ref(),
        ],
    );
    git(&other, &["config", "user.name", "Test"]);
    git(&other, &["config", "user.email", "test@example.com"]);
    git(&other, &["checkout", "-b", "topic"]);
    std::fs::write(other.join("topic.txt"), "topic\n").unwrap();
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-m", "topic"]);
    git(&other, &["push", "origin", "topic"]);

    let server = test_server(dir.path());
    let created = server
        .handle(request(
            "project.create_project",
            json!({ "name": "demo", "path": repo.to_string_lossy() }),
        ))
        .await;
    let project_id = result_of(&created)["id"].as_str().unwrap().to_string();

    let fetched = server
        .handle(request(
            "project.git_fetch",
            json!({ "project_id": project_id }),
        ))
        .await;
    assert!(result_of(&fetched).is_string());

    let listed = server
        .handle(request(
            "project.git_anchor_branches",
            json!({ "project_id": project_id }),
        ))
        .await;
    let anchor = result_of(&listed);
    let local = anchor["local"].as_array().unwrap();
    assert!(local.iter().any(|item| item["name"] == "main"
        && item["is_current"] == true
        && item["upstream"] == "origin/main"));
    assert!(!local
        .iter()
        .any(|item| item["name"].as_str().unwrap_or_default().starts_with("ai/")));
    let remote_items = anchor["remote"].as_array().unwrap();
    let topic = remote_items
        .iter()
        .find(|item| item["remote"] == "origin" && item["name"] == "topic")
        .expect("remote topic");
    assert_eq!(topic["local_exists"], false);

    let created_branch = server
        .handle(request(
            "project.git_branch_create_from_remote",
            json!({ "project_id": project_id, "remote": "origin", "branch": "topic" }),
        ))
        .await;
    assert_eq!(result_of(&created_branch), Value::Null);
    assert_eq!(git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]),
        "origin/topic"
    );

    let listed_again = server
        .handle(request(
            "project.git_anchor_branches",
            json!({ "project_id": project_id }),
        ))
        .await;
    let anchor = result_of(&listed_again);
    let topic_local = anchor["local"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "topic")
        .expect("local topic");
    assert_eq!(topic_local["upstream"], "origin/topic");

    let rejected = server
        .handle(request(
            "project.git_branch_fast_forward",
            json!({ "project_id": project_id, "local_branch": "main" }),
        ))
        .await;
    assert_eq!(error_code(&rejected), 1004);
}
