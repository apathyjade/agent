//! agent 目录装配：启动时必须载入全局目录里的 Markdown 定义，
//! 且项目侧目录固定为 `<workspace>/agents`。

use std::sync::Arc;

use agent_api::state::{AppState, Paths};
use agent_core::events::RecordingSink;
use agent_engine::agents_catalog::agent_def::AgentMode;

#[test]
fn global_agents_dir_is_loaded_at_startup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let global = dir.path().join("config").join("agents");
    std::fs::create_dir_all(&global).expect("create global agents dir");
    std::fs::write(
        global.join("reviewer.md"),
        "---\ndescription: 审阅代码\nmode: subagent\n---\n你是审阅者。\n",
    )
    .expect("write agent markdown");

    let paths = Paths {
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
        resource_dir: dir.path().join("resource"),
    };
    let state = AppState::new(Arc::new(RecordingSink::default()), paths).expect("AppState");

    let catalog = state.agents.read().expect("catalog lock");
    let agent = catalog
        .get("reviewer")
        .expect("reviewer 必须从全局目录载入");
    assert_eq!(agent.def.mode, AgentMode::Subagent);
    assert_eq!(agent.def.description, "审阅代码");
    drop(catalog);

    // 项目侧目录是工作区下的 `agents/`，不能拿工作区根去递归扫全部 Markdown。
    assert_eq!(
        state.agents_project_root,
        dir.path().join("config").join("workspace").join("agents")
    );
}

/// `skills` 与 `mcp_servers` 声明必须从 frontmatter 一路透传到 `AgentDef`。
#[test]
fn agent_skills_and_mcp_servers_load_from_frontmatter() {
    let dir = tempfile::tempdir().expect("tempdir");
    let global = dir.path().join("config").join("agents");
    std::fs::create_dir_all(&global).expect("create global agents dir");
    std::fs::write(
        global.join("reviewer.md"),
        "---\ndescription: 审阅代码\nmode: subagent\ntools:\n  - read\n  - grep\nskills:\n  - code-review\nmcp_servers:\n  - github\nsteps: 6\n---\n你是审阅者。\n",
    )
    .expect("write agent markdown");

    let paths = Paths {
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
        resource_dir: dir.path().join("resource"),
    };
    let state = AppState::new(Arc::new(RecordingSink::default()), paths).expect("AppState");

    let catalog = state.agents.read().expect("catalog lock");
    let def = &catalog.get("reviewer").expect("reviewer 必须载入").def;
    assert!(def.system.contains("你是审阅者"));
    assert_eq!(
        def.tools,
        Some(vec!["read".to_string(), "grep".to_string()]),
        "agent 硬边界工具集必须解析"
    );
    assert_eq!(def.skills, Some(vec!["code-review".to_string()]));
    assert_eq!(def.mcp_servers, Some(vec!["github".to_string()]));
    assert_eq!(def.steps, Some(6));
}
