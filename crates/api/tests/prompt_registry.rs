//! 提示词注册表的 API 层：列表、保存覆盖、恢复默认。

use std::sync::Arc;

use agent_api::prompt_registry;
use agent_api::state::{AppState, Paths};
use agent_core::events::RecordingSink;
use agent_core::prompts::{self, OverrideScope};

fn build_state(dir: &std::path::Path) -> AppState {
    let paths = Paths {
        data_dir: dir.join("data"),
        config_dir: dir.join("config"),
        resource_dir: dir.join("resource"),
    };
    AppState::new(Arc::new(RecordingSink::default()), paths).expect("AppState")
}

#[test]
fn list_catalog_returns_builtin_task_protocol_entries() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = build_state(dir.path());

    let items = prompt_registry::list_catalog(&state);
    for id in [
        prompts::ids::TASK_PROTOCOL_COMMON,
        prompts::ids::TASK_PROTOCOL_AUTO,
        prompts::ids::TASK_PROTOCOL_TODO,
        prompts::ids::SESSION_CONTINUATION,
        prompts::ids::SESSION_CLOSURE,
        prompts::ids::SESSION_RETRY,
    ] {
        let item = items
            .iter()
            .find(|item| item.id == id)
            .unwrap_or_else(|| panic!("missing {id}"));
        assert_eq!(item.source, "builtin");
        assert!(!item.body.trim().is_empty());
        assert!(!item.invalid);
        assert!(item.path.is_none());
    }
}

#[test]
fn save_override_updates_effective_body_immediately() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = build_state(dir.path());

    let path = prompt_registry::save_override(
        &state,
        prompts::ids::TASK_PROTOCOL_AUTO,
        "CUSTOM AUTO BODY",
        OverrideScope::Global,
    )
    .expect("save override");
    assert!(path.exists());

    let item = prompt_registry::list_catalog(&state)
        .into_iter()
        .find(|item| item.id == prompts::ids::TASK_PROTOCOL_AUTO)
        .expect("auto item");
    assert_eq!(item.source, "global");
    assert_eq!(item.body, "CUSTOM AUTO BODY");

    let snapshot = state.prompt_catalog();
    assert_eq!(
        snapshot.get(prompts::ids::TASK_PROTOCOL_AUTO),
        "CUSTOM AUTO BODY"
    );
}

#[test]
fn blank_override_is_rejected_without_touching_catalog() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = build_state(dir.path());

    let before = state
        .prompt_catalog()
        .get(prompts::ids::TASK_PROTOCOL_TODO)
        .to_string();
    let result = prompt_registry::save_override(
        &state,
        prompts::ids::TASK_PROTOCOL_TODO,
        "   ",
        OverrideScope::Global,
    );
    assert!(result.is_err());
    assert_eq!(
        state.prompt_catalog().get(prompts::ids::TASK_PROTOCOL_TODO),
        before
    );
}

#[test]
fn reset_override_falls_back_to_builtin() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = build_state(dir.path());

    prompt_registry::save_override(
        &state,
        prompts::ids::SESSION_CONTINUATION,
        "TEMP CONTINUATION BODY",
        OverrideScope::Global,
    )
    .expect("save override");
    assert_eq!(
        state
            .prompt_catalog()
            .get(prompts::ids::SESSION_CONTINUATION),
        "TEMP CONTINUATION BODY"
    );

    assert!(prompt_registry::reset_override(
        &state,
        prompts::ids::SESSION_CONTINUATION,
        OverrideScope::Global
    )
    .expect("reset override"));
    assert!(state
        .prompt_catalog()
        .get(prompts::ids::SESSION_CONTINUATION)
        .contains("{{goal}}"));
    let item = prompt_registry::list_catalog(&state)
        .into_iter()
        .find(|item| item.id == prompts::ids::SESSION_CONTINUATION)
        .expect("continuation item");
    assert_eq!(item.source, "builtin");
}

#[test]
fn project_override_wins_until_reset() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = build_state(dir.path());

    prompt_registry::save_override(
        &state,
        prompts::ids::TASK_PROTOCOL_TODO,
        "GLOBAL TODO",
        OverrideScope::Global,
    )
    .expect("save global");
    prompt_registry::save_override(
        &state,
        prompts::ids::TASK_PROTOCOL_TODO,
        "PROJECT TODO",
        OverrideScope::Project,
    )
    .expect("save project");
    assert_eq!(
        state.prompt_catalog().get(prompts::ids::TASK_PROTOCOL_TODO),
        "PROJECT TODO"
    );

    assert!(prompt_registry::reset_override(
        &state,
        prompts::ids::TASK_PROTOCOL_TODO,
        OverrideScope::Project
    )
    .expect("reset project"));
    assert_eq!(
        state.prompt_catalog().get(prompts::ids::TASK_PROTOCOL_TODO),
        "GLOBAL TODO"
    );
}

#[test]
fn reset_all_overrides_clears_the_layer() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = build_state(dir.path());

    prompt_registry::save_override(
        &state,
        prompts::ids::TASK_PROTOCOL_AUTO,
        "A",
        OverrideScope::Global,
    )
    .expect("save auto");
    prompt_registry::save_override(
        &state,
        prompts::ids::TASK_PROTOCOL_TODO,
        "B",
        OverrideScope::Global,
    )
    .expect("save todo");

    let removed =
        prompt_registry::reset_all_overrides(&state, OverrideScope::Global).expect("reset all");
    assert_eq!(removed, 2);
    let auto = prompt_registry::list_catalog(&state)
        .into_iter()
        .find(|item| item.id == prompts::ids::TASK_PROTOCOL_AUTO)
        .expect("auto item");
    assert_eq!(auto.source, "builtin");
}
