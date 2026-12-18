//! agent 管理操作：新建、更新、改名、源码保存与删除（含目录重载与来源回退）。

use std::sync::Arc;

use agent_api::agents::{
    delete_agent, get_agent, list_agents, parse_agent_fields, render_agent, save_agent,
    SaveAgentInput,
};
use agent_api::state::{AppState, Paths};
use agent_core::error::AppError;
use agent_core::events::RecordingSink;
use agent_engine::agents_catalog::agent_def::{AgentMode, Effect, ModelSpec, PermissionRule};
use agent_features::agents::document::{parse_markdown, AgentFields};

fn tmp_state() -> (tempfile::TempDir, AppState) {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = Paths {
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
        resource_dir: dir.path().join("resource"),
    };
    let state = AppState::new(Arc::new(RecordingSink::default()), paths).expect("AppState");
    (dir, state)
}

fn fields(description: &str) -> AgentFields {
    AgentFields {
        description: description.to_string(),
        mode: AgentMode::Subagent,
        model: Some(ModelSpec {
            provider: "openai".to_string(),
            model: "gpt-5".to_string(),
            variant: None,
        }),
        tools: vec!["read".to_string()],
        skills: vec!["review".to_string()],
        mcp_servers: vec!["github".to_string()],
        permissions: vec![PermissionRule {
            action: "edit".to_string(),
            resource: "*".to_string(),
            effect: Effect::Ask,
        }],
        steps: Some(8),
        hidden: false,
        color: Some("blue".to_string()),
        disabled: false,
        system: "你是审阅者。".to_string(),
    }
}

fn fields_input(
    source: &str,
    id: &str,
    original_id: Option<&str>,
    description: &str,
) -> SaveAgentInput {
    SaveAgentInput {
        source: source.to_string(),
        id: id.to_string(),
        original_id: original_id.map(str::to_string),
        mode: "fields".to_string(),
        fields: Some(fields(description)),
        raw: None,
    }
}

fn raw_input(
    source: &str,
    id: &str,
    original_id: Option<&str>,
    raw: &str,
) -> SaveAgentInput {
    SaveAgentInput {
        source: source.to_string(),
        id: id.to_string(),
        original_id: original_id.map(str::to_string),
        mode: "raw".to_string(),
        fields: None,
        raw: Some(raw.to_string()),
    }
}

#[test]
fn save_fields_creates_file_and_reloads_catalog() {
    let (_dir, state) = tmp_state();
    let detail = save_agent(&state, fields_input("project", "team/checker", None, "检查"))
        .expect("save");

    assert_eq!(detail.id, "team/checker");
    assert_eq!(detail.source, "project");
    assert!(detail.editable);
    assert!(detail.path.is_some());
    assert!(detail.raw.contains("检查"));
    let parsed = parse_markdown(&detail.raw).expect("raw parse");
    assert_eq!(parsed.description, "检查");

    let file = state
        .agents_project_root
        .join("team")
        .join("checker.md");
    assert!(file.exists(), "file should exist at {}", file.display());

    let list = list_agents(&state);
    let found = list
        .iter()
        .find(|agent| agent.id == "team/checker")
        .expect("listed");
    assert_eq!(found.description, "检查");
    assert_eq!(found.mode, "subagent");
}

#[test]
fn create_rejects_existing_id() {
    let (_dir, state) = tmp_state();
    save_agent(&state, fields_input("project", "reviewer", None, "first")).expect("create");
    let file = state.agents_project_root.join("reviewer.md");
    let before = std::fs::read_to_string(&file).expect("read");

    let error = save_agent(&state, fields_input("project", "reviewer", None, "second"))
        .expect_err("must reject existing");
    assert!(matches!(error, AppError::InvalidInput(_)));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), before);
}

#[test]
fn update_requires_existing_file() {
    let (_dir, state) = tmp_state();
    let error = save_agent(&state, fields_input("project", "ghost", Some("ghost"), "x"))
        .expect_err("must reject missing");
    assert!(matches!(error, AppError::InvalidInput(_)));
    assert!(!state.agents_project_root.join("ghost.md").exists());
}

#[test]
fn rename_rejects_missing_source_or_existing_target() {
    let (_dir, state) = tmp_state();
    let error = save_agent(&state, fields_input("project", "fresh", Some("ghost"), "x"))
        .expect_err("missing source");
    assert!(matches!(error, AppError::InvalidInput(_)));
    assert!(!state.agents_project_root.join("fresh.md").exists());

    save_agent(&state, fields_input("project", "old", None, "old")).expect("create old");
    save_agent(&state, fields_input("project", "taken", None, "taken")).expect("create taken");
    let taken_before = std::fs::read_to_string(state.agents_project_root.join("taken.md"))
        .expect("read taken");

    let error = save_agent(&state, fields_input("project", "taken", Some("old"), "new"))
        .expect_err("existing target");
    assert!(matches!(error, AppError::InvalidInput(_)));
    assert!(state.agents_project_root.join("old.md").exists());
    assert_eq!(
        std::fs::read_to_string(state.agents_project_root.join("taken.md")).expect("read taken"),
        taken_before
    );
}

#[test]
fn rename_moves_file_and_removes_old() {
    let (_dir, state) = tmp_state();
    save_agent(&state, fields_input("project", "old", None, "old")).expect("create old");
    let moved = save_agent(&state, fields_input("project", "team/new", Some("old"), "new"))
        .expect("rename");
    assert_eq!(moved.id, "team/new");

    assert!(!state.agents_project_root.join("old.md").exists());
    assert!(state
        .agents_project_root
        .join("team")
        .join("new.md")
        .exists());
    assert!(matches!(
        get_agent(&state, "old"),
        Err(AppError::NotFound(_))
    ));
    let ids: Vec<String> = list_agents(&state).into_iter().map(|a| a.id).collect();
    assert!(ids.iter().any(|id| id == "team/new"));
    assert!(!ids.iter().any(|id| id == "old"));
}

#[test]
fn save_raw_preserves_unknown_frontmatter() {
    let (_dir, state) = tmp_state();
    let raw = "---\ndescription: raw agent\nmode: subagent\ncustom_field: keep\n---\n原文正文\n";
    let detail = save_agent(&state, raw_input("project", "raw-one", None, raw)).expect("save");
    assert_eq!(detail.raw, raw);
    let file = state.agents_project_root.join("raw-one.md");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), raw);
}

#[test]
fn save_raw_rejects_bad_name_and_keeps_file() {
    let (_dir, state) = tmp_state();
    let original = "---\ndescription: raw agent\nmode: subagent\n---\n原文\n";
    save_agent(&state, raw_input("project", "raw-one", None, original)).expect("create");
    let file = state.agents_project_root.join("raw-one.md");

    let bad_name = "---\nname: other\ndescription: x\n---\nB";
    let error = save_agent(
        &state,
        raw_input("project", "raw-one", Some("raw-one"), bad_name),
    )
    .expect_err("name conflict");
    assert!(matches!(error, AppError::InvalidInput(_)));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), original);

    let bad_yaml = "---\ndescription: [unclosed\n---\nB";
    let error = save_agent(
        &state,
        raw_input("project", "raw-one", Some("raw-one"), bad_yaml),
    )
    .expect_err("bad yaml");
    assert!(matches!(error, AppError::InvalidInput(_)));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), original);
}

#[test]
fn delete_project_override_falls_back_to_global() {
    let (_dir, state) = tmp_state();
    save_agent(&state, fields_input("global", "reviewer", None, "global")).expect("global");
    save_agent(&state, fields_input("project", "reviewer", None, "project")).expect("project");

    let source_of = |state: &AppState| {
        list_agents(state)
            .into_iter()
            .find(|agent| agent.id == "reviewer")
            .map(|agent| agent.source)
    };
    assert_eq!(source_of(&state).as_deref(), Some("project"));

    assert!(delete_agent(&state, "project", "reviewer").expect("delete"));
    assert_eq!(source_of(&state).as_deref(), Some("global"));

    assert!(!delete_agent(&state, "project", "reviewer").expect("delete again"));
    assert_eq!(source_of(&state).as_deref(), Some("global"));
}

#[test]
fn builtin_detail_is_readonly_and_can_be_overridden() {
    let (_dir, state) = tmp_state();
    let detail = get_agent(&state, "planner").expect("builtin planner");
    assert_eq!(detail.source, "builtin");
    assert!(!detail.editable);
    assert!(detail.path.is_none());
    assert!(!detail.raw.is_empty());

    let fields = parse_agent_fields(&detail.raw).expect("parse builtin raw");
    let saved = save_agent(
        &state,
        SaveAgentInput {
            source: "global".to_string(),
            id: "planner".to_string(),
            original_id: None,
            mode: "fields".to_string(),
            fields: Some(fields),
            raw: None,
        },
    )
    .expect("override builtin");
    assert_eq!(saved.source, "global");
    assert!(saved.editable);
    assert!(saved.path.is_some());

    let listed = list_agents(&state)
        .into_iter()
        .find(|agent| agent.id == "planner")
        .expect("listed");
    assert_eq!(listed.source, "global");
}

#[test]
fn get_and_ops_reject_invalid_input() {
    let (_dir, state) = tmp_state();
    assert!(matches!(
        get_agent(&state, "nope"),
        Err(AppError::NotFound(_))
    ));
    let error = save_agent(&state, fields_input("builtin", "reviewer", None, "x"))
        .expect_err("builtin source");
    assert!(matches!(error, AppError::InvalidInput(_)));
    let error = save_agent(&state, fields_input("project", "../x", None, "x"))
        .expect_err("bad id");
    assert!(matches!(error, AppError::InvalidInput(_)));
    let error = delete_agent(&state, "builtin", "planner").expect_err("builtin delete");
    assert!(matches!(error, AppError::InvalidInput(_)));
}

#[test]
fn render_and_parse_fields_round_trip() {
    let original = fields("往返");
    let raw = render_agent(&original).expect("render");
    let parsed = parse_agent_fields(&raw).expect("parse");
    assert_eq!(parsed, original);
}
