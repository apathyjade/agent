use std::fs;
use std::path::{Path, PathBuf};

use agent_core::prompts::{self, OverrideScope, PromptCatalog, PromptSource, PromptStore};

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "agent-prompt-catalog-{}-{}",
        name,
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&root).expect("create temp root");
    root
}

fn write_override(root: &Path, category: &str, id: &str, body: &str) {
    let dir = root.join("prompts").join(category);
    fs::create_dir_all(&dir).expect("create override dir");
    fs::write(
        dir.join(format!("{id}.md")),
        format!("---\nid: {id}\ntitle: t\ncategory: {category}\ndescription: d\n---\n{body}\n"),
    )
    .expect("write override");
}

#[test]
fn builtin_task_protocol_documents_parse() {
    let catalog = prompts::builtin_catalog();
    let auto = catalog
        .doc(prompts::ids::TASK_PROTOCOL_AUTO)
        .expect("auto protocol doc");
    assert!(auto.body.contains("todo_write"));
    assert!(auto.body.contains("plan_dag"));
    assert!(auto.body.contains("拿不准"));
    assert_eq!(auto.source, PromptSource::Builtin);

    let dag = catalog
        .doc(prompts::ids::TASK_PROTOCOL_DAG)
        .expect("dag protocol doc");
    assert!(dag.body.contains("plan_dag"));
    assert!(dag.body.contains("无环"));
    assert_eq!(dag.source, PromptSource::Builtin);

    let todo = catalog
        .doc(prompts::ids::TASK_PROTOCOL_TODO)
        .expect("todo protocol doc");
    assert!(todo.body.contains("todo_write"));
    assert!(!todo.body.contains("plan_dag"));

    let continuation = catalog
        .doc(prompts::ids::SESSION_CONTINUATION)
        .expect("continuation doc");
    assert!(continuation.body.contains("{{goal}}"));
    let closure = catalog
        .doc(prompts::ids::SESSION_CLOSURE)
        .expect("closure doc");
    assert!(closure.body.contains("{{pending}}"));

    let default_doc = catalog
        .doc(prompts::ids::SESSION_DEFAULT)
        .expect("default doc");
    assert!(default_doc.body.contains("验证"));
    assert!(default_doc.body.contains("完成"));
}

#[test]
fn every_known_id_has_a_builtin_document() {
    let catalog = prompts::builtin_catalog();
    for id in prompts::ids::ALL {
        let doc = catalog
            .doc(id)
            .unwrap_or_else(|| panic!("missing builtin doc: {id}"));
        assert!(!doc.body.trim().is_empty(), "empty builtin body: {id}");
    }
}

#[test]
fn routing_scope_prompt_is_removed() {
    let catalog = prompts::builtin_catalog();
    assert!(catalog.doc("routing.scope").is_none());
    assert!(!prompts::ids::ALL.contains(&"routing.scope"));
    assert!(agent_core::prompts::PromptCategory::parse("routing").is_none());
}

#[test]
fn placeholder_bodies_are_detected() {
    assert!(prompts::is_placeholder_body("  \n\t"));
    assert!(prompts::is_placeholder_body("{{system_prompt}}"));
    assert!(!prompts::is_placeholder_body(
        "[Task protocol: auto]\n选一种任务表示。"
    ));
}

#[test]
fn project_override_wins_over_global() {
    let global = temp_root("global");
    let project = temp_root("project");
    write_override(
        &global,
        "task_protocol",
        "task_protocol.auto",
        "GLOBAL BODY",
    );
    write_override(
        &project,
        "task_protocol",
        "task_protocol.auto",
        "PROJECT BODY",
    );

    let catalog = PromptCatalog::load(Some(&global), Some(&project));
    assert_eq!(
        catalog.get(prompts::ids::TASK_PROTOCOL_AUTO),
        "PROJECT BODY"
    );
    assert!(matches!(
        catalog.doc(prompts::ids::TASK_PROTOCOL_AUTO).map(|doc| &doc.source),
        Some(PromptSource::Project(path)) if path.starts_with(&project)
    ));
}

#[test]
fn deleting_override_dirs_falls_back_to_builtin() {
    let global = temp_root("global-gone");
    let project = temp_root("project-gone");
    write_override(
        &global,
        "task_protocol",
        "task_protocol.auto",
        "GLOBAL BODY",
    );

    let before = PromptCatalog::load(Some(&global), Some(&project));
    assert_eq!(before.get(prompts::ids::TASK_PROTOCOL_AUTO), "GLOBAL BODY");

    fs::remove_dir_all(global.join("prompts")).expect("remove prompts dir");
    let after = PromptCatalog::load(Some(&global), Some(&project));
    assert!(after
        .get(prompts::ids::TASK_PROTOCOL_AUTO)
        .contains("todo_write"));
    assert_eq!(
        after
            .doc(prompts::ids::TASK_PROTOCOL_AUTO)
            .map(|doc| doc.source.clone()),
        Some(PromptSource::Builtin)
    );
}

#[test]
fn blank_override_is_marked_invalid_and_falls_back() {
    let global = temp_root("global-blank");
    write_override(&global, "task_protocol", "task_protocol.auto", "   ");

    let catalog = PromptCatalog::load(Some(&global), None);
    assert!(catalog.is_invalid(prompts::ids::TASK_PROTOCOL_AUTO));
    assert!(catalog
        .get(prompts::ids::TASK_PROTOCOL_AUTO)
        .contains("todo_write"));
    assert_eq!(
        catalog
            .doc(prompts::ids::TASK_PROTOCOL_AUTO)
            .map(|doc| doc.source.clone()),
        Some(PromptSource::Builtin)
    );
}

#[test]
fn save_and_reset_round_trip() {
    let global = temp_root("global-save");
    let project = temp_root("project-save");

    let path = prompts::save_override(
        &global,
        &project,
        prompts::ids::TASK_PROTOCOL_TODO,
        "CUSTOM TODO BODY",
        OverrideScope::Global,
    )
    .expect("save override");
    let catalog = PromptCatalog::load(Some(&global), Some(&project));
    assert_eq!(
        catalog.get(prompts::ids::TASK_PROTOCOL_TODO),
        "CUSTOM TODO BODY"
    );

    assert!(prompts::reset_override(
        &global,
        &project,
        prompts::ids::TASK_PROTOCOL_TODO,
        OverrideScope::Global,
    )
    .expect("reset override"));
    assert!(!path.exists());
    let reset = PromptCatalog::load(Some(&global), Some(&project));
    assert!(reset
        .get(prompts::ids::TASK_PROTOCOL_TODO)
        .contains("todo_write"));
}

#[test]
fn critical_prompts_reject_blank_bodies() {
    let global = temp_root("global-critical");
    let project = temp_root("project-critical");

    let result = prompts::save_override(
        &global,
        &project,
        prompts::ids::TASK_PROTOCOL_COMMON,
        "   ",
        OverrideScope::Global,
    );
    assert!(matches!(result, Err(prompts::PromptError::EmptyBody)));
}

#[test]
fn unknown_ids_are_rejected() {
    let global = temp_root("global-unknown");
    let project = temp_root("project-unknown");
    let result = prompts::save_override(
        &global,
        &project,
        "no.such.prompt",
        "x",
        OverrideScope::Global,
    );
    assert!(matches!(result, Err(prompts::PromptError::UnknownId(_))));
}

#[test]
fn store_snapshot_is_stable_after_replacement() {
    let store: PromptStore = prompts::builtin_store();
    let before = prompts::snapshot(&store);
    let global = temp_root("global-store");
    write_override(&global, "task_protocol", "task_protocol.auto", "NEW BODY");
    *store.write().expect("write store") =
        std::sync::Arc::new(PromptCatalog::load(Some(&global), None));
    let after = prompts::snapshot(&store);

    assert!(before
        .get(prompts::ids::TASK_PROTOCOL_AUTO)
        .contains("todo_write"));
    assert_eq!(after.get(prompts::ids::TASK_PROTOCOL_AUTO), "NEW BODY");
}
