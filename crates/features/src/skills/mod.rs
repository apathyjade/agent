//! 技能管理服务。
//!
//! 读写两侧都委托给官方 `skills` CLI：读取侧解析 `list --json` 输出并合并
//! `SKILL.md` frontmatter，写入侧负责安装、删除、检查更新与旧版技能导入。
//! 磁盘状态由 CLI 拥有，本模块不做本地状态缓存（环境探测除外）。

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use agent_core::error::{AppError, Result};

pub mod agents;
pub mod cli;
pub mod frontmatter;
pub mod legacy;
pub mod list;
pub mod market;
pub use list::InstalledSkill;

mod args;
mod files;
mod mutation;
mod parse;

pub use args::{
    build_add_args, build_check_args, build_list_args, build_remove_args, build_update_args,
    normalize_scope,
};
pub use mutation::interpret_check;
pub use parse::parse_available_skills;

#[allow(unused_imports)]
use args::is_valid_name;
use args::project_workdir;
use files::{find_target, read_content_file};
use mutation::accept_mutation;
#[allow(unused_imports)]
use mutation::mutation_failure_detail;
use parse::{accept_listing, cli_failure_detail, combine_output, dedupe_entries, strip_ansi};

/// 一次成功环境探测的缓存时长。
const ENV_CACHE_TTL: Duration = Duration::from_secs(300);
/// 只读 CLI 调用的超时。给得较宽，因为首次 `npx` 可能需要填充冷缓存。
const CLI_LIST_TIMEOUT: Duration = Duration::from_secs(60);
/// `add --list` 预览的超时（可能预热冷 npx 缓存）。
const CLI_PREVIEW_TIMEOUT: Duration = Duration::from_secs(60);
/// 安装与更新操作的超时。
const CLI_MUTATION_TIMEOUT: Duration = Duration::from_secs(180);
/// 删除操作的超时。
const CLI_REMOVE_TIMEOUT: Duration = Duration::from_secs(60);

/// 一次 `skills add` 调用的入参。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallRequest {
    pub source: String,
    pub skills: Vec<String>,
    pub agents: Vec<String>,
    pub scope: String,
    pub project_path: Option<String>,
    pub copy: bool,
}

/// 仓库来源提供的一个技能。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoSkill {
    pub name: String,
    pub description: Option<String>,
}

/// 安装前预览仓库来源的结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoSkillPreview {
    pub skills: Vec<RepoSkill>,
    /// 已去除 ANSI 转义的 CLI 输出；作为手动录入的回退数据。
    pub raw: String,
}

/// 一次 `skills check` 的结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheck {
    pub has_updates: bool,
    pub has_failures: bool,
    pub output: String,
}

/// 已安装技能的只读视图，后端是官方 `skills` CLI。
///
/// CLI 拥有磁盘状态；本服务只解析其 JSON 输出并合并 `SKILL.md`
/// frontmatter 元数据。
pub struct SkillsService {
    cli: cli::CliCommand,
    env_cache: Mutex<Option<(Instant, cli::CliStatus)>>,
}

impl SkillsService {
    /// 解析 CLI 命令并创建空的环境缓存。
    pub fn new() -> Self {
        Self {
            cli: cli::resolve_command(),
            env_cache: Mutex::new(None),
        }
    }

    /// 报告 CLI / Node 可用性。
    ///
    /// 成功探测结果缓存五分钟；失败结果不缓存，使环境修复后能立刻被发现。
    pub async fn env_status(&self) -> cli::CliStatus {
        self.env_status_with(|| cli::probe(&self.cli)).await
    }

    /// 带可注入探测函数的环境检查：锁内只读/写缓存，探测在锁外进行。
    async fn env_status_with<F, Fut>(&self, probe: F) -> cli::CliStatus
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = cli::CliStatus>,
    {
        {
            let cache = self.env_cache.lock().await;
            if let Some((checked_at, status)) = cache.as_ref() {
                if checked_at.elapsed() < ENV_CACHE_TTL {
                    return status.clone();
                }
            }
        }

        let status = probe().await;
        let mut cache = self.env_cache.lock().await;
        *cache = if status.available {
            Some((Instant::now(), status.clone()))
        } else {
            None
        };
        status
    }

    /// 列出某个作用域下已安装的技能。
    ///
    /// 项目作用域会校验 `project_path` 并把它作为 CLI 工作目录；全局作用域
    /// 忽略该参数。
    pub async fn list_installed(
        &self,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<Vec<InstalledSkill>> {
        let scope = normalize_scope(scope)?;
        let cwd = project_workdir(scope, project_path)?;

        let output = cli::run(
            &self.cli,
            &build_list_args(scope),
            cwd.as_deref(),
            CLI_LIST_TIMEOUT,
        )
        .await?;

        let entries = match list::parse_entries(&output.stdout) {
            Ok(entries) => accept_listing(output.success, entries, cli_failure_detail(&output))?,
            Err(err) => {
                if output.success {
                    return Err(err);
                }
                return Err(AppError::Skill(format!(
                    "`skills list` failed: {}",
                    cli_failure_detail(&output)
                )));
            }
        };

        if !output.success {
            log::warn!(
                "`skills list` exited with code {:?} but returned {} entries; using them",
                output.code,
                entries.len()
            );
        }

        let entries = dedupe_entries(entries);

        // 补充元数据会为每个条目访问文件系统，因此即使 CLI 调用是 await 的，
        // 也要放到阻塞线程池，避免占用异步运行时。
        tokio::task::spawn_blocking(move || {
            entries.into_iter().map(list::enrich).collect::<Vec<_>>()
        })
        .await
        .map_err(|err| AppError::Skill(format!("skill enrichment task failed: {err}")))
    }

    /// 读取一个已安装技能的 `SKILL.md` 正文。
    pub async fn content(
        &self,
        name: &str,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<String> {
        let scope = normalize_scope(scope)?;
        let skills = self.list_installed(scope, project_path).await?;

        let skill = find_target(&skills, name, scope).ok_or_else(|| {
            AppError::NotFound(format!("Skill '{}' not found in {} scope", name, scope))
        })?;

        let path = skill.path.clone().ok_or_else(|| {
            AppError::NotFound(format!(
                "Skill '{}' has no installed path (status: {})",
                name, skill.status
            ))
        })?;

        tokio::task::spawn_blocking(move || read_content_file(Path::new(&path)))
            .await
            .map_err(|err| AppError::Skill(format!("skill content task failed: {err}")))?
    }
}

impl Default for SkillsService {
    fn default() -> Self {
        Self::new()
    }
}

// ── 写入侧：通过 CLI 安装、删除、检查与更新 ──

impl SkillsService {
    /// 询问 CLI 某个仓库来源提供哪些技能。
    ///
    /// 列表格式面向人类、不是稳定接口：无法解析或运行失败时返回空
    /// `skills` 加原始输出，界面回退为「安装整个仓库」。
    pub async fn preview_source(&self, source: &str) -> Result<RepoSkillPreview> {
        if !cli::is_valid_source(source) {
            return Err(AppError::SkillValidation(format!(
                "invalid skill source '{}'",
                source
            )));
        }

        let args = vec![
            "add".to_string(),
            source.trim().to_string(),
            "--list".to_string(),
        ];
        let output = cli::run(&self.cli, &args, None, CLI_PREVIEW_TIMEOUT).await?;
        let raw = strip_ansi(&combine_output(&output));

        if !output.success {
            log::warn!(
                "`skills add --list` exited with code {:?}: {}",
                output.code,
                raw
            );
            return Ok(RepoSkillPreview {
                skills: Vec::new(),
                raw,
            });
        }

        Ok(RepoSkillPreview {
            skills: parse_available_skills(&raw),
            raw,
        })
    }

    /// 从某个来源安装一个或多个技能。
    pub async fn install(&self, req: InstallRequest) -> Result<String> {
        let scope = normalize_scope(&req.scope)?;
        let args = build_add_args(&req)?;
        let cwd = project_workdir(scope, req.project_path.as_deref())?;

        let output = cli::run(&self.cli, &args, cwd.as_deref(), CLI_MUTATION_TIMEOUT).await?;
        accept_mutation(output)
    }

    /// 从指定作用域删除一个技能。
    pub async fn remove(
        &self,
        name: &str,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<String> {
        let scope = normalize_scope(scope)?;
        let args = build_remove_args(name, scope)?;
        let cwd = project_workdir(scope, project_path)?;

        let output = cli::run(&self.cli, &args, cwd.as_deref(), CLI_REMOVE_TIMEOUT).await?;
        accept_mutation(output)
    }

    /// 检查技能更新。
    ///
    /// 退出码 1 是 CLI 契约的一部分（有更新或检查失败），因此不当作错误；
    /// 两个标志由 [`interpret_check`] 从合并输出中推导。
    pub async fn check_updates(
        &self,
        scope: &str,
        project_path: Option<&str>,
    ) -> Result<UpdateCheck> {
        let scope = normalize_scope(scope)?;
        let cwd = project_workdir(scope, project_path)?;

        let args = build_check_args(scope)?;
        let output = cli::run(&self.cli, &args, cwd.as_deref(), CLI_REMOVE_TIMEOUT).await?;

        let combined = strip_ansi(&combine_output(&output));
        let (has_updates, has_failures) = interpret_check(output.code, &combined);

        Ok(UpdateCheck {
            has_updates,
            has_failures,
            output: combined,
        })
    }

    /// 更新指定作用域下所有已安装技能。
    pub async fn update(&self, scope: &str, project_path: Option<&str>) -> Result<String> {
        let scope = normalize_scope(scope)?;
        let cwd = project_workdir(scope, project_path)?;

        let output = cli::run(
            &self.cli,
            &build_update_args(scope)?,
            cwd.as_deref(),
            CLI_MUTATION_TIMEOUT,
        )
        .await?;
        accept_mutation(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::files::MAX_CONTENT_BYTES;

    fn raw_entry(name: &str, scope: &str, path: Option<String>) -> list::RawListEntry {
        list::RawListEntry {
            name: name.into(),
            path,
            scope: scope.into(),
            agents: vec![],
            source: None,
            source_url: None,
            source_type: None,
            status: "tracked".into(),
        }
    }

    #[test]
    fn builds_list_args_for_scope() {
        assert_eq!(build_list_args("global"), vec!["list", "-g", "--json"]);
        assert_eq!(build_list_args("project"), vec!["list", "--json"]);
    }

    #[test]
    fn rejects_unknown_scope() {
        assert!(normalize_scope("both").is_err());
        assert!(normalize_scope("GLOBAL").is_err());
    }

    #[test]
    fn accepts_supported_scopes() {
        assert_eq!(normalize_scope("global").unwrap(), "global");
        assert_eq!(normalize_scope("project").unwrap(), "project");
    }

    #[test]
    fn missing_entries_survive_enrichment() {
        let entry = list::RawListEntry {
            name: "gone".into(),
            path: None,
            scope: "global".into(),
            agents: vec![],
            source: None,
            source_url: None,
            source_type: None,
            status: "missing".into(),
        };
        let skill = list::enrich(entry);
        assert_eq!(skill.status, "missing");
        assert!(skill.path.is_none());
        assert!(!skill.has_skill_md);
    }

    #[test]
    fn dedupes_entries_by_scope_and_name() {
        let entries = vec![
            raw_entry("dup", "global", Some("a".into())),
            raw_entry("dup", "global", Some("b".into())),
            raw_entry("dup", "project", Some("c".into())),
            raw_entry("other", "global", None),
        ];
        let deduped = dedupe_entries(entries);
        assert_eq!(deduped.len(), 3);
        assert_eq!(deduped[0].path.as_deref(), Some("a"));
    }

    #[test]
    fn finds_target_by_name_and_scope() {
        let skills = vec![
            list::enrich(raw_entry("same", "global", Some("global-path".into()))),
            list::enrich(raw_entry("same", "project", Some("project-path".into()))),
        ];

        let project = find_target(&skills, "same", "project").unwrap();
        assert_eq!(project.scope, "project");
        assert_eq!(project.path.as_deref(), Some("project-path"));

        let global = find_target(&skills, "same", "global").unwrap();
        assert_eq!(global.scope, "global");
        assert_eq!(global.path.as_deref(), Some("global-path"));

        assert!(find_target(&skills, "same", "other").is_none());
        assert!(find_target(&skills, "absent", "global").is_none());
    }

    #[test]
    fn rejects_failed_listing_only_when_empty() {
        // 成功运行可能合法地报告没有技能。
        assert!(accept_listing(true, vec![], "ignored".into())
            .unwrap()
            .is_empty());

        // 失败但仍有输出的运行保持可用。
        let entries = vec![raw_entry("one", "global", Some("p".into()))];
        assert_eq!(
            accept_listing(false, entries, "ignored".into())
                .unwrap()
                .len(),
            1
        );

        // 失败且输出为空的运行必须暴露错误。
        let err = accept_listing(false, vec![], "boom".into()).unwrap_err();
        assert!(matches!(err, AppError::Skill(_)));
        assert!(err.to_string().contains("boom"));
    }

    #[test]
    fn project_scope_requires_an_existing_directory() {
        // 全局作用域从不传工作目录。
        assert!(project_workdir("global", None).unwrap().is_none());

        assert!(project_workdir("project", None).is_err());
        assert!(project_workdir("project", Some("this/path/does/not/exist")).is_err());

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_string_lossy().into_owned();
        let cwd = project_workdir("project", Some(&path)).unwrap();
        assert_eq!(cwd.as_deref(), Some(dir.path()));

        let file = dir.path().join("not-a-dir.txt");
        std::fs::write(&file, "x").unwrap();
        let file_path = file.to_string_lossy().into_owned();
        assert!(project_workdir("project", Some(&file_path)).is_err());
    }

    #[test]
    fn reads_skill_md_from_directory_or_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("SKILL.md"),
            "---\nname: demo\n---\n\nHello there\n",
        )
        .unwrap();

        let from_dir = read_content_file(dir.path()).unwrap();
        assert!(from_dir.contains("Hello there"));

        let from_file = read_content_file(&dir.path().join("SKILL.md")).unwrap();
        assert_eq!(from_file, from_dir);
    }

    #[test]
    fn truncates_oversized_skill_md() {
        let dir = tempfile::tempdir().unwrap();
        let oversized = vec![b'a'; MAX_CONTENT_BYTES as usize + 10];
        std::fs::write(dir.path().join("SKILL.md"), oversized).unwrap();

        let text = read_content_file(dir.path()).unwrap();
        assert_eq!(text.len(), MAX_CONTENT_BYTES as usize);
    }

    #[test]
    fn reports_not_found_for_unreadable_skill_md() {
        assert!(matches!(
            read_content_file(Path::new("this/path/does/not/exist")),
            Err(AppError::NotFound(_))
        ));
    }
}

#[cfg(test)]
mod mutation_tests {
    use super::*;

    fn req(scope: &str, copy: bool) -> InstallRequest {
        InstallRequest {
            source: "vercel-labs/agent-skills".into(),
            skills: vec!["web-design-guidelines".into()],
            agents: vec!["opencode".into(), "claude-code".into()],
            scope: scope.into(),
            project_path: None,
            copy,
        }
    }

    #[test]
    fn builds_global_install_args() {
        assert_eq!(
            build_add_args(&req("global", false)).unwrap(),
            vec![
                "add",
                "vercel-labs/agent-skills",
                "-s",
                "web-design-guidelines",
                "-a",
                "opencode",
                "claude-code",
                "-y",
                "-g"
            ]
        );
    }

    #[test]
    fn builds_project_install_args_with_copy() {
        let args = build_add_args(&req("project", true)).unwrap();
        assert!(!args.contains(&"-g".to_string()));
        assert!(args.contains(&"--copy".to_string()));
    }

    #[test]
    fn rejects_install_without_agents_or_valid_source() {
        let mut r = req("global", false);
        r.agents.clear();
        assert!(build_add_args(&r).is_err());
        let mut r = req("global", false);
        r.source = "--all".into();
        assert!(build_add_args(&r).is_err());
    }

    #[test]
    fn rejects_flag_like_skills_and_blank_agents() {
        let mut r = req("global", false);
        r.skills = vec!["-g".into()];
        assert!(build_add_args(&r).is_err());

        let mut r = req("global", false);
        r.skills = vec!["--copy".into()];
        assert!(build_add_args(&r).is_err());

        let mut r = req("global", false);
        r.agents = vec!["".into()];
        assert!(build_add_args(&r).is_err());

        let mut r = req("global", false);
        r.agents = vec!["opencode".into(), "".into()];
        assert!(build_add_args(&r).is_err());
    }

    #[test]
    fn rejects_quotes_in_names_and_sources() {
        assert!(!is_valid_name("a\"&calc"));
        assert!(!cli::is_valid_source("https://x/a\"&calc"));
        assert!(cli::is_valid_source("https://x/a?b=1&c=2"));

        let mut r = req("global", false);
        r.skills = vec!["a\"&calc".into()];
        assert!(build_add_args(&r).is_err());

        let mut r = req("global", false);
        r.source = "https://x/a\"&calc".into();
        assert!(build_add_args(&r).is_err());
    }

    #[test]
    fn accepts_wildcard_and_trims_valid_values() {
        let mut r = req("global", false);
        r.skills = vec!["*".into()];
        r.agents = vec![" opencode ".into()];
        let args = build_add_args(&r).unwrap();
        assert!(args.contains(&"*".to_string()));
        assert!(args.contains(&"opencode".to_string()));
        assert!(!args.contains(&" opencode ".to_string()));
    }

    #[test]
    fn builds_remove_check_update_args() {
        assert_eq!(
            build_remove_args("x", "global").unwrap(),
            vec!["remove", "x", "-y", "-g"]
        );
        assert_eq!(build_check_args("global").unwrap(), vec!["check", "-g"]);
        assert_eq!(build_check_args("project").unwrap(), vec!["check", "-p"]);
        assert_eq!(
            build_update_args("global").unwrap(),
            vec!["update", "-y", "-g"]
        );
        assert_eq!(
            build_update_args("project").unwrap(),
            vec!["update", "-y", "-p"]
        );
    }

    #[test]
    fn parses_framed_cli_output() {
        let raw = "\
│    alpha
│      First skill
│    beta
│      Second skill

  Use --skill <name> to install specific skills
";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].name, "alpha");
        assert_eq!(skills[0].description.as_deref(), Some("First skill"));
        assert_eq!(skills[1].name, "beta");
        assert_eq!(skills[1].description.as_deref(), Some("Second skill"));
    }

    #[test]
    fn parses_single_line_cli_output() {
        let raw = "\
ℹ   find-skills   Helps users discover and install agent skills
ℹ   other-skill   Does other things
";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].name, "find-skills");
        assert_eq!(
            skills[0].description.as_deref(),
            Some("Helps users discover and install agent skills")
        );
        assert_eq!(skills[1].name, "other-skill");
        assert_eq!(skills[1].description.as_deref(), Some("Does other things"));
    }

    #[test]
    fn parses_header_and_noise_around_framed_list() {
        let raw = "\
Available Skills
Source: vercel-labs/agent-skills
Fetching skills from GitHub...
Found 9 skills
│    alpha
│      First skill
│    beta
│      Second skill
│    gamma
│      Third skill
│    delta
│      Fourth skill
│    epsilon
│      Fifth skill
│    zeta
│      Sixth skill
│    eta
│      Seventh skill
│    theta
│      Eighth skill
│    iota
│      Ninth skill
Use --skill <name> to install specific skills
";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 9);
        assert_eq!(skills[0].name, "alpha");
        assert_eq!(skills[0].description.as_deref(), Some("First skill"));
        assert_eq!(skills[8].name, "iota");
        assert_eq!(skills[8].description.as_deref(), Some("Ninth skill"));
        assert!(skills.iter().all(|skill| skill.name != "Available Skills"));
        assert!(skills
            .iter()
            .all(|skill| !skill.name.contains("Found 9 skills")));
    }

    #[test]
    fn ignores_noise_before_header_and_border_lines() {
        let raw = "\
ℹ  Local path validated
ℹ  Found 1 skill
│  Available Skills
│    find-skills
│      Helps users discover and install agent skills
│  Use --skill <name> to install specific skills
";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "find-skills");
        assert_eq!(
            skills[0].description.as_deref(),
            Some("Helps users discover and install agent skills")
        );
    }

    #[test]
    fn skips_rule_and_symbol_only_lines() {
        let raw = "
  Available Skills
  ──────────────
  ●
  alpha
    First skill
";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "alpha");
        assert_eq!(skills[0].description.as_deref(), Some("First skill"));
    }

    #[test]
    fn skips_header_even_when_list_is_empty() {
        let raw = "\
Available Skills
Source: vercel-labs/agent-skills
Fetching skills...
Found 0 skills
Use --skill <name> to install specific skills
";
        assert!(parse_available_skills(raw).is_empty());
    }

    #[test]
    fn joins_wrapped_descriptions() {
        let raw = "
  wrapped
    First line of the description
    second line of the description
  plain
";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 2);
        assert_eq!(
            skills[0].description.as_deref(),
            Some("First line of the description second line of the description")
        );
        assert_eq!(skills[1].name, "plain");
        assert!(skills[1].description.is_none());
    }

    #[test]
    fn parses_available_skills_output() {
        let raw = "\n  vercel-composition-patterns\n    React composition patterns that scale.\n  deploy-to-vercel\n    Deploy applications and websites.\n\n  Use --skill <name> to install specific skills\n";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].name, "vercel-composition-patterns");
        assert_eq!(
            skills[0].description.as_deref(),
            Some("React composition patterns that scale.")
        );
    }

    #[test]
    fn interprets_check_exit_codes() {
        assert_eq!(
            interpret_check(Some(1), "x has an update available"),
            (true, false)
        );
        assert_eq!(interpret_check(Some(1), "failed to check y"), (false, true));
        assert_eq!(interpret_check(Some(0), "all good"), (false, false));
    }

    #[test]
    fn failure_keywords_override_the_word_update() {
        assert_eq!(
            interpret_check(Some(1), "failed to check for updates"),
            (false, true)
        );
        assert_eq!(
            interpret_check(Some(1), "error: update denied"),
            (false, true)
        );
        assert_eq!(
            interpret_check(Some(1), "cannot reach registry for updates"),
            (false, true)
        );
    }

    #[test]
    fn trims_successful_mutation_stdout() {
        let output = cli::CliOutput {
            stdout: "installed\n\n".into(),
            stderr: String::new(),
            success: true,
            code: Some(0),
        };
        assert_eq!(accept_mutation(output).unwrap(), "installed");
    }

    #[test]
    fn installs_every_skill_when_none_selected() {
        let mut r = req("global", false);
        r.skills.clear();
        let args = build_add_args(&r).unwrap();
        let skill_pos = args.iter().position(|a| a == "-s").unwrap();
        assert_eq!(args[skill_pos + 1], "*");
    }

    #[test]
    fn rejects_unknown_scope_in_every_builder() {
        let mut r = req("workspace", false);
        r.skills.clear();
        assert!(build_add_args(&r).is_err());
        assert!(build_remove_args("x", "workspace").is_err());
        assert!(build_check_args("workspace").is_err());
        assert!(build_update_args("workspace").is_err());
    }

    #[test]
    fn strips_ansi_sequences_before_parsing() {
        let raw = "\u{1b}[36m  one\u{1b}[0m\n\u{1b}[2m    First skill\u{1b}[0m\n";
        let skills = parse_available_skills(raw);
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "one");
        assert_eq!(skills[0].description.as_deref(), Some("First skill"));
    }

    #[test]
    fn treats_missing_exit_code_as_failure() {
        assert_eq!(interpret_check(None, "check timed out"), (false, true));
        assert_eq!(interpret_check(Some(2), "boom"), (false, true));
    }
}

#[cfg(test)]
mod env_status_tests {
    use super::*;
    use std::sync::Arc;

    use tokio::sync::Notify;

    fn done_status() -> cli::CliStatus {
        cli::CliStatus {
            available: true,
            cli_version: Some("1.0.0".to_string()),
            node_version: Some("v20.0.0".to_string()),
            command: Some("skills".to_string()),
            error: None,
        }
    }

    #[tokio::test]
    async fn env_status_probes_outside_the_cache_lock() {
        let service = Arc::new(SkillsService::new());
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let task_service = service.clone();
        let task_started = started.clone();
        let task_release = release.clone();
        let handle = tokio::spawn(async move {
            task_service
                .env_status_with(move || {
                    let started = task_started.clone();
                    let release = task_release.clone();
                    async move {
                        started.notify_one();
                        release.notified().await;
                        done_status()
                    }
                })
                .await
        });

        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap_or_else(|_| panic!("env probe never started"));

        let acquired =
            tokio::time::timeout(Duration::from_millis(200), service.env_cache.lock()).await;
        let lock_was_free = acquired.is_ok();
        drop(acquired);
        assert!(lock_was_free, "env cache lock held during CLI probe");

        release.notify_one();
        let joined = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .unwrap_or_else(|_| panic!("env_status did not finish"));
        let status = joined.unwrap_or_else(|e| panic!("env_status join error: {e}"));
        assert!(status.available);

        // 成功结果缓存命中，不再触发探测。
        let cached = service
            .env_status_with(|| async { panic!("cache hit expected") })
            .await;
        assert!(cached.available);
    }
}

