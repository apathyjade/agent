//! 结构红线：这些约束一旦破了，Phase B 就无法进行。

fn manifest(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    std::fs::read_to_string(root.join("crates").join(name).join("Cargo.toml")).unwrap()
}

fn dependencies(name: &str) -> Vec<String> {
    let text = manifest(name);
    let mut deps = Vec::new();
    let mut in_deps = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_deps = t == "[dependencies]" || t.starts_with("[target");
        } else if in_deps && !t.is_empty() && !t.starts_with('#') {
            if let Some(key) = t.split('=').next() {
                deps.push(key.trim().trim_matches('"').to_string());
            }
        }
    }
    deps
}

#[test]
fn only_desktop_may_depend_on_tauri() {
    for name in [
        "protocol", "core", "runtime", "llm", "agent", "features", "api", "client", "server",
    ] {
        for dep in dependencies(name) {
            assert!(
                dep != "tauri" && !dep.starts_with("tauri-"),
                "crate `{name}` 不得依赖 tauri，发现 '{dep}'"
            );
        }
    }
}

#[test]
fn protocol_has_no_project_dependencies() {
    let deps = dependencies("protocol");
    for dep in &deps {
        assert!(
            !dep.starts_with("agent-") && !dep.starts_with("agent_"),
            "agent-protocol 不得依赖项目内 crate，发现 '{dep}'"
        );
    }
}
