//! Skills 管理的纯 Rust 实现。
//!
//! Skills 是从 Git 仓库或本地目录安装的能力包，按 `global` / `project`
//! 两种 scope 存放。安装目标 agent 由 `agents` 参数决定（claude、codex 等）。
//!
//! `desktop` 的 `#[tauri::command]` 与 `agent-server` 的方法都只是这里的薄包装。

use agent_core::error::Result;
use agent_features::skills::agents::{self, AgentOption};
use agent_features::skills::cli::CliStatus;
use agent_features::skills::legacy::{LegacyImportResult, LegacySkill};
use agent_features::skills::list::InstalledSkill;
use agent_features::skills::market::MarketSkill;
use agent_features::skills::{InstallRequest, RepoSkillPreview, UpdateCheck};

use crate::state::AppState;

/// 调用方未指定 scope 时使用的默认值。
const DEFAULT_SCOPE: &str = "global";

/// 检测本机 skills 运行环境（CLI 是否可用、版本等）。
pub async fn get_skills_env(state: &AppState) -> Result<CliStatus> {
    Ok(state.skills.env_status().await)
}

/// 列出可安装 skills 的目标 agent 选项（静态表，无 IO）。
pub fn list_skill_agents() -> Vec<AgentOption> {
    agents::all().to_vec()
}

/// 列出已安装的 skills。
///
/// `scope` 缺省为 `global`；`project_path` 只在 scope 为 `project` 时有意义，
/// 其他情况传 `None` 即可。
pub async fn list_installed_skills(
    state: &AppState,
    scope: Option<String>,
    project_path: Option<String>,
) -> Result<Vec<InstalledSkill>> {
    let scope = scope.unwrap_or_else(|| DEFAULT_SCOPE.to_string());
    state
        .skills
        .list_installed(&scope, project_path.as_deref())
        .await
}

/// 读取某个 skill 的 SKILL.md 全文。
pub async fn get_skill_content(
    state: &AppState,
    name: String,
    scope: String,
    project_path: Option<String>,
) -> Result<String> {
    state
        .skills
        .content(&name, &scope, project_path.as_deref())
        .await
}

/// 把技能渲染为可注入系统提示的附录；未安装/读取失败只告警跳过。
///
/// 先按全局作用域查找，找不到再按项目作用域尝试（需要 `project_path`）。
/// 失败的技能不阻断任务，只写一条告警。
pub async fn render_skill_appendix(
    state: &AppState,
    selectors: &[String],
    project_path: Option<&str>,
) -> String {
    render_skill_appendix_with(state.skills.as_ref(), selectors, project_path).await
}

/// 以 [`SkillsService`] 为入口渲染技能附录，供没有 `AppState` 的执行器复用。
pub async fn render_skill_appendix_with(
    skills: &agent_features::skills::SkillsService,
    selectors: &[String],
    project_path: Option<&str>,
) -> String {
    let mut contents: Vec<(String, String)> = Vec::new();
    for name in selectors {
        let content = match skills.content(name, "global", project_path).await {
            Ok(text) => Some(text),
            Err(_) if project_path.is_some() => {
                skills.content(name, "project", project_path).await.ok()
            }
            Err(_) => None,
        };
        if let Some(text) = content {
            contents.push((name.clone(), text));
        }
    }
    render_skill_blocks(selectors, &contents)
}

/// 只渲染勾选清单中的技能块；缺失或空白项跳过并记告警，不阻断执行。
pub(crate) fn render_skill_blocks(
    selectors: &[String],
    contents: &[(String, String)],
) -> String {
    let mut out = String::new();
    for name in selectors {
        let text = contents
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, text)| text.as_str());
        match text {
            Some(text) if !text.trim().is_empty() => out.push_str(&format_skill_block(name, text)),
            _ => log::warn!(
                "skill '{}' is not installed or unreadable; skipping",
                name
            ),
        }
    }
    out
}

/// 渲染单个技能块：`[skill: <id>]` 标题 + 去首尾空白的正文。
fn format_skill_block(name: &str, content: &str) -> String {
    format!("\n[skill: {name}]\n{}", content.trim())
}

#[cfg(test)]
mod skill_appendix_tests {
    use super::format_skill_block;

    #[test]
    fn skill_block_has_id_header_and_trimmed_body() {
        let block = format_skill_block("review", "  RULES  ");
        assert!(block.contains("[skill: review]"));
        assert!(block.contains("RULES"));
        assert!(!block.contains("  RULES  "));
    }
}

pub async fn preview_skill_source(state: &AppState, source: String) -> Result<RepoSkillPreview> {
    state.skills.preview_source(&source).await
}

/// 扫描旧版 skills 目录，列出可迁移项。
pub async fn detect_legacy_skills(state: &AppState) -> Result<Vec<LegacySkill>> {
    state.skills.detect_legacy().await
}

/// 迁移旧版 skills 到新目录。
///
/// `paths` 是要迁移的源路径；`agents` 是目标 agent；`copy` 为 true 时保留
/// 原文件（复制），false 时移动。
pub async fn import_legacy_skills(
    state: &AppState,
    paths: Vec<String>,
    agents: Vec<String>,
    copy: bool,
) -> Result<LegacyImportResult> {
    state.skills.import_legacy(&paths, &agents, copy).await
}

/// 从来源安装指定 skills 到指定 agent 与 scope，返回可展示的结果摘要。
///
/// `skills` 为空表示安装来源里的全部 skills；`copy` 语义同
/// [`import_legacy_skills`]。
pub async fn install_skills(
    state: &AppState,
    source: String,
    skills: Vec<String>,
    agents: Vec<String>,
    scope: String,
    project_path: Option<String>,
    copy: bool,
) -> Result<String> {
    state
        .skills
        .install(InstallRequest {
            source,
            skills,
            agents,
            scope,
            project_path,
            copy,
        })
        .await
}

/// 卸载指定 skill，返回可展示的结果摘要。
pub async fn remove_skill(
    state: &AppState,
    name: String,
    scope: String,
    project_path: Option<String>,
) -> Result<String> {
    state
        .skills
        .remove(&name, &scope, project_path.as_deref())
        .await
}

/// 检查已安装 skills 是否有上游更新（可能走网络）。
pub async fn check_skill_updates(
    state: &AppState,
    scope: String,
    project_path: Option<String>,
) -> Result<UpdateCheck> {
    state
        .skills
        .check_updates(&scope, project_path.as_deref())
        .await
}

/// 拉取并应用所有可用更新，返回结果摘要。
pub async fn update_skills(
    state: &AppState,
    scope: String,
    project_path: Option<String>,
) -> Result<String> {
    state.skills.update(&scope, project_path.as_deref()).await
}

/// 获取市场热门 skills；`limit` 为 `None` 时由市场端决定数量。
pub async fn list_market_top_skills(limit: Option<i64>) -> Result<Vec<MarketSkill>> {
    agent_features::skills::market::fetch_popular_skills(limit).await
}

/// 在市场里按关键词搜索 skills；`limit` 语义同
/// [`list_market_top_skills`]。
pub async fn search_market_skills(query: String, limit: Option<i64>) -> Result<Vec<MarketSkill>> {
    agent_features::skills::market::search_skills(&query, limit).await
}
