//! 结构红线：桌面端是瘦客户端。
//!
//! 业务命令在 `agent-api` / `agent-server`；桌面端不得再构造或持有
//! `AppState`，也不得注册除 `rpc` 与窗口控制之外的命令。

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

/// 去掉注释后的代码部分。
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
