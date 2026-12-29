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

#[tokio::test]
async fn lifecycle_config_is_readable() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let config = server
        .handle(request("lifecycle.get_lifecycle_config", json!({})))
        .await;
    let config = result_of(&config);
    assert!(config.is_object());
}

#[tokio::test]
async fn workflow_list_and_vars() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let workflows = server
        .handle(request("workflow.list_workflows", json!({})))
        .await;
    assert!(result_of(&workflows).is_array());

    let vars = server
        .handle(request("workflow.list_workflow_vars", json!({})))
        .await;
    assert!(result_of(&vars).is_object());
}

#[tokio::test]
async fn workflow_schedule_pause_resume_and_run_status() {
    let dir = tempfile::tempdir().unwrap();
    let workflows_dir = dir.path().join("config").join("workflows");
    std::fs::create_dir_all(&workflows_dir).unwrap();
    std::fs::write(
        workflows_dir.join("cron-demo.yaml"),
        "name: cron-demo\ndescription: demo\ntrigger:\n  type: cron\n  schedule: \"0 9 * * *\"\nsteps:\n  - type: condition\n    id: gate\n    condition: \"true\"\n",
    )
    .unwrap();
    let server = test_server(dir.path());

    let listed = server
        .handle(request("workflow.list_workflows", json!({})))
        .await;
    let workflows = result_of(&listed);
    let workflow = workflows
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "cron-demo")
        .expect("workflow listed")
        .clone();
    assert_eq!(workflow["paused"], json!(false));
    assert!(workflow["next_run_at"].as_str().is_some());
    assert!(workflow["trigger"].as_str().unwrap_or("").contains("cron"));

    let ran = server
        .handle(request(
            "workflow.run_workflow",
            json!({"name": "cron-demo"}),
        ))
        .await;
    let run_id = result_of(&ran).as_str().expect("run id").to_string();
    assert!(!run_id.is_empty());

    let detail = server
        .handle(request(
            "workflow.get_workflow_run_detail",
            json!({"id": run_id}),
        ))
        .await;
    assert_eq!(result_of(&detail)["status"], json!("completed"));

    let listed = server
        .handle(request("workflow.list_workflows", json!({})))
        .await;
    let workflows = result_of(&listed);
    let workflow = workflows
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "cron-demo")
        .expect("workflow listed")
        .clone();
    assert_eq!(workflow["last_run_status"], json!("completed"));
    assert!(workflow["last_run_at"].as_str().is_some());

    let paused = server
        .handle(request(
            "workflow.pause_workflow_schedule",
            json!({"name": "cron-demo"}),
        ))
        .await;
    assert!(paused.response.is_some());
    let listed = server
        .handle(request("workflow.list_workflows", json!({})))
        .await;
    let workflows = result_of(&listed);
    let workflow = workflows
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "cron-demo")
        .expect("workflow listed")
        .clone();
    assert_eq!(workflow["paused"], json!(true));
    assert!(workflow["next_run_at"].is_null());

    let resumed = server
        .handle(request(
            "workflow.resume_workflow_schedule",
            json!({"name": "cron-demo"}),
        ))
        .await;
    assert!(resumed.response.is_some());
    let listed = server
        .handle(request("workflow.list_workflows", json!({})))
        .await;
    let workflows = result_of(&listed);
    let workflow = workflows
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "cron-demo")
        .expect("workflow listed")
        .clone();
    assert_eq!(workflow["paused"], json!(false));
    assert!(workflow["next_run_at"].as_str().is_some());
}

#[tokio::test]
async fn missing_params_return_invalid_params() {
    let dir = tempfile::tempdir().unwrap();
    let server = test_server(dir.path());

    let summaries = server
        .handle(request("lifecycle.get_session_summaries", json!({})))
        .await;
    assert_eq!(error_code(&summaries), -32602);

    let run = server
        .handle(request("workflow.run_workflow", json!({})))
        .await;
    assert_eq!(error_code(&run), -32602);
}
