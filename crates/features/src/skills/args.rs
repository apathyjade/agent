use std::path::PathBuf;

use agent_core::error::{AppError, Result};

use super::cli;
use super::InstallRequest;

pub fn build_list_args(scope: &str) -> Vec<String> {
    match scope {
        "global" => vec!["list".to_string(), "-g".to_string(), "--json".to_string()],
        _ => vec!["list".to_string(), "--json".to_string()],
    }
}

pub fn build_add_args(req: &InstallRequest) -> Result<Vec<String>> {
    let scope = normalize_scope(&req.scope)?;
    if !cli::is_valid_source(&req.source) {
        return Err(AppError::SkillValidation(format!(
            "invalid skill source '{}'",
            req.source
        )));
    }
    if req.agents.is_empty() {
        return Err(AppError::SkillValidation(
            "at least one agent is required".to_string(),
        ));
    }
    for skill in &req.skills {
        if skill.trim() == "*" {
            continue;
        }
        if !is_valid_name(skill) {
            return Err(AppError::SkillValidation(format!(
                "invalid skill name '{}'",
                skill
            )));
        }
    }
    for agent in &req.agents {
        if !is_valid_name(agent) {
            return Err(AppError::SkillValidation(format!(
                "invalid agent '{}'",
                agent
            )));
        }
    }

    let mut args = vec![
        "add".to_string(),
        req.source.trim().to_string(),
        "-s".to_string(),
    ];
    if req.skills.is_empty() {
        args.push("*".to_string());
    } else {
        args.extend(req.skills.iter().map(|s| s.trim().to_string()));
    }
    args.push("-a".to_string());
    args.extend(req.agents.iter().map(|a| a.trim().to_string()));
    args.push("-y".to_string());
    if scope == "global" {
        args.push("-g".to_string());
    }
    if req.copy {
        args.push("--copy".to_string());
    }

    Ok(args)
}

pub fn build_remove_args(name: &str, scope: &str) -> Result<Vec<String>> {
    let scope = normalize_scope(scope)?;
    if !is_valid_name(name) {
        return Err(AppError::SkillValidation(format!(
            "invalid skill name '{}'",
            name
        )));
    }

    let mut args = vec![
        "remove".to_string(),
        name.trim().to_string(),
        "-y".to_string(),
    ];
    if scope == "global" {
        args.push("-g".to_string());
    }
    Ok(args)
}

pub fn build_check_args(scope: &str) -> Result<Vec<String>> {
    let scope = normalize_scope(scope)?;
    let mut args = vec!["check".to_string()];
    match scope {
        "global" => args.push("-g".to_string()),
        _ => args.push("-p".to_string()),
    }
    Ok(args)
}

pub fn build_update_args(scope: &str) -> Result<Vec<String>> {
    let scope = normalize_scope(scope)?;
    let mut args = vec!["update".to_string(), "-y".to_string()];
    match scope {
        "global" => args.push("-g".to_string()),
        _ => args.push("-p".to_string()),
    }
    Ok(args)
}

pub fn normalize_scope(scope: &str) -> Result<&str> {
    match scope {
        "global" | "project" => Ok(scope),
        other => Err(AppError::SkillValidation(format!(
            "unknown skill scope '{}': expected 'global' or 'project'",
            other
        ))),
    }
}

pub(super) fn project_workdir(scope: &str, project_path: Option<&str>) -> Result<Option<PathBuf>> {
    if scope != "project" {
        return Ok(None);
    }

    let raw = project_path.ok_or_else(|| {
        AppError::SkillValidation("project scope requires a project path".to_string())
    })?;
    let dir = PathBuf::from(raw);
    if !dir.is_dir() {
        return Err(AppError::SkillValidation(format!(
            "project path '{}' is not an existing directory",
            raw
        )));
    }
    Ok(Some(dir))
}

pub(super) fn is_valid_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && !trimmed.starts_with('-')
        && !name.contains('"')
        && !name.chars().any(char::is_control)
}
