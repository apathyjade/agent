//! CLI 参数拼装与作用域/路径校验。

use std::path::PathBuf;

use agent_core::error::{AppError, Result};

use super::cli;
use super::InstallRequest;

/// 列表调用使用的 `--json` 参数。未知作用域回退为项目形式；调用方应先执行
/// [`normalize_scope`]。
pub fn build_list_args(scope: &str) -> Vec<String> {
    match scope {
        "global" => vec!["list".to_string(), "-g".to_string(), "--json".to_string()],
        _ => vec!["list".to_string(), "--json".to_string()],
    }
}

/// 按 CLI 要求的顺序构造 `add` 参数。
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
    // 技能名与 agent 名会成为 argv 项，因此 `-g` 这类类参数值或空字符串
    // 绝不能传到 CLI。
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
        // CLI 会把 `*` 展开为来源里的全部技能。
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

/// 构造 `remove` 参数。不带 `-a`：删除会解除技能与所有 agent 的关联。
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

/// 构造 `check` 参数。
///
/// 项目作用域显式传 `-p`：不传时 CLI 会自动探测作用域，并在项目没有技能
/// 时静默回退到全局技能。
pub fn build_check_args(scope: &str) -> Result<Vec<String>> {
    let scope = normalize_scope(scope)?;
    let mut args = vec!["check".to_string()];
    match scope {
        "global" => args.push("-g".to_string()),
        _ => args.push("-p".to_string()),
    }
    Ok(args)
}

/// 构造 `update` 参数。项目作用域传 `-p`，原因同 [`build_check_args`]。
pub fn build_update_args(scope: &str) -> Result<Vec<String>> {
    let scope = normalize_scope(scope)?;
    let mut args = vec!["update".to_string(), "-y".to_string()];
    match scope {
        "global" => args.push("-g".to_string()),
        _ => args.push("-p".to_string()),
    }
    Ok(args)
}

/// 只接受界面暴露的两个作用域。
pub fn normalize_scope(scope: &str) -> Result<&str> {
    match scope {
        "global" | "project" => Ok(scope),
        other => Err(AppError::SkillValidation(format!(
            "unknown skill scope '{}': expected 'global' or 'project'",
            other
        ))),
    }
}

/// 列表调用的工作目录；项目作用域必须是真实目录。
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

/// 拒绝空、类参数、含引号与控制字符的技能/agent 名称。
///
/// 拒绝引号的原因与 [`cli::is_valid_source`] 相同：`\"` 不是 cmd.exe 的
/// 转义，因此含 `"` 且带 `&`/`|` 的名称可能在 Windows `cmd.exe /c` 路径上
/// 突破引号。
pub(super) fn is_valid_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && !trimmed.starts_with('-')
        && !name.contains('"')
        && !name.chars().any(char::is_control)
}
