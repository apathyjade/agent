#![allow(clippy::disallowed_methods)]

use agent_runtime::project_env::ProjectDetector;
use agent_runtime::toolchain::RuntimeType;

fn create_temp_dir(name: &str) -> (std::path::PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("Failed to create temp dir");
    let path = dir.path().join(name);
    std::fs::create_dir_all(&path).expect("Failed to create subdirectory");
    (path, dir)
}

#[tokio::test]
async fn test_parse_nvmrc() {
    let (dir, _guard) = create_temp_dir("test_nvmrc");
    std::fs::write(dir.join(".nvmrc"), "20\n").unwrap();

    let result = ProjectDetector::scan(&dir).await;
    assert!(result.is_ok());
    let scan = result.unwrap();
    assert!(!scan.requirements.is_empty(), "Should detect .nvmrc");
    let has_node = scan
        .requirements
        .iter()
        .any(|r| r.runtime_type == RuntimeType::Node);
    assert!(has_node, "Should detect Node requirement");
}

#[tokio::test]
async fn test_parse_python_version() {
    let (dir, _guard) = create_temp_dir("test_python_version");
    std::fs::write(dir.join(".python-version"), "3.12.8\n").unwrap();

    let result = ProjectDetector::scan(&dir).await;
    assert!(result.is_ok());
    let scan = result.unwrap();
    let has_python = scan
        .requirements
        .iter()
        .any(|r| r.runtime_type == RuntimeType::Python);
    assert!(has_python, "Should detect Python requirement");
}

#[tokio::test]
async fn test_parse_runtime_version_file() {
    let (dir, _guard) = create_temp_dir("test_runtime_version");
    std::fs::write(
        dir.join(".runtime-version"),
        "version: 1\nruntimes:\n  node: \"20.18.3\"\n  python: \"3.12.8\"\n",
    )
    .unwrap();

    let result = ProjectDetector::scan(&dir).await;
    assert!(result.is_ok());
    let scan = result.unwrap();
    assert_eq!(scan.requirements.len(), 2, "Should detect 2 requirements");
}

#[tokio::test]
async fn test_parse_go_mod() {
    let (dir, _guard) = create_temp_dir("test_go_mod");
    std::fs::write(dir.join("go.mod"), "module example.com/foo\ngo 1.22.4\n").unwrap();

    let result = ProjectDetector::scan(&dir).await;
    assert!(result.is_ok());
    let scan = result.unwrap();
    let has_go = scan
        .requirements
        .iter()
        .any(|r| r.runtime_type == RuntimeType::Go);
    assert!(has_go, "Should detect Go requirement");
}

#[tokio::test]
async fn test_parse_package_json_engines() {
    let (dir, _guard) = create_temp_dir("test_package_json");
    std::fs::write(dir.join("package.json"), r#"{"engines": {"node": ">=18"}}"#).unwrap();

    let result = ProjectDetector::scan(&dir).await;
    assert!(result.is_ok());
    let scan = result.unwrap();
    let has_node = scan
        .requirements
        .iter()
        .any(|r| r.runtime_type == RuntimeType::Node);
    assert!(has_node, "Should detect Node from package.json engines");
}

#[tokio::test]
async fn test_scan_empty_directory() {
    let (dir, _guard) = create_temp_dir("test_empty_dir");

    let result = ProjectDetector::scan(&dir).await;
    assert!(result.is_ok());
    let scan = result.unwrap();
    assert!(
        scan.requirements.is_empty(),
        "Empty dir should have no requirements"
    );
}

#[tokio::test]
async fn test_cargo_toml_implies_rust() {
    let (dir, _guard) = create_temp_dir("test_cargo");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"test\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let result = ProjectDetector::scan(&dir).await;
    assert!(result.is_ok());
    let scan = result.unwrap();
    let has_rust = scan
        .requirements
        .iter()
        .any(|r| r.runtime_type == RuntimeType::Rust);
    assert!(has_rust, "Cargo.toml should imply Rust requirement");
}

#[test]
fn test_runtime_version_file_parse_and_requirements() {
    use agent_runtime::project_env::RuntimeVersionFile;

    let content = r#"
version: 1
runtimes:
  node: "20.18.3"
  python: "3.12.x"
  unknown: "1.0"
aliases:
  node: "my-node"
env:
  NODE_ENV: "development"
hooks:
  post_checkout:
    - "npm install"
"#;
    let file = RuntimeVersionFile::parse(content).expect("parse runtime version file");
    assert_eq!(file.version, 1);
    assert_eq!(
        file.aliases.get("node").map(String::as_str),
        Some("my-node")
    );
    assert_eq!(
        file.env.get("NODE_ENV").map(String::as_str),
        Some("development")
    );
    assert_eq!(file.hooks.post_checkout, vec!["npm install".to_string()]);

    let requirements = file.to_requirements();
    assert_eq!(requirements.len(), 2);
    assert!(requirements
        .iter()
        .all(|r| r.source_file == ".runtime-version"));
    assert!(requirements
        .iter()
        .any(|r| r.runtime_type == RuntimeType::Node && r.version_spec == "20.18.3"));
    assert!(requirements
        .iter()
        .any(|r| r.runtime_type == RuntimeType::Python && r.version_spec == "3.12.x"));
}

#[test]
fn test_runtime_version_file_rejects_invalid_version() {
    use agent_runtime::project_env::RuntimeVersionFile;

    let err = RuntimeVersionFile::parse("version: 2\nruntimes:\n  node: \"20\"\n")
        .expect_err("version 2 should fail");
    assert!(matches!(err, agent_core::error::AppError::InvalidInput(_)));
    assert!(RuntimeVersionFile::parse("not: [valid").is_err());
}

#[test]
fn test_runtime_version_file_yaml_roundtrip() {
    use agent_runtime::project_env::RuntimeVersionFile;

    let content = "version: 1\nruntimes:\n  node: \"20\"\n";
    let file = RuntimeVersionFile::parse(content).expect("parse");
    let yaml = file.to_yaml().expect("serialize");
    assert!(yaml.contains("version: 1"));
    assert!(yaml.contains("runtimes:"));
    let parsed = RuntimeVersionFile::parse(&yaml).expect("reparse");
    assert_eq!(parsed.runtimes.get("node").map(String::as_str), Some("20"));
}

#[test]
fn test_write_version_file_creates_and_updates() {
    use agent_runtime::project_env::{service, RuntimeVersionFile};

    let (dir, _guard) = create_temp_dir("write_runtime_version");
    std::fs::write(dir.join(".nvmrc"), "20\n").unwrap();

    let first = service::write_version_file(&dir).expect("create runtime version file");
    assert!(first.created);
    assert_eq!(first.runtimes.get("node").map(String::as_str), Some("20"));
    let content = std::fs::read_to_string(dir.join(".runtime-version")).unwrap();
    assert!(content.contains("version: 1"));
    let parsed = RuntimeVersionFile::parse(&content).expect("parse generated file");
    assert_eq!(parsed.runtimes.get("node").map(String::as_str), Some("20"));

    std::fs::write(
        dir.join(".runtime-version"),
        "version: 1\nruntimes:\n  node: \"18\"\n  go: \"1.22.4\"\naliases:\n  node: \"my-node\"\nenv:\n  NODE_ENV: \"development\"\nhooks:\n  post_checkout:\n    - \"npm install\"\n",
    )
    .unwrap();
    std::fs::write(dir.join(".python-version"), "3.12.8\n").unwrap();

    let second = service::write_version_file(&dir).expect("update runtime version file");
    assert!(!second.created);
    assert_eq!(second.runtimes.get("node").map(String::as_str), Some("20"));
    assert_eq!(
        second.runtimes.get("python").map(String::as_str),
        Some("3.12.8")
    );
    assert_eq!(
        second.runtimes.get("go").map(String::as_str),
        Some("1.22.4")
    );
    let updated = RuntimeVersionFile::parse(&second.content).expect("parse updated file");
    assert_eq!(
        updated.aliases.get("node").map(String::as_str),
        Some("my-node")
    );
    assert_eq!(
        updated.env.get("NODE_ENV").map(String::as_str),
        Some("development")
    );
    assert_eq!(updated.hooks.post_checkout, vec!["npm install".to_string()]);
}
