//! agent 定义的结构化字段模型：校验、Markdown 渲染与解析。
//!
//! 供管理页表单与源码双模式共用：表单一侧经 [`validate_fields`] /
//! [`render_markdown`] 落成 Markdown，源码一侧经 [`parse_markdown`] /
//! [`validate_raw_for_id`] 校验。

use agent_engine::agents_catalog::agent_def::{
    AgentDef, AgentMode, AgentSource, ModelSpec, PermissionRule,
};
use serde::{Deserialize, Serialize};
use serde_yaml::{Mapping, Value};

use super::discovery::parse_agent;

/// 管理页表单可编辑的字段集合。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentFields {
    pub description: String,
    pub mode: AgentMode,
    #[serde(default)]
    pub model: Option<ModelSpec>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub mcp_servers: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<PermissionRule>,
    #[serde(default)]
    pub steps: Option<usize>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub system: String,
}

/// 从已解析的 [`AgentDef`] 提取可编辑字段。
pub fn fields_from_def(def: &AgentDef) -> AgentFields {
    AgentFields {
        description: def.description.clone(),
        mode: def.mode,
        model: def.model.clone(),
        tools: def.tools.clone().unwrap_or_default(),
        skills: def.skills.clone().unwrap_or_default(),
        mcp_servers: def.mcp_servers.clone().unwrap_or_default(),
        permissions: def.permissions.clone(),
        steps: def.steps,
        hidden: def.hidden,
        color: def.color.clone(),
        disabled: def.disabled,
        system: def.system.clone(),
    }
}

/// 校验表单字段：说明非空、步数至少 1、模型两端非空、权限规则非空。
pub fn validate_fields(fields: &AgentFields) -> Result<(), String> {
    if fields.description.trim().is_empty() {
        return Err("description must not be empty".to_string());
    }
    if fields.steps == Some(0) {
        return Err("steps must be at least 1".to_string());
    }
    if let Some(model) = &fields.model {
        if model.provider.trim().is_empty() || model.model.trim().is_empty() {
            return Err("model provider and model must not be empty".to_string());
        }
    }
    for rule in &fields.permissions {
        if rule.action.trim().is_empty() || rule.resource.trim().is_empty() {
            return Err("permission action and resource must not be empty".to_string());
        }
    }
    Ok(())
}

fn key(name: &str) -> Value {
    Value::String(name.to_string())
}

/// 把字段渲染为 Markdown 文档（YAML frontmatter + 正文）。
///
/// 不写 `name`；默认值（`false` / 空数组 / 无）省略；正文字符串归一化换行并去掉前导空行。
pub fn render_markdown(fields: &AgentFields) -> Result<String, String> {
    validate_fields(fields)?;

    let mut map = Mapping::new();
    map.insert(
        key("description"),
        Value::String(fields.description.clone()),
    );
    map.insert(key("mode"), Value::String(fields.mode.as_str().to_string()));
    if let Some(model) = &fields.model {
        map.insert(
            key("model"),
            serde_yaml::to_value(model).map_err(|error| error.to_string())?,
        );
    }
    if !fields.tools.is_empty() {
        map.insert(
            key("tools"),
            serde_yaml::to_value(&fields.tools).map_err(|error| error.to_string())?,
        );
    }
    if !fields.skills.is_empty() {
        map.insert(
            key("skills"),
            serde_yaml::to_value(&fields.skills).map_err(|error| error.to_string())?,
        );
    }
    if !fields.mcp_servers.is_empty() {
        map.insert(
            key("mcp_servers"),
            serde_yaml::to_value(&fields.mcp_servers).map_err(|error| error.to_string())?,
        );
    }
    if !fields.permissions.is_empty() {
        map.insert(
            key("permissions"),
            serde_yaml::to_value(&fields.permissions).map_err(|error| error.to_string())?,
        );
    }
    if let Some(steps) = fields.steps {
        map.insert(key("steps"), Value::from(steps));
    }
    if fields.hidden {
        map.insert(key("hidden"), Value::Bool(true));
    }
    if let Some(color) = fields
        .color
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        map.insert(key("color"), Value::String(color.to_string()));
    }
    if fields.disabled {
        map.insert(key("disabled"), Value::Bool(true));
    }

    let yaml = serde_yaml::to_string(&Value::Mapping(map)).map_err(|error| error.to_string())?;
    let body = fields
        .system
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_start_matches('\n')
        .to_string();
    Ok(format!("---\n{yaml}---\n{body}"))
}

/// 解析 Markdown 文档为字段并校验。
pub fn parse_markdown(raw: &str) -> Result<AgentFields, String> {
    let def = parse_agent(raw, "", AgentSource::Builtin)?;
    let fields = fields_from_def(&def);
    validate_fields(&fields)?;
    Ok(fields)
}

/// 校验源码模式文本：语法合法且 frontmatter 若含 `name` 必须与目标 id 一致。
pub fn validate_raw_for_id(raw: &str, id: &str) -> Result<(), String> {
    let def = parse_agent(raw, id, AgentSource::Global)?;
    if def.id != id {
        return Err(format!(
            "frontmatter name `{}` does not match target id `{}`",
            def.id, id
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_engine::agents_catalog::agent_def::Effect;

    fn full_fields() -> AgentFields {
        AgentFields {
            description: "审阅代码".into(),
            mode: AgentMode::Subagent,
            model: Some(ModelSpec {
                provider: "openai".into(),
                model: "gpt-5".into(),
                variant: Some("high".into()),
            }),
            tools: vec!["read".into(), "grep".into()],
            skills: vec!["code-review".into()],
            mcp_servers: vec!["github".into()],
            permissions: vec![PermissionRule {
                action: "edit".into(),
                resource: "src/**".into(),
                effect: Effect::Ask,
            }],
            steps: Some(12),
            hidden: true,
            color: Some("#ff0000".into()),
            disabled: true,
            system: "你是审阅者。\n\n逐条列出问题。".into(),
        }
    }

    #[test]
    fn render_then_parse_round_trips_fields() {
        let fields = full_fields();
        let raw = render_markdown(&fields).expect("render");
        let parsed = parse_markdown(&raw).expect("parse");
        assert_eq!(parsed, fields);
    }

    #[test]
    fn render_omits_default_and_empty_fields() {
        let fields = AgentFields {
            description: "最小".into(),
            mode: AgentMode::Primary,
            model: None,
            tools: Vec::new(),
            skills: Vec::new(),
            mcp_servers: Vec::new(),
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            disabled: false,
            system: "正文".into(),
        };
        let raw = render_markdown(&fields).expect("render");
        assert!(raw.starts_with("---\n"));
        for key in [
            "name:",
            "skills:",
            "hidden:",
            "disabled:",
            "steps:",
            "model:",
        ] {
            assert!(!raw.contains(key), "raw should omit {key}: {raw}");
        }
        let parsed = parse_markdown(&raw).expect("parse");
        assert_eq!(parsed, fields);
    }

    #[test]
    fn render_normalizes_leading_blank_lines_and_round_trips() {
        let mut fields = full_fields();
        fields.system = "\n\nBody\r\nline".into();
        let raw = render_markdown(&fields).expect("render");
        let parsed = parse_markdown(&raw).expect("parse");
        assert_eq!(parsed.system, "Body\nline");
    }

    #[test]
    fn validate_fields_rejects_bad_input() {
        let mut bad = full_fields();
        bad.description = "   ".into();
        assert!(validate_fields(&bad).is_err());

        let mut bad = full_fields();
        bad.steps = Some(0);
        assert!(validate_fields(&bad).is_err());

        let mut bad = full_fields();
        bad.model = Some(ModelSpec {
            provider: String::new(),
            model: "x".into(),
            variant: None,
        });
        assert!(validate_fields(&bad).is_err());

        let mut bad = full_fields();
        bad.permissions[0].action = String::new();
        assert!(validate_fields(&bad).is_err());

        assert!(validate_fields(&full_fields()).is_ok());
    }

    #[test]
    fn parse_markdown_rejects_missing_frontmatter() {
        assert!(parse_markdown("# no frontmatter").is_err());
    }

    #[test]
    fn validate_raw_for_id_rejects_conflicting_name() {
        let raw = "---\nname: other\ndescription: x\n---\nB";
        let err = validate_raw_for_id(raw, "target").expect_err("must reject");
        assert!(err.contains("other"), "err should mention other: {err}");
        assert!(err.contains("target"), "err should mention target: {err}");

        let ok = "---\ndescription: x\n---\nB";
        assert!(validate_raw_for_id(ok, "target").is_ok());
    }

    #[test]
    fn fields_from_def_flattens_options() {
        let def = AgentDef {
            id: "x".into(),
            description: "d".into(),
            mode: AgentMode::All,
            model: None,
            system: "s".into(),
            tools: Some(vec!["read".into()]),
            skills: None,
            mcp_servers: None,
            permissions: Vec::new(),
            steps: None,
            hidden: false,
            color: None,
            source: AgentSource::Builtin,
            disabled: false,
        };
        let fields = fields_from_def(&def);
        assert_eq!(fields.tools, vec!["read".to_string()]);
        assert!(fields.skills.is_empty());
        assert!(fields.mcp_servers.is_empty());
        assert_eq!(fields.system, "s");
    }
}
