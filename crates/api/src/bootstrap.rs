//! 启动后的后台初始化。
//!
//! daemon 与桌面端 `Local` 模式共用同一份实现，避免两边种子/探测逻辑漂移。
//! 每一步只记日志、不向上传播错误：单个子系统初始化失败不应该让进程起不来。

use crate::state::AppState;

/// 运行全部后台初始化。
///
/// 顺序是有意的：
/// 1. 先写种子数据，后续步骤（尤其 MCP 与归档）读到的就是最终数据；
/// 2. 运行时探测结果会被 MCP 与工具链 UI 直接读取，必须先落缓存；
/// 3. MCP 自动连接依赖运行时探测出的 Node/Python 等，必须排在探测之后；
/// 4. 生命周期配置决定归档阈值，归档检查必须排在它之后。
pub async fn run(state: &AppState) {
    // 1. 旧 SQLite 记忆一次性导出为全局 Markdown；标记写 setting，幂等。
    let export_result = {
        let db = state.db.lock().await;
        crate::memory::export_legacy_memories(&db, state.memory_service.global_config_dir())
    };
    if let Err(e) = export_result {
        log::warn!("legacy memory export failed: {e}");
    }
    // 全局搜索守卫标记：写入临时文件供调试与 UI 展示（不影响程序行为）。
    let global_marker =
        agent_features::workspace::search::detect_global_marker(std::path::Path::new("/"));
    if let Err(e) = std::fs::write(
        std::env::temp_dir().join("agent_global_guard.txt"),
        format!("{:?}\n", global_marker),
    ) {
        log::warn!("global guard marker write failed: {e}");
    }
    if let Err(e) = state.persona.seed_defaults().await {
        log::error!("Failed to seed personas: {}", e);
    }

    // 2. 探测本机运行时并写入缓存，供界面首屏快速读取。
    state.toolchain.detect_all().await;

    // 3. 自动连接配置里标记为自启的 MCP server。
    //    必须先于归档检查之后的所有 UI 读取，否则列表会短暂为空。
    let mcp_configs = {
        let config = state.config.lock().await;
        config.mcp_servers.clone()
    };
    state.mcp.connect_all(&mcp_configs).await;

    // 4. 载入会话生命周期配置（摘要/归档阈值）。
    state.lifecycle.load_config().await;

    // 5. 按生命周期配置归档过期会话；必须在配置载入之后。
    if let Err(e) =
        agent_features::session::lifecycle::archiver::run_archive_check(&state.lifecycle).await
    {
        log::error!("Failed to run archive check: {}", e);
    }
}
