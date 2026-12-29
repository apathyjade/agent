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

    for (index, line) in manifest.lines().enumerate() {
        let key = line
            .split_once('=')
            .map(|(name, _)| name.trim())
            .unwrap_or_default();
        assert!(
            !banned.contains(&key),
            "Cargo.toml:{} still declares dependency {key}",
            index + 1
        );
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
    assert!(csp_line.contains("connect-src 'self' ipc: http://ipc.localhost"));
    assert!(!csp_line.contains("api.openai.com"));
    assert!(!csp_line.contains("http://localhost:1420"));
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
