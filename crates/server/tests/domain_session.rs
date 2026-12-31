use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use agent_api::state::{AppState, Paths};
use agent_protocol::jsonrpc::{Message, Request};
use agent_server::dispatch::{Outcome, Server};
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

fn init_repo(dir: &Path) {
    std::fs::create_dir_all(dir).expect("create repo dir");
    git(dir, &["init", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    std::fs::write(dir.join("README.md"), "init\n").expect("write readme");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "init"]);
}

async fn project_with_repo(server: &Server, root: &Path, name: &str) -> String {
    let repo = root.join(name);
    init_repo(&repo);
    let created = server
        .handle(request(
            "project.create_project",
            json!({ "name": name, "path": repo.to_string_lossy() }),
        ))
        .await;
    result_of(&created)["id"]
        .as_str()
        .expect("project id")
        .to_string()
}

fn result_of(outcome: &Outcome) -> Value {
    match outcome.response.as_ref().expect("response") {
        Message::Response { result, .. } => result.clone(),
        other => panic!("expected response, got {other:?}"),
    }
}

fn error_code(outcome: &Outcome) -> i64 {
    match outcome.response.as_ref().expect("response") {
        Message::Error { error, .. } => error.code,
        other => panic!("expected error, got {other:?}"),
    }
}

#[tokio::test]
async fn session_crud_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;

    let created = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1", "project_id": project_id }),
        ))
        .await;
    let id = result_of(&created)["id"]
        .as_str()
        .expect("session id")
        .to_string();

    let fetched = server
        .handle(request("session.get_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&fetched)["title"], "T");

    let retitled = server
        .handle(request(
            "session.update_session_title",
            json!({ "id": id, "title": "T2" }),
        ))
        .await;
    assert_eq!(result_of(&retitled), Value::Null);

    let listed = server
        .handle(request("session.list_sessions", json!({})))
        .await;
    assert!(result_of(&listed)
        .as_array()
        .expect("sessions")
        .iter()
        .any(|s| s["id"] == id && s["title"] == "T2"));

    let messages = server
        .handle(request("session.get_messages", json!({ "session_id": id })))
        .await;
    assert_eq!(result_of(&messages), json!([]));

    let archived = server
        .handle(request("session.archive_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&archived)["status"], "nothing_to_merge");

    let deleted = server
        .handle(request("session.delete_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&deleted), Value::Null);
}

#[tokio::test]
async fn session_cancel_without_active_turn_is_noop() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request(
            "session.cancel",
            json!({ "id": "no-such-session" }),
        ))
        .await;
    assert_eq!(result_of(&outcome), Value::Null);
}

#[tokio::test]
async fn create_session_without_project_id_is_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1" }),
        ))
        .await;
    assert_eq!(error_code(&outcome), -32602);
}

#[tokio::test]
async fn session_git_status_and_delete_preflight_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;

    let created = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1", "project_id": project_id }),
        ))
        .await;
    let id = result_of(&created)["id"].as_str().unwrap().to_string();

    let status = server
        .handle(request("session.git_status", json!({ "session_id": id })))
        .await;
    let status = result_of(&status);
    assert!(status["branch"].as_str().is_some());
    assert_eq!(status["base_branch"], "main");
    assert_eq!(status["archived"], false);

    let risk = server
        .handle(request(
            "session.delete_preflight",
            json!({ "session_id": id }),
        ))
        .await;
    let risk = result_of(&risk);
    assert_eq!(risk["has_worktree"], true);
    assert_eq!(risk["dirty_files"], json!([]));
    assert_eq!(risk["unmerged_commits"], 0);
}

#[tokio::test]
async fn missing_session_id_returns_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let outcome = server
        .handle(request("session.get_session", json!({})))
        .await;
    assert_eq!(error_code(&outcome), -32602);
}

#[tokio::test]
async fn list_children_returns_only_this_parents_children() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;

    let parent = agent_api::session::create_session(
        server.state(),
        "父会话".to_string(),
        "m".to_string(),
        "p".to_string(),
        None,
        None,
        Some(project_id.clone()),
        None,
    )
    .await
    .expect("parent");
    let other = agent_api::session::create_session(
        server.state(),
        "别的会话".to_string(),
        "m".to_string(),
        "p".to_string(),
        None,
        None,
        Some(project_id),
        None,
    )
    .await
    .expect("other");
    let child = {
        let db = server.state().db.lock().await;
        db.create_subagent_session(&parent.id, "explorer", "子会话", "m", "p", None)
            .expect("child")
    };

    let listed = server
        .handle(request("session.list_sessions", json!({})))
        .await;
    let listed = result_of(&listed);
    let listed = listed.as_array().expect("sessions");
    assert!(listed.iter().any(|s| s["id"] == parent.id));
    assert!(listed.iter().all(|s| s["id"] != child.id));

    let children = server
        .handle(request(
            "session.list_children",
            json!({ "session_id": parent.id }),
        ))
        .await;
    let children = result_of(&children);
    let children = children.as_array().expect("children");
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["id"], child.id);
    assert_eq!(children[0]["running"], false);
    assert_eq!(children[0]["parent_session_id"], parent.id);

    let empty = server
        .handle(request(
            "session.list_children",
            json!({ "session_id": other.id }),
        ))
        .await;
    assert_eq!(result_of(&empty), json!([]));

    let missing = server
        .handle(request("session.list_children", json!({})))
        .await;
    assert_eq!(error_code(&missing), -32602);
}

#[tokio::test]
async fn session_unarchive_and_list_archived_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;

    let created = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1", "project_id": project_id }),
        ))
        .await;
    let id = result_of(&created)["id"]
        .as_str()
        .expect("session id")
        .to_string();

    let archived = server
        .handle(request("session.archive_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&archived)["status"], "nothing_to_merge");

    let listed = server
        .handle(request("session.list_archived_sessions", json!({})))
        .await;
    let listed = result_of(&listed);
    assert!(listed
        .as_array()
        .expect("archived sessions")
        .iter()
        .any(|s| s["id"] == id));

    let restored = server
        .handle(request("session.unarchive_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&restored), Value::Null);

    let listed = server
        .handle(request("session.list_archived_sessions", json!({})))
        .await;
    let listed = result_of(&listed);
    assert!(listed
        .as_array()
        .expect("archived sessions")
        .iter()
        .all(|s| s["id"] != id));

    let fetched = server
        .handle(request("session.get_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&fetched)["archived"], false);

    let again = server
        .handle(request("session.unarchive_session", json!({ "id": id })))
        .await;
    assert_eq!(error_code(&again), -32602);

    let missing_param = server
        .handle(request("session.unarchive_session", json!({})))
        .await;
    assert_eq!(error_code(&missing_param), -32602);

    let unknown = server
        .handle(request(
            "session.unarchive_session",
            json!({ "id": "no-such-session" }),
        ))
        .await;
    assert_eq!(error_code(&unknown), 1003);
}

#[tokio::test]
async fn lifecycle_force_generate_summary_validates_session() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;

    let missing = server
        .handle(request("lifecycle.force_generate_summary", json!({})))
        .await;
    assert_eq!(error_code(&missing), -32602);

    let unknown = server
        .handle(request(
            "lifecycle.force_generate_summary",
            json!({ "session_id": "no-such-session" }),
        ))
        .await;
    assert_eq!(error_code(&unknown), 1003);

    let created = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1", "project_id": project_id }),
        ))
        .await;
    let id = result_of(&created)["id"]
        .as_str()
        .expect("session id")
        .to_string();

    let empty = server
        .handle(request(
            "lifecycle.force_generate_summary",
            json!({ "session_id": id }),
        ))
        .await;
    assert_eq!(error_code(&empty), -32602);
}

#[tokio::test]
async fn session_list_is_summary_and_get_is_full_detail() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;

    let created = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1", "project_id": project_id }),
        ))
        .await;
    let id = result_of(&created)["id"]
        .as_str()
        .expect("session id")
        .to_string();

    let updated = server
        .handle(request(
            "session.update_session_config",
            json!({ "id": id, "config": { "enabled_tools": ["read"] } }),
        ))
        .await;
    assert_eq!(result_of(&updated), Value::Null);

    let detail = server
        .handle(request("session.get_session", json!({ "id": id })))
        .await;
    let detail = result_of(&detail);
    assert_eq!(detail["config"]["enabled_tools"], json!(["read"]));
    assert!(detail.get("system_prompt").is_some());
    assert!(detail.get("base_branch").is_some());
    assert!(detail.get("worktree_path").is_some());
    assert_eq!(detail["linked_mcp_servers"], json!([]));

    let listed = server
        .handle(request("session.list_sessions", json!({})))
        .await;
    let listed = result_of(&listed);
    let summary = listed
        .as_array()
        .expect("sessions")
        .iter()
        .find(|item| item["id"] == id)
        .expect("session summary");
    assert_eq!(summary["kind"], "primary");
    assert_eq!(summary["task_mode"], "auto");
    assert_eq!(summary["archived"], false);
    assert!(summary.get("system_prompt").is_none());
    assert!(summary.get("config").is_none());
    assert!(summary.get("base_branch").is_none());
    assert!(summary.get("base_commit").is_none());
    assert!(summary.get("branch").is_none());
    assert!(summary.get("worktree_path").is_none());
    assert!(summary.get("linked_mcp_servers").is_none());
}

#[tokio::test]
async fn session_update_config_requires_typed_object() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;

    let created = server
        .handle(request(
            "session.create_session",
            json!({ "title": "T", "model_id": "m1", "project_id": project_id }),
        ))
        .await;
    let id = result_of(&created)["id"]
        .as_str()
        .expect("session id")
        .to_string();

    let bad_params = [
        json!({ "id": id, "config": "{}" }),
        json!({ "id": id, "config": { "workspace_path": "/tmp/ws" } }),
        json!({ "id": id, "config": { "enabled_tools": "read" } }),
        json!({ "id": id, "config": null }),
        json!({ "id": id }),
    ];
    for params in bad_params {
        let outcome = server
            .handle(request("session.update_session_config", params))
            .await;
        assert_eq!(error_code(&outcome), -32602);
    }

    let empty = server
        .handle(request(
            "session.update_session_config",
            json!({ "id": id, "config": {} }),
        ))
        .await;
    assert_eq!(result_of(&empty), Value::Null);
    let detail = server
        .handle(request("session.get_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&detail)["config"], json!({}));

    let zero_tools = server
        .handle(request(
            "session.update_session_config",
            json!({ "id": id, "config": { "enabled_tools": [] } }),
        ))
        .await;
    assert_eq!(result_of(&zero_tools), Value::Null);
    let detail = server
        .handle(request("session.get_session", json!({ "id": id })))
        .await;
    assert_eq!(result_of(&detail)["config"], json!({ "enabled_tools": [] }));
}

#[tokio::test]
async fn project_delete_rejects_sessions_and_persona_delete_nulls_reference() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());
    let project_id = project_with_repo(&server, dir.path(), "proj").await;
    let persona = server
        .handle(request(
            "persona.create_persona",
            json!({ "params": { "name": "tester", "system_prompt": "prompt" } }),
        ))
        .await;
    let persona_id = result_of(&persona)["id"]
        .as_str()
        .expect("persona id")
        .to_string();
    let created = server
        .handle(request(
            "session.create_session",
            json!({
                "title": "T",
                "model_id": "m1",
                "project_id": project_id,
                "persona_id": persona_id
            }),
        ))
        .await;
    let session_id = result_of(&created)["id"]
        .as_str()
        .expect("session id")
        .to_string();

    let rejected = server
        .handle(request(
            "project.delete_project",
            json!({ "id": project_id }),
        ))
        .await;
    assert_eq!(error_code(&rejected), -32602);
    let projects = server
        .handle(request("project.list_projects", json!({})))
        .await;
    assert!(result_of(&projects)
        .as_array()
        .expect("projects")
        .iter()
        .any(|item| item["id"] == project_id));

    let deleted_persona = server
        .handle(request(
            "persona.delete_persona",
            json!({ "id": persona_id }),
        ))
        .await;
    assert_eq!(result_of(&deleted_persona), Value::Null);
    let detail = server
        .handle(request("session.get_session", json!({ "id": session_id })))
        .await;
    assert_eq!(result_of(&detail)["persona_id"], Value::Null);
}
