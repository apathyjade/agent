use agent_core::error::Result;
use agent_features::skills::agents::{self, AgentOption};
use agent_features::skills::cli::CliStatus;
use agent_features::skills::legacy::{LegacyImportResult, LegacySkill};
use agent_features::skills::list::InstalledSkill;
use agent_features::skills::market::MarketSkill;
use agent_features::skills::{InstallRequest, RepoSkillPreview, UpdateCheck};

use crate::state::AppState;

const DEFAULT_SCOPE: &str = "global";

pub async fn get_skills_env(state: &AppState) -> Result<CliStatus> {
    Ok(state.skills.env_status().await)
}

pub fn list_skill_agents() -> Vec<AgentOption> {
    agents::all().to_vec()
}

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

pub async fn render_skill_appendix(
    state: &AppState,
    selectors: &[String],
    project_path: Option<&str>,
) -> String {
    render_skill_appendix_with(state.skills.as_ref(), selectors, project_path).await
}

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

pub(crate) fn render_skill_blocks(selectors: &[String], contents: &[(String, String)]) -> String {
    let mut out = String::new();
    for name in selectors {
        let text = contents
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, text)| text.as_str());
        match text {
            Some(text) if !text.trim().is_empty() => out.push_str(&format_skill_block(name, text)),
            _ => log::warn!("skill '{}' is not installed or unreadable; skipping", name),
        }
    }
    out
}

fn format_skill_block(name: &str, content: &str) -> String {
    format!("\n[skill: {name}]\n{}", content.trim())
}

pub async fn preview_skill_source(state: &AppState, source: String) -> Result<RepoSkillPreview> {
    state.skills.preview_source(&source).await
}

pub async fn detect_legacy_skills(state: &AppState) -> Result<Vec<LegacySkill>> {
    state.skills.detect_legacy().await
}

pub async fn import_legacy_skills(
    state: &AppState,
    paths: Vec<String>,
    agents: Vec<String>,
    copy: bool,
) -> Result<LegacyImportResult> {
    state.skills.import_legacy(&paths, &agents, copy).await
}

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

pub async fn update_skills(
    state: &AppState,
    scope: String,
    project_path: Option<String>,
) -> Result<String> {
    state.skills.update(&scope, project_path.as_deref()).await
}

pub async fn list_market_top_skills(limit: Option<i64>) -> Result<Vec<MarketSkill>> {
    agent_features::skills::market::fetch_popular_skills(limit).await
}

pub async fn search_market_skills(query: String, limit: Option<i64>) -> Result<Vec<MarketSkill>> {
    agent_features::skills::market::search_skills(&query, limit).await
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
