use std::sync::Arc;

use agent_core::db::models::Session;
use agent_core::db::repository::Database;
use agent_features::persona::{
    CreatePersonaParams, PersonaInfo, PersonaManager, PersonaResolution,
};
use tokio::sync::Mutex;

fn persona_params(name: &str, title: &str, system_prompt: &str) -> CreatePersonaParams {
    CreatePersonaParams {
        name: name.to_string(),
        title: Some(title.to_string()),
        emoji: None,
        description: None,
        system_prompt: system_prompt.to_string(),
        temperature: None,
        response_style: None,
        model_provider: None,
        model_name: None,
        is_default: Some(false),
    }
}

fn session_with_persona(id: &str, persona_id: Option<&str>, updated_at: &str) -> Session {
    Session {
        id: id.to_string(),
        title: "t".to_string(),
        model_id: "model-x".to_string(),
        provider: "p".to_string(),
        system_prompt: None,
        persona_id: persona_id.map(str::to_string),
        config: None,
        title_source: "manual".to_string(),
        archived: false,
        created_at: "2026-01-01T00:00:00Z".to_string(),
        updated_at: updated_at.to_string(),
        mode: "chat".to_string(),
        project_id: None,
        parent_session_id: None,
        agent_id: None,
        kind: "primary".to_string(),
        task_mode: "auto".to_string(),
        subagent_brief: None,
        base_branch: None,
        base_commit: None,
        branch: None,
        worktree_path: None,
        linked_mcp_servers: Vec::new(),
    }
}

fn manager_with_db() -> (Arc<Mutex<Database>>, PersonaManager) {
    let db = Arc::new(Mutex::new(Database::new_test().expect("in-memory db")));
    let manager = PersonaManager::new(db.clone());
    (db, manager)
}

fn resolved_name(resolution: PersonaResolution) -> Option<String> {
    match resolution {
        PersonaResolution::Manual(p)
        | PersonaResolution::Auto(p)
        | PersonaResolution::Default(p) => Some(p.name),
        PersonaResolution::None => None,
    }
}

#[tokio::test]
async fn detect_reads_cargo_manifest_and_selects_rust_persona() {
    let (_db, manager) = manager_with_db();
    let rust: PersonaInfo = manager
        .create(persona_params("RustDev", "Rust 开发者", "专注 Rust 后端"))
        .await
        .expect("rust persona");
    manager
        .create(persona_params(
            "WebDev",
            "TypeScript 前端开发者",
            "专注 React",
        ))
        .await
        .expect("web persona");
    manager
        .create(persona_params("Arch", "系统架构师", "负责架构设计"))
        .await
        .expect("arch persona");

    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    )
    .expect("write manifest");

    let path = dir.path().to_string_lossy().to_string();
    let resolution = manager.resolve("帮我看看", Some(&path), None).await;
    assert_eq!(resolved_name(resolution), Some(rust.name));
}

#[tokio::test]
async fn detect_reads_package_manifest_and_requires_clear_winner() {
    let (_db, manager) = manager_with_db();
    manager
        .create(persona_params("RustDev", "Rust 开发者", "专注 Rust"))
        .await
        .expect("rust persona");
    let web = manager
        .create(persona_params(
            "WebDev",
            "TypeScript 前端开发者",
            "专注 React",
        ))
        .await
        .expect("web persona");
    manager
        .create(persona_params(
            "FrontEnd",
            "Frontend 工程师",
            "TypeScript React",
        ))
        .await
        .expect("frontend persona");

    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("package.json"),
        r#"{"name":"demo","dependencies":{"react":"18.0.0"},"devDependencies":{"typescript":"5.0.0"}}"#,
    )
    .expect("write manifest");

    let path = dir.path().to_string_lossy().to_string();
    let detection = manager.detect_for_project(&path).await.expect("detect");
    assert!(
        detection.is_none(),
        "两个后端/前端候选得分接近时不应强行自动选择"
    );
    let resolution = manager.resolve("帮我看看", Some(&path), None).await;
    assert_eq!(resolved_name(resolution), None);

    std::fs::remove_file(dir.path().join("package.json")).expect("remove");
    let only_web = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        only_web.path().join("package.json"),
        r#"{"name":"demo","devDependencies":{"typescript":"5.0.0"}}"#,
    )
    .expect("write manifest");
    let only_web_path = only_web.path().to_string_lossy().to_string();
    let picked = manager
        .detect_for_project(&only_web_path)
        .await
        .expect("detect")
        .map(|p| p.name);
    assert!(picked == Some(web.name.clone()) || picked == Some("FrontEnd".to_string()));
    let _ = web;
}

#[tokio::test]
async fn resolve_prefers_project_binding_with_auto_select() {
    let (_db, manager) = manager_with_db();
    let bound_primary = manager
        .create(persona_params("BoundPrimary", "Rust 开发者", "专注 Rust"))
        .await
        .expect("primary");
    let bound_secondary = manager
        .create(persona_params(
            "BoundSecondary",
            "Rust 架构师",
            "专注 Rust 架构",
        ))
        .await
        .expect("secondary");
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    )
    .expect("write manifest");
    let path = dir.path().to_string_lossy().to_string();

    manager
        .bind_project(&bound_secondary.id, &path, false)
        .await
        .expect("bind secondary");
    manager
        .bind_project(&bound_primary.id, &path, true)
        .await
        .expect("bind primary");

    let resolution = manager.resolve("帮我看看", Some(&path), None).await;
    assert_eq!(resolved_name(resolution), Some(bound_primary.name));
    let _ = bound_secondary;
}

#[tokio::test]
async fn resolve_falls_back_to_recent_persona_when_no_default() {
    let (db, manager) = manager_with_db();
    let frequent = manager
        .create(persona_params("Frequent", "Rust 开发者", "专注 Rust"))
        .await
        .expect("frequent");
    let rare = manager
        .create(persona_params("Rare", "TypeScript 开发者", "专注前端"))
        .await
        .expect("rare");

    {
        let db = db.lock().await;
        db.create_session(&session_with_persona(
            "s1",
            Some(&frequent.id),
            "2026-01-01T00:00:00Z",
        ))
        .expect("s1");
        db.create_session(&session_with_persona(
            "s2",
            Some(&frequent.id),
            "2026-01-02T00:00:00Z",
        ))
        .expect("s2");
        db.create_session(&session_with_persona(
            "s3",
            Some(&rare.id),
            "2026-01-03T00:00:00Z",
        ))
        .expect("s3");
    }

    let resolution = manager.resolve("帮我看看", None, None).await;
    assert_eq!(resolved_name(resolution), Some(frequent.name));
    let _ = rare;
}
