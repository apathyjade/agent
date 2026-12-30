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
fn tauri_api_is_declared_as_runtime_dependency() {
    let manifest = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("frontend")
            .join("package.json"),
    )
    .expect("read frontend package.json");

    let deps_start = manifest
        .find("\"dependencies\": {")
        .expect("dependencies block");
    let dev_start = manifest
        .find("\"devDependencies\": {")
        .expect("devDependencies block");
    let deps_block = &manifest[deps_start..dev_start];
    let dev_block = &manifest[dev_start..];

    assert!(
        deps_block.contains("\"@tauri-apps/api\":"),
        "@tauri-apps/api should be a runtime dependency"
    );
    assert!(
        !dev_block.contains("\"@tauri-apps/api\":"),
        "@tauri-apps/api should not remain in devDependencies"
    );
}

#[test]
fn workspace_dependencies_follow_hygiene() {
    let root = workspace_root();
    let manifest =
        |relative: &str| std::fs::read_to_string(root.join(relative)).expect("read manifest");

    let core = manifest("crates/core/Cargo.toml");
    assert!(core.lines().all(|line| !line.starts_with("config =")));
    let error = manifest("crates/core/src/error.rs");
    assert!(!error.contains("Config("));
    assert!(!error.contains("config::ConfigError"));
    assert!(core.lines().any(|line| line.trim() == "reqwest = \"0.12\""));

    let agent = manifest("crates/agent/Cargo.toml");
    assert!(agent
        .lines()
        .any(|line| line.trim() == "reqwest = \"0.12\""));
    let agent_dev = agent
        .split("[dev-dependencies]")
        .nth(1)
        .expect("agent dev-dependencies");
    assert!(
        agent_dev
            .lines()
            .all(|line| !line.trim_start().starts_with("agent-core")),
        "agent should not redeclare agent-core as a dev-dependency"
    );

    let llm = manifest("crates/llm/Cargo.toml");
    let (llm_deps, llm_dev) = llm
        .split_once("[dev-dependencies]")
        .expect("llm dev-dependencies");
    assert!(llm_deps
        .lines()
        .all(|line| !line.trim_start().starts_with("uuid")));
    assert!(llm_dev
        .lines()
        .any(|line| line.trim() == "uuid = { version = \"1\", features = [\"v4\"] }"));

    let features = manifest("crates/features/Cargo.toml");
    assert!(
        features
            .lines()
            .any(|line| line.contains("reqwest")
                && line.contains("features = [\"json\", \"stream\"]"))
    );
    let api = manifest("crates/api/Cargo.toml");
    assert!(api
        .lines()
        .any(|line| line.contains("reqwest") && line.contains("features = [\"json\"]")));
    let runtime = manifest("crates/runtime/Cargo.toml");
    assert!(
        runtime
            .lines()
            .any(|line| line.contains("reqwest")
                && line.contains("features = [\"json\", \"stream\"]"))
    );

    for relative in [
        "crates/core/Cargo.toml",
        "crates/agent/Cargo.toml",
        "crates/features/Cargo.toml",
        "crates/api/Cargo.toml",
        "crates/runtime/Cargo.toml",
        "crates/llm/Cargo.toml",
    ] {
        let text = manifest(relative);
        assert!(
            !text
                .lines()
                .any(|line| line.contains("reqwest") && line.contains("blocking")),
            "{relative} still enables reqwest blocking"
        );
        assert!(
            !text
                .lines()
                .any(|line| line.contains("uuid =") && line.contains("serde")),
            "{relative} still enables uuid serde"
        );
    }

    for relative in ["crates/client/Cargo.toml", "crates/sdk/Cargo.toml"] {
        let text = manifest(relative);
        assert!(
            text.contains("thiserror = \"2\""),
            "{relative} should use thiserror 2"
        );
        assert!(
            !text.contains("thiserror = \"1\""),
            "{relative} still uses thiserror 1"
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
        "scripts/test-lib.mjs",
        "crates/desktop/tests.manifest",
        "crates/desktop/frontend/src/components/common/scopeLabels.ts",
        "crates/desktop/frontend/src/components/common/EmptyState.tsx",
        "crates/desktop/frontend/src/components/common/__tests__/EmptyState.test.tsx",
        "crates/desktop/frontend/src/components/management/VersionCompareDialog.tsx",
        "crates/desktop/frontend/src/components/management/VersionTimeline.tsx",
        "crates/desktop/frontend/src/components/session/SessionConfigPanel.tsx",
        "crates/desktop/frontend/src/components/settings/SettingsModal.tsx",
        "crates/desktop/frontend/src/components/settings/__tests__/SettingsModal.test.tsx",
        "crates/desktop/frontend/src/components/settings/ThemeToggle.tsx",
        "crates/desktop/frontend/src/components/settings/__tests__/ThemeToggle.test.tsx",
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
    assert!(
        !gitignore.contains(".playwright-cli"),
        ".gitignore should not keep stale .playwright-cli/"
    );

    let no_comments = std::fs::read_to_string(root.join("scripts/check-no-comments.mjs"))
        .expect("read check-no-comments.mjs");
    assert!(
        !no_comments.contains(".playwright-cli"),
        "check-no-comments.mjs should not skip stale .playwright-cli"
    );

    let tsconfig = std::fs::read_to_string(root.join("crates/desktop/frontend/tsconfig.json"))
        .expect("read tsconfig.json");
    assert!(
        !tsconfig.contains("\"exclude\"") && !tsconfig.contains("components/__tests__"),
        "tsconfig.json still carries stale exclude"
    );
}
