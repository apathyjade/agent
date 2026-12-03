//! 结构红线：`session` 命令实现不得再持有 Tauri 句柄。
//!
//! 这些命令已改为只依赖 [`agent_api::state::AppState`]；桌面端只保留
//! `#[tauri::command]` 薄包装。测试用源码扫描防止回潮。

fn read(relative: &str) -> String {
    std::fs::read_to_string(format!("{}/{}", env!("CARGO_MANIFEST_DIR"), relative))
        .unwrap_or_else(|e| panic!("failed to read {relative}: {e}"))
}

#[test]
fn session_module_has_no_app_handle() {
    let src = read("src/app/commands/session.rs");
    assert!(!src.contains("AppHandle"), "session.rs 仍引用 AppHandle");
    assert!(
        !src.contains("tauri::Manager"),
        "session.rs 仍引入 tauri::Manager"
    );
}

#[test]
fn execution_orchestrate_toolchain_have_no_app_handle() {
    for file in [
        "src/app/commands/execution.rs",
        "src/app/commands/orchestrate.rs",
        "src/app/commands/toolchain.rs",
    ] {
        let src = read(file);
        assert!(!src.contains("AppHandle"), "{file} 仍引用 AppHandle");
    }
}
