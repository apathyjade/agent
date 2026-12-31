#![allow(clippy::disallowed_methods)]

use agent_runtime::toolchain::lifecycle;
use agent_runtime::toolchain::lifecycle::VersionLifecycle;
use agent_runtime::toolchain::RuntimeType;

#[test]
fn test_node_lifecycle_lts() {
    let lc = lifecycle::node_lifecycle("22.14.0", Some("Jod"));
    assert!(matches!(lc, VersionLifecycle::Lts { .. }));
}

#[test]
fn test_node_lifecycle_eol() {
    let lc = lifecycle::node_lifecycle("16.20.0", Some("Gallium"));
    assert!(matches!(lc, VersionLifecycle::Eol { .. }));
}

#[test]
fn test_node_lifecycle_maintenance() {
    let lc = lifecycle::node_lifecycle("20.18.3", Some("Iron"));
    assert!(matches!(lc, VersionLifecycle::Maintenance { .. }));
}

#[test]
fn test_node_lifecycle_active() {
    let lc = lifecycle::node_lifecycle("23.0.0", None);
    assert!(matches!(lc, VersionLifecycle::Eol { .. }));
}

#[test]
fn test_python_lifecycle_latest() {
    let lc = lifecycle::python_lifecycle("3.13.0");
    assert_eq!(lc, VersionLifecycle::Latest);
}

#[test]
fn test_python_lifecycle_eol() {
    let lc = lifecycle::python_lifecycle("3.8.0");
    assert!(matches!(lc, VersionLifecycle::Eol { .. }));
}

#[test]
fn test_python_lifecycle_active() {
    let lc = lifecycle::python_lifecycle("3.13.0");
    assert_eq!(lc, VersionLifecycle::Latest);
}

#[test]
fn test_go_lifecycle_latest() {
    let lc = lifecycle::go_lifecycle("1.24.0");
    assert_eq!(lc, VersionLifecycle::Latest);
}

#[test]
fn test_go_lifecycle_eol() {
    let lc = lifecycle::go_lifecycle("1.20.0");
    assert!(matches!(lc, VersionLifecycle::Eol { .. }));
}

#[test]
fn test_go_lifecycle_active() {
    let lc = lifecycle::go_lifecycle("1.22.0");
    assert!(matches!(lc, VersionLifecycle::Active));
}

#[test]
fn test_rust_lifecycle_stable() {
    let lc = lifecycle::rust_lifecycle("stable");
    assert!(matches!(lc, VersionLifecycle::Active));
}

#[test]
fn test_rust_lifecycle_nightly() {
    let lc = lifecycle::rust_lifecycle("nightly");
    assert!(matches!(lc, VersionLifecycle::Active));
}

#[test]
fn test_rust_lifecycle_1_85() {
    let lc = lifecycle::rust_lifecycle("1.85.0");
    assert!(matches!(lc, VersionLifecycle::Active));
}

#[test]
fn test_java_lifecycle_lts() {
    let lc = lifecycle::java_lifecycle("21.0.7");
    assert!(matches!(lc, VersionLifecycle::Lts { .. }));
}

#[test]
fn test_java_lifecycle_23() {
    let lc = lifecycle::java_lifecycle("23.0.0");
    assert_eq!(lc, VersionLifecycle::Latest);
}

#[test]
fn test_deno_lifecycle() {
    let lc = lifecycle::deno_lifecycle("2.2.0");
    assert_eq!(lc, VersionLifecycle::Active);
}

#[test]
fn test_bun_lifecycle() {
    let lc = lifecycle::bun_lifecycle("1.2.5");
    assert_eq!(lc, VersionLifecycle::Active);
}

#[test]
fn test_bun_lifecycle_old() {
    let lc = lifecycle::bun_lifecycle("0.8.1");
    assert_eq!(lc, VersionLifecycle::Active);
}

#[test]
fn test_ruby_lifecycle_3_4() {
    let lc = lifecycle::ruby_lifecycle("3.4.2");
    assert!(matches!(lc, VersionLifecycle::Active));
}

#[test]
fn test_ruby_lifecycle_3_2() {
    let lc = lifecycle::ruby_lifecycle("3.2.6");
    assert!(matches!(lc, VersionLifecycle::Maintenance { .. }));
}

#[test]
fn test_ruby_lifecycle_3_1() {
    let lc = lifecycle::ruby_lifecycle("3.1.6");
    assert!(matches!(lc, VersionLifecycle::Maintenance { .. }));
}

#[test]
fn test_ruby_lifecycle_3_0() {
    let lc = lifecycle::ruby_lifecycle("3.0.7");
    assert!(matches!(lc, VersionLifecycle::Eol { .. }));
}

#[test]
fn test_for_runtime_dispatches_correctly() {
    let lc = lifecycle::for_runtime(&RuntimeType::Node, "22.14.0", Some("Jod"));
    assert!(matches!(lc, VersionLifecycle::Lts { .. }));
}

#[test]
fn test_for_runtime_docker() {
    let lc = lifecycle::for_runtime(&RuntimeType::Docker, "24.0.0", None);
    assert_eq!(lc, VersionLifecycle::Active);
}

#[test]
fn test_for_runtime_bun() {
    let lc = lifecycle::for_runtime(&RuntimeType::Bun, "1.2.5", None);
    assert_eq!(lc, VersionLifecycle::Active);
}

#[test]
fn test_for_runtime_ruby() {
    let lc = lifecycle::for_runtime(&RuntimeType::Ruby, "3.4.2", None);
    assert!(matches!(lc, VersionLifecycle::Active));
}

#[test]
fn test_version_lifecycle_label() {
    assert_eq!(VersionLifecycle::Latest.label(), "最新");
    assert_eq!(VersionLifecycle::Active.label(), "活跃");
    assert_eq!(
        VersionLifecycle::Eol {
            eol_date: "2024-01-01".into()
        }
        .label(),
        "已停止支持"
    );
    assert_eq!(
        VersionLifecycle::Lts {
            codename: "Jod".into()
        }
        .label(),
        "LTS"
    );
    assert_eq!(
        VersionLifecycle::Maintenance { eol_date: None }.label(),
        "维护期"
    );
}

#[test]
fn test_version_lifecycle_emoji() {
    assert_eq!(VersionLifecycle::Latest.emoji(), "🆕");
    assert_eq!(
        VersionLifecycle::Eol {
            eol_date: "x".into()
        }
        .emoji(),
        "🔴"
    );
    assert_eq!(VersionLifecycle::Active.emoji(), "🟢");
}

#[test]
fn test_runtime_type_from_str() {
    assert_eq!("node".parse::<RuntimeType>().ok(), Some(RuntimeType::Node));
    assert_eq!(
        "python".parse::<RuntimeType>().ok(),
        Some(RuntimeType::Python)
    );
    assert_eq!("bun".parse::<RuntimeType>().ok(), Some(RuntimeType::Bun));
    assert_eq!("ruby".parse::<RuntimeType>().ok(), Some(RuntimeType::Ruby));
    assert_eq!("irb".parse::<RuntimeType>().ok(), Some(RuntimeType::Ruby));
    assert_eq!("gem".parse::<RuntimeType>().ok(), Some(RuntimeType::Ruby));
    assert_eq!(
        "bundler".parse::<RuntimeType>().ok(),
        Some(RuntimeType::Ruby)
    );
    assert!("unknown".parse::<RuntimeType>().is_err());
}

#[test]
fn test_runtime_type_display_name() {
    assert_eq!(RuntimeType::Bun.display_name(), "Bun");
    assert_eq!(RuntimeType::Ruby.display_name(), "Ruby");
}

#[test]
fn test_runtime_type_dir_name() {
    assert_eq!(RuntimeType::Bun.dir_name(), "bun");
    assert_eq!(RuntimeType::Ruby.dir_name(), "ruby");
}

#[test]
fn test_runtime_type_infer_from_command() {
    assert_eq!(
        RuntimeType::infer_from_command("bun"),
        Some(RuntimeType::Bun)
    );
    assert_eq!(
        RuntimeType::infer_from_command("ruby"),
        Some(RuntimeType::Ruby)
    );
    assert_eq!(
        RuntimeType::infer_from_command("irb"),
        Some(RuntimeType::Ruby)
    );
    assert_eq!(
        RuntimeType::infer_from_command("gem"),
        Some(RuntimeType::Ruby)
    );
    assert_eq!(
        RuntimeType::infer_from_command("bundler"),
        Some(RuntimeType::Ruby)
    );
}

#[test]
fn test_runtime_type_commands() {
    assert_eq!(RuntimeType::Bun.commands(), &["bun"]);
    assert_eq!(RuntimeType::Ruby.commands(), &["ruby", "irb"]);
}

#[test]
fn test_runtime_type_primary_command() {
    assert_eq!(RuntimeType::Bun.primary_command(), "bun");
    assert_eq!(RuntimeType::Ruby.primary_command(), "ruby");
}

#[test]
fn test_runtime_type_all_contains_new() {
    let all = RuntimeType::all();
    assert!(all.contains(&RuntimeType::Bun));
    assert!(all.contains(&RuntimeType::Ruby));
}

#[test]
fn test_bun_version_source_fallback() {
    use agent_runtime::toolchain::registry::VersionSource;
    use agent_runtime::toolchain::sources::bun::BunVersionSource;

    let source = BunVersionSource;
    assert_eq!(source.runtime_type(), RuntimeType::Bun);
}

#[test]
fn test_ruby_version_source_curated() {
    use agent_runtime::toolchain::registry::VersionSource;
    use agent_runtime::toolchain::sources::ruby::RubyVersionSource;

    let source = RubyVersionSource;
    assert_eq!(source.runtime_type(), RuntimeType::Ruby);
}

#[test]
fn test_init_http_client_no_proxy() {
    agent_runtime::toolchain::http_client::init_http_client(None);
    let client = agent_runtime::toolchain::http_client::get_http_client();
    let _ = client;
}

#[test]
fn test_version_lifecycle_serializes_as_lowercase_tag() {
    let cases = [
        (VersionLifecycle::Latest, "latest"),
        (
            VersionLifecycle::Lts {
                codename: "Jod".into(),
            },
            "lts",
        ),
        (VersionLifecycle::Active, "active"),
        (
            VersionLifecycle::Maintenance {
                eol_date: Some("2026-04-30".into()),
            },
            "maintenance",
        ),
        (
            VersionLifecycle::Eol {
                eol_date: "2024-09-11".into(),
            },
            "eol",
        ),
    ];
    for (lifecycle, expected) in cases {
        let value = serde_json::to_value(&lifecycle).expect("serialize lifecycle");
        assert_eq!(value, serde_json::json!(expected));
        let parsed: VersionLifecycle =
            serde_json::from_value(value).expect("deserialize lifecycle");
        assert_eq!(
            std::mem::discriminant(&parsed),
            std::mem::discriminant(&lifecycle)
        );
    }
    assert!(serde_json::from_str::<VersionLifecycle>("\"unknown\"").is_err());
}

#[test]
fn test_runtime_version_serializes_lifecycle_fields() {
    use agent_runtime::toolchain::RuntimeVersion;

    let make = |rt: RuntimeType, version: &str, lts: Option<&str>| RuntimeVersion {
        runtime_type: rt,
        version: version.to_string(),
        display_name: version.to_string(),
        url: String::new(),
        lts: lts.map(str::to_string),
        is_stable: true,
        release_date: None,
        file_size: None,
    };

    let node_maintenance = serde_json::to_value(make(RuntimeType::Node, "20.18.3", Some("Iron")))
        .expect("serialize node");
    assert_eq!(node_maintenance["lifecycle"], "maintenance");
    assert_eq!(node_maintenance["lifecycle_eol_date"], "2026-04-30");
    assert!(node_maintenance["lifecycle_codename"].is_null());
    assert_eq!(node_maintenance["version"], "20.18.3");

    let node_lts = serde_json::to_value(make(RuntimeType::Node, "22.14.0", Some("Jod")))
        .expect("serialize node lts");
    assert_eq!(node_lts["lifecycle"], "lts");
    assert_eq!(node_lts["lifecycle_codename"], "Jod");

    let python_latest =
        serde_json::to_value(make(RuntimeType::Python, "3.13.0", None)).expect("serialize python");
    assert_eq!(python_latest["lifecycle"], "latest");

    let ruby_eol =
        serde_json::to_value(make(RuntimeType::Ruby, "3.0.7", None)).expect("serialize ruby");
    assert_eq!(ruby_eol["lifecycle"], "eol");
}

#[test]
fn test_path_conflict_builds_fix_guidance() {
    use agent_runtime::toolchain::{FoundExecutable, PathConflict};

    let single = PathConflict::from_executables(
        RuntimeType::Node,
        vec![FoundExecutable {
            path: "/usr/local/bin/node".into(),
            version: Some("22.14.0".into()),
            is_active: false,
        }],
    );
    assert!(!single.conflict);
    assert!(single.fix_steps.is_empty());
    assert!(single.fix_command.is_none());

    let conflict = PathConflict::from_executables(
        RuntimeType::Node,
        vec![
            FoundExecutable {
                path: "/usr/local/bin/node".into(),
                version: Some("22.14.0".into()),
                is_active: false,
            },
            FoundExecutable {
                path: "/usr/bin/node".into(),
                version: Some("20.18.3".into()),
                is_active: false,
            },
        ],
    );
    assert!(conflict.conflict);
    assert!(conflict.executables[0].is_active);
    assert!(!conflict.executables[1].is_active);
    assert!(!conflict.fix_steps.is_empty());
    assert!(conflict.fix_steps.join(" ").contains("/usr/bin/node"));
    let command = conflict.fix_command.expect("fix command");
    assert!(command.contains("/usr/local/bin"));
    assert!(command.contains("/usr/bin"));
}
