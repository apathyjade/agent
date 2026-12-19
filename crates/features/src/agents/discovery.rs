//! agent 文件发现、解析与合并。

use std::path::{Path, PathBuf};

use agent_engine::agents_catalog::agent_def::{
    AgentCatalog, AgentDef, AgentMode, AgentSource, ModelSpec, PermissionRule,
};
use serde::Deserialize;

use super::frontmatter;

/// frontmatter 的字段子集；缺省值由 `AgentDef` 的默认语义补齐。
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct AgentFrontmatter {
    name: Option<String>,
    description: Option<String>,
    mode: Option<AgentMode>,
    model: Option<ModelSpec>,
    tools: Option<Vec<String>>,
    skills: Option<Vec<String>>,
    mcp_servers: Option<Vec<String>>,
    permissions: Vec<PermissionRule>,
    steps: Option<usize>,
    hidden: bool,
    color: Option<String>,
    disabled: bool,
}

/// 路径相对根目录的 id：去掉 `.md`，分隔符统一为 `/`。
pub fn id_from_path(root: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(root).unwrap_or(file);
    let text = rel.to_string_lossy().replace('\\', "/");
    text.strip_suffix(".md").unwrap_or(&text).to_string()
}

/// 解析单个 agent 文档；frontmatter 缺失或字段非法时返回错误。
pub fn parse_agent(text: &str, id_hint: &str, source: AgentSource) -> Result<AgentDef, String> {
    let (data, body) =
        frontmatter::split(text).ok_or_else(|| "missing or malformed frontmatter".to_string())?;
    let fm: AgentFrontmatter =
        serde_yaml::from_value(serde_yaml::Value::Mapping(data)).map_err(|e| e.to_string())?;

    Ok(AgentDef {
        id: fm.name.unwrap_or_else(|| id_hint.to_string()),
        description: fm.description.unwrap_or_default(),
        mode: fm.mode.unwrap_or(AgentMode::Primary),
        model: fm.model,
        system: body,
        tools: fm.tools,
        skills: fm.skills,
        mcp_servers: fm.mcp_servers,
        permissions: fm.permissions,
        steps: fm.steps,
        hidden: fm.hidden,
        color: fm.color,
        source,
        disabled: fm.disabled,
    })
}

/// 项目与全局目录的全部文件定义：全局在前、项目在后。
pub fn discover(project_root: &Path, global_root: &Path) -> Vec<AgentDef> {
    let mut out = collect(global_root, AgentSource::Global);
    out.extend(collect(
        project_root,
        AgentSource::Project(project_root.to_path_buf()),
    ));
    out
}

/// 合并两组定义；同名 id 由 `AgentCatalog::from_defs` 保证后到覆盖。
pub fn merge(global: Vec<AgentDef>, project: Vec<AgentDef>) -> Vec<AgentDef> {
    global.into_iter().chain(project).collect()
}

/// 种子 + 全局 + 项目，构建完整目录。
pub fn load_catalog(project_root: &Path, global_root: &Path) -> AgentCatalog {
    let mut defs = AgentCatalog::builtin_seeds();
    defs.extend(collect(global_root, AgentSource::Global));
    defs.extend(collect(
        project_root,
        AgentSource::Project(project_root.to_path_buf()),
    ));
    AgentCatalog::from_defs(defs)
}

fn collect(root: &Path, source: AgentSource) -> Vec<AgentDef> {
    let mut out = Vec::new();
    if root.is_dir() {
        walk(root, root, &source, &mut out);
    }
    out
}

fn walk(root: &Path, dir: &Path, source: &AgentSource, out: &mut Vec<AgentDef>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            log::warn!("cannot read agents dir '{}': {}", dir.display(), error);
            return;
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, source, out);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                log::warn!("cannot read agent file '{}': {}", path.display(), error);
                continue;
            }
        };
        let id_hint = id_from_path(root, &path);
        match parse_agent(&text, &id_hint, source.clone()) {
            Ok(def) => out.push(def),
            Err(error) => log::warn!("skip agent '{}': {}", path.display(), error),
        }
    }
}

/// 让定义路径满足类型引用，避免未使用告警。
pub type AgentPath = PathBuf;

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("agent_{name}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn parses_frontmatter_name_overrides_path_id() {
        let raw = "---\nname: team/reviewer\ndescription: reviews code\nmode: subagent\n---\nReview only.";
        let def = parse_agent(raw, "ignored", AgentSource::Global).expect("parse");
        assert_eq!(def.id, "team/reviewer");
        assert_eq!(def.description, "reviews code");
        assert_eq!(def.mode, AgentMode::Subagent);
        assert_eq!(def.system, "Review only.");
    }

    #[test]
    fn defaults_mode_to_primary() {
        let raw = "---\ndescription: plain\n---\nBody";
        let def = parse_agent(raw, "plain", AgentSource::Global).expect("parse");
        assert_eq!(def.mode, AgentMode::Primary);
        assert_eq!(def.id, "plain");
    }

    #[test]
    fn parses_skills_and_mcp_servers_from_frontmatter() {
        let raw = "---\ndescription: reviews code\nmode: subagent\nskills: [skill-a, skill-b]\nmcp_servers: [github]\n---\nBody";
        let def = parse_agent(raw, "reviewer", AgentSource::Global).expect("parse");
        assert_eq!(
            def.skills,
            Some(vec!["skill-a".to_string(), "skill-b".to_string()])
        );
        assert_eq!(def.mcp_servers, Some(vec!["github".to_string()]));
    }

    #[test]
    fn defaults_skills_and_mcp_to_none() {
        let raw = "---\ndescription: plain\n---\nBody";
        let def = parse_agent(raw, "plain", AgentSource::Global).expect("parse");
        assert!(def.skills.is_none());
        assert!(def.mcp_servers.is_none());
    }

    #[test]
    fn legacy_execution_section_is_ignored() {
        let raw = "---\ndescription: plain\nmode: subagent\nexecution:\n  intent_id: x\n  tools: [read]\n---\nBody";
        let def = parse_agent(raw, "plain", AgentSource::Global).expect("parse");
        assert_eq!(def.mode, AgentMode::Subagent);
    }

    #[test]
    fn invalid_effect_is_rejected() {
        let raw = "---\ndescription: x\npermissions:\n  - action: edit\n    resource: '*'\n    effect: maybe\n---\nBody";
        assert!(parse_agent(raw, "x", AgentSource::Global).is_err());
    }

    #[test]
    fn discover_reads_nested_and_skips_invalid() {
        let root = temp_dir("agents_discover");
        std::fs::create_dir_all(root.join("team")).expect("mkdir");
        std::fs::write(
            root.join("team").join("reviewer.md"),
            "---\nmode: subagent\ndescription: review\n---\nBody",
        )
        .expect("write reviewer");
        std::fs::write(root.join("bad.md"), "no frontmatter").expect("write bad");

        let defs = discover(&root, &root.join("missing-global"));
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].id, "team/reviewer");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn project_overrides_global_same_id() {
        let global = temp_dir("agents_global");
        let project = temp_dir("agents_project");
        std::fs::write(
            global.join("reviewer.md"),
            "---\nmode: subagent\ndescription: global\n---\nG",
        )
        .expect("write global");
        std::fs::write(
            project.join("reviewer.md"),
            "---\nmode: subagent\ndescription: project\n---\nP",
        )
        .expect("write project");

        let catalog = load_catalog(&project, &global);
        assert_eq!(
            catalog
                .get("reviewer")
                .map(|agent| agent.def.description.as_str()),
            Some("project")
        );
        let _ = std::fs::remove_dir_all(&global);
        let _ = std::fs::remove_dir_all(&project);
    }
}
