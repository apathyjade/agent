#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read src dir") {
        let entry = entry.expect("read dir entry");
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn code_part(line: &str) -> &str {
    match line.find("//") {
        Some(index) => &line[..index],
        None => line,
    }
}

#[test]
fn desktop_never_references_app_state() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&src, &mut files);
    assert!(
        !files.is_empty(),
        "no rust sources found under {}",
        src.display()
    );

    for file in files {
        let source = std::fs::read_to_string(&file).expect("read rust source");
        for (index, line) in source.lines().enumerate() {
            let code = code_part(line);
            for banned in ["AppState", "TauriEventSink"] {
                assert!(
                    !code.contains(banned),
                    "{}:{} still references {banned}",
                    file.display(),
                    index + 1
                );
            }
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn desktop_sources_do_not_reference_backend_crates() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&src, &mut files);

    let banned = [
        "agent_api",
        "agent_core",
        "agent_runtime",
        "agent_llm",
        "agent_engine",
        "agent_features",
        "tauri_plugin_shell",
        "clap::",
        "schemars",
        "rig_tools",
        "rig::",
        "config::",
        "libc::",
    ];

    for file in files {
        let source = std::fs::read_to_string(&file).expect("read rust source");
        for (index, line) in source.lines().enumerate() {
            let code = code_part(line);
            for token in banned {
                assert!(
                    !code.contains(token),
                    "{}:{} still references {token}",
                    file.display(),
                    index + 1
                );
            }
        }
    }
}

fn dependency_table_name(section: &str) -> Option<String> {
    let section = section.trim();
    for prefix in ["dependencies.", "dev-dependencies.", "build-dependencies."] {
        if let Some(name) = section.strip_prefix(prefix) {
            if !name.is_empty() {
                return Some(name.trim_matches('"').to_string());
            }
        }
    }
    for marker in [
        ".dependencies.",
        ".dev-dependencies.",
        ".build-dependencies.",
    ] {
        if let Some((_, name)) = section.split_once(marker) {
            if !name.is_empty() {
                return Some(name.trim_matches('"').to_string());
            }
        }
    }
    None
}

fn is_dependency_section(section: &str) -> bool {
    let section = section.trim();
    if ["dependencies", "dev-dependencies", "build-dependencies"].contains(&section) {
        return true;
    }
    if section.ends_with(".dependencies")
        || section.ends_with(".dev-dependencies")
        || section.ends_with(".build-dependencies")
    {
        return true;
    }
    dependency_table_name(section).is_some()
}

#[test]
fn desktop_manifest_does_not_depend_on_backend_crates() {
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
            .expect("read desktop Cargo.toml");

    let banned = [
        "agent-api",
        "agent-core",
        "agent-runtime",
        "agent-llm",
        "agent-engine",
        "agent-features",
        "tauri-plugin-shell",
        "clap",
        "schemars",
        "rig",
        "rig-tools",
        "config",
        "libc",
        "tempfile",
    ];

    let mut section = String::new();
    for (index, line) in manifest.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(inner) = trimmed
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            section = inner.trim().to_string();
            if let Some(name) = dependency_table_name(&section) {
                assert!(
                    !banned.contains(&name.as_str()),
                    "Cargo.toml:{} still declares dependency {name}",
                    index + 1
                );
            }
            continue;
        }
        if !is_dependency_section(&section) {
            continue;
        }
        if let Some((left, _)) = line.split_once('=') {
            let raw = left.trim().trim_matches('"');
            let name = raw.split('.').next().unwrap_or(raw).trim_matches('"');
            assert!(
                !banned.contains(&name),
                "Cargo.toml:{} still declares dependency {name}",
                index + 1
            );
        }
    }
}

#[test]
fn desktop_csp_only_allows_ipc() {
    let config =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json"))
            .expect("read tauri.conf.json");
    let csp_line = config
        .lines()
        .find(|line| line.contains("\"csp\""))
        .expect("csp line");
    let value = csp_line
        .split_once(':')
        .map(|(_, rest)| rest.trim().trim_end_matches(','))
        .expect("csp value");
    let csp = value.trim_matches('"');
    let connect = csp
        .split(';')
        .map(str::trim)
        .find(|directive| directive.starts_with("connect-src "))
        .expect("connect-src directive");
    let mut sources: Vec<&str> = connect.split_whitespace().skip(1).collect();
    sources.sort_unstable();
    assert_eq!(sources, ["'self'", "http://ipc.localhost", "ipc:"]);
    assert!(!csp.contains("api.openai.com"));
    assert!(!csp.contains("http://localhost:1420"));
}

#[test]
fn unused_frontend_dependencies_are_removed() {
    let manifest = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("frontend")
            .join("package.json"),
    )
    .expect("read frontend package.json");

    let banned = [
        "\"react-syntax-highlighter\":",
        "\"@types/react-syntax-highlighter\":",
        "\"styled-components\":",
        "\"express\":",
        "\"@testing-library/jest-dom\":",
        "\"playwright\":",
    ];
    for package in banned {
        assert!(
            !manifest.contains(package),
            "package.json still declares {package}"
        );
    }
}

#[test]
fn removed_scripts_fixtures_and_logs_are_gone() {
    let root = workspace_root();
    let gone = [
        "scripts/rewrite-crate-paths.mjs",
        "scripts/check-comment-language.mjs",
        "scripts/check-ipc-docs.mjs",
        "crates/desktop/frontend/src/components/common/scopeLabels.ts",
        "crates/desktop/frontend/src/api/__tests__",
        "gen/schemas/acl-manifests.json",
        "gen/schemas/capabilities.json",
        "gen/schemas/desktop-schema.json",
        "gen/schemas/windows-schema.json",
        "crates/desktop/tests/fixtures/intent_decomposition_eval.json",
        "crates/desktop/tests/fixtures/intent_routing_eval.json",
        "crates/desktop/crash.log",
        "crates/desktop/crash2.log",
        "crates/desktop/tauri_err.log",
        "crates/desktop/tauri_out.log",
        "crates/desktop/src/app/cli",
        "crates/desktop/tests/toolchain_cli_tests.rs",
        "crates/desktop/tests/llm_tests.rs",
        "crates/desktop/tests/tool_convert.rs",
        "crates/desktop/tests/tool_registry.rs",
        "crates/desktop/tests/project_detector_tests.rs",
        "crates/desktop/tests/toolchain_tests.rs",
    ];
    for relative in gone {
        assert!(
            !root.join(relative).exists(),
            "{relative} should have been removed"
        );
    }

    let moved = [
        "crates/llm/tests/llm_tests.rs",
        "crates/agent/tests/tool_convert.rs",
        "crates/agent/tests/tool_registry.rs",
        "crates/runtime/tests/project_detector_tests.rs",
        "crates/runtime/tests/toolchain_tests.rs",
    ];
    for relative in moved {
        assert!(
            root.join(relative).is_file(),
            "{relative} should exist after migration"
        );
    }
}

#[test]
fn desktop_registers_only_rpc_and_window_commands() {
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"))
        .expect("read main.rs");

    let start = main.find("generate_handler![").expect("handler list");
    let end = main[start..].find("])").expect("handler list end") + start;
    let handlers = &main[start..end];

    assert!(handlers.contains("commands::rpc"));
    assert!(handlers.contains("commands::window::set_window_position"));
    assert_eq!(
        handlers.matches("commands::").count(),
        2,
        "unexpected command registrations:\n{handlers}"
    );
}

#[test]
fn workspace_configs_match_current_layout() {
    let root = workspace_root();

    let ci =
        std::fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("read ci workflow");
    let ci_lines: Vec<&str> = ci.lines().collect();
    let mut pnpm_setups = 0;
    for (index, line) in ci_lines.iter().enumerate() {
        if line.contains("uses: pnpm/action-setup@v4") {
            pnpm_setups += 1;
            let end = (index + 4).min(ci_lines.len());
            assert!(
                ci_lines[index..end]
                    .iter()
                    .any(|candidate| candidate.trim_start().starts_with("version:")),
                "ci.yml:{} pnpm/action-setup is missing version",
                index + 1
            );
        }
    }
    assert_eq!(pnpm_setups, 2, "expected both jobs to install pnpm");

    let dependabot =
        std::fs::read_to_string(root.join(".github/dependabot.yml")).expect("read dependabot");
    let dependabot_lines: Vec<&str> = dependabot.lines().collect();
    let cargo_index = dependabot_lines
        .iter()
        .position(|line| line.contains("package-ecosystem: cargo"))
        .expect("cargo ecosystem");
    assert!(
        dependabot_lines[cargo_index..(cargo_index + 4).min(dependabot_lines.len())]
            .iter()
            .any(|line| line.trim() == "directory: '/'"),
        "dependabot cargo directory should point at workspace root"
    );

    let launch =
        std::fs::read_to_string(root.join(".vscode/launch.json")).expect("read launch config");
    assert!(
        launch.contains("\"program\": \"${workspaceFolder}/target/debug/agent.exe\""),
        "MSVC launch program should point at workspace target"
    );
    assert!(
        !launch.contains("crates/desktop/target"),
        "MSVC launch program still points at crate-local target"
    );

    let gitignore = std::fs::read_to_string(root.join(".gitignore")).expect("read .gitignore");
    assert!(
        gitignore.lines().any(|line| line.trim() == "/gen/"),
        ".gitignore should ignore root /gen/"
    );

    let tsconfig = std::fs::read_to_string(root.join("crates/desktop/frontend/tsconfig.json"))
        .expect("read tsconfig.json");
    assert!(
        !tsconfig.contains("\"exclude\"") && !tsconfig.contains("components/__tests__"),
        "tsconfig.json still carries stale exclude"
    );
}
