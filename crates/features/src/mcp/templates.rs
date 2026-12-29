use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::mcp::config::{ConfirmationMode, ToolConfig};

pub const TOOL_RISK_SAFE: &str = "safe";
pub const TOOL_RISK_WARNING: &str = "warning";
pub const TOOL_RISK_HIGH: &str = "high";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTemplateEnv {
    pub key: String,
    pub required: bool,
    pub sensitive: bool,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTemplateTool {
    pub name: String,
    pub description: String,
    pub risk: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub package: String,
    pub command: String,
    pub args: Vec<String>,
    pub tools: Vec<McpTemplateTool>,
    pub required_env: Vec<McpTemplateEnv>,
    pub source: String,
    pub tags: Vec<String>,
}

fn env(key: &str, required: bool, description: &str) -> McpTemplateEnv {
    McpTemplateEnv {
        key: key.to_string(),
        required,
        sensitive: crate::mcp::config::is_sensitive_key(key),
        description: description.to_string(),
    }
}

fn tool(name: &str, description: &str, risk: &str) -> McpTemplateTool {
    McpTemplateTool {
        name: name.to_string(),
        description: description.to_string(),
        risk: risk.to_string(),
    }
}

fn npx_template(
    id: &str,
    name: &str,
    description: &str,
    package: &str,
    tools: Vec<McpTemplateTool>,
    required_env: Vec<McpTemplateEnv>,
    tags: &[&str],
) -> McpTemplate {
    McpTemplate {
        id: id.to_string(),
        name: name.to_string(),
        description: description.to_string(),
        package: package.to_string(),
        command: "npx".to_string(),
        args: vec!["-y".to_string(), package.to_string()],
        tools,
        required_env,
        source: "builtin".to_string(),
        tags: tags.iter().map(|tag| (*tag).to_string()).collect(),
    }
}

pub fn builtin_templates() -> Vec<McpTemplate> {
    vec![
        npx_template(
            "github",
            "GitHub API",
            "Read repositories, issues and pull requests, and manage GitHub resources.",
            "@anthropic/mcp-server-github",
            vec![
                tool(
                    "search_repos",
                    "Search repositories by keyword.",
                    TOOL_RISK_SAFE,
                ),
                tool(
                    "get_file_contents",
                    "Read files from a repository.",
                    TOOL_RISK_SAFE,
                ),
                tool(
                    "create_issue",
                    "Create a new issue in a repository.",
                    TOOL_RISK_WARNING,
                ),
                tool(
                    "create_repo",
                    "Create a new repository for the account.",
                    TOOL_RISK_HIGH,
                ),
            ],
            vec![env(
                "GITHUB_TOKEN",
                true,
                "Personal access token with repository scopes.",
            )],
            &["git", "github", "issues"],
        ),
        npx_template(
            "filesystem",
            "Filesystem",
            "Read and write files within explicitly allowed directories.",
            "@modelcontextprotocol/server-filesystem",
            vec![
                tool(
                    "read_file",
                    "Read a file from an allowed directory.",
                    TOOL_RISK_SAFE,
                ),
                tool(
                    "list_directory",
                    "List files in an allowed directory.",
                    TOOL_RISK_SAFE,
                ),
                tool("write_file", "Write content to a file.", TOOL_RISK_WARNING),
                tool("delete_file", "Delete a file from disk.", TOOL_RISK_HIGH),
            ],
            Vec::new(),
            &["files", "local", "filesystem"],
        ),
        npx_template(
            "playwright",
            "Playwright",
            "Drive a real browser for navigation, snapshots and interaction tests.",
            "@playwright/mcp",
            vec![
                tool("navigate", "Open a URL in the browser.", TOOL_RISK_SAFE),
                tool(
                    "snapshot",
                    "Capture an accessibility snapshot of the page.",
                    TOOL_RISK_SAFE,
                ),
                tool("click", "Click an element on the page.", TOOL_RISK_WARNING),
                tool(
                    "evaluate",
                    "Run JavaScript in the page context.",
                    TOOL_RISK_HIGH,
                ),
            ],
            Vec::new(),
            &["browser", "playwright", "web"],
        ),
        npx_template(
            "slack",
            "Slack",
            "Read channels and post messages in a Slack workspace.",
            "@anthropic/mcp-server-slack",
            vec![
                tool("list_channels", "List accessible channels.", TOOL_RISK_SAFE),
                tool(
                    "read_channel",
                    "Read recent messages from a channel.",
                    TOOL_RISK_SAFE,
                ),
                tool(
                    "post_message",
                    "Post a message to a channel.",
                    TOOL_RISK_WARNING,
                ),
                tool(
                    "delete_message",
                    "Delete a previously posted message.",
                    TOOL_RISK_HIGH,
                ),
            ],
            vec![env("SLACK_TOKEN", true, "Slack bot or user token.")],
            &["slack", "chat", "messaging"],
        ),
        npx_template(
            "postgres",
            "PostgreSQL",
            "Inspect schemas and run read-only SQL queries against PostgreSQL.",
            "@modelcontextprotocol/server-postgres",
            vec![
                tool(
                    "list_tables",
                    "List tables in the database.",
                    TOOL_RISK_SAFE,
                ),
                tool(
                    "describe_table",
                    "Describe columns of a table.",
                    TOOL_RISK_SAFE,
                ),
                tool("query", "Execute a SQL query.", TOOL_RISK_WARNING),
                tool(
                    "execute",
                    "Execute a mutating SQL statement.",
                    TOOL_RISK_HIGH,
                ),
            ],
            vec![env("POSTGRES_URL", true, "PostgreSQL connection URL.")],
            &["database", "postgres", "sql"],
        ),
    ]
}

pub fn find_template(id: &str) -> Option<McpTemplate> {
    let target = id.to_ascii_lowercase();
    builtin_templates()
        .into_iter()
        .find(|item| item.id.to_ascii_lowercase() == target)
}

pub fn template_for_command(command: &str, args: &[String]) -> Option<McpTemplate> {
    let joined = format!("{} {}", command, args.join(" ")).to_ascii_lowercase();
    builtin_templates().into_iter().find(|template| {
        let package = template.package.to_ascii_lowercase();
        let id = template.id.to_ascii_lowercase();
        let exact_package = args.iter().any(|arg| {
            let value = arg.to_ascii_lowercase();
            value == package || value.starts_with(&format!("{}@", package))
        });
        exact_package || joined.contains(&format!("{}-mcp-server", id))
    })
}

pub fn template_tool_configs(template: &McpTemplate) -> HashMap<String, ToolConfig> {
    template
        .tools
        .iter()
        .map(|tool| {
            (
                tool.name.clone(),
                ToolConfig {
                    enabled: tool.risk != TOOL_RISK_HIGH,
                    confirmation: default_confirmation_for_risk(&tool.risk),
                },
            )
        })
        .collect()
}

pub fn default_confirmation_for_risk(risk: &str) -> ConfirmationMode {
    match risk {
        TOOL_RISK_HIGH | TOOL_RISK_WARNING => ConfirmationMode::ConfirmOnce,
        _ => ConfirmationMode::AutoAllow,
    }
}

#[cfg(test)]
mod tests {
    use super::{builtin_templates, find_template, template_tool_configs};
    use crate::mcp::config::ConfirmationMode;

    #[test]
    fn builtin_templates_contain_curated_servers_and_metadata() {
        let templates = builtin_templates();
        assert!(templates.len() >= 4);
        for template in &templates {
            assert!(!template.id.is_empty());
            assert!(!template.name.is_empty());
            assert!(!template.description.is_empty());
            assert!(!template.command.is_empty());
            assert!(!template.package.is_empty());
            assert!(!template.tools.is_empty());
            assert_eq!(template.source, "builtin");
        }
        let github = find_template("github").expect("github template");
        assert_eq!(github.command, "npx");
        assert!(github
            .args
            .iter()
            .any(|arg| arg == "@anthropic/mcp-server-github"));
        assert!(github
            .required_env
            .iter()
            .any(|env| env.key == "GITHUB_TOKEN" && env.required && env.sensitive));
        let slack = find_template("slack").expect("slack template");
        assert_eq!(slack.package, "@anthropic/mcp-server-slack");
        assert!(slack
            .required_env
            .iter()
            .any(|env| env.key == "SLACK_TOKEN" && env.required));
        let playwright = find_template("playwright").expect("playwright template");
        assert!(playwright.required_env.is_empty());
    }

    #[test]
    fn template_tool_configs_disable_high_risk_and_require_confirmation_for_warnings() {
        let github = find_template("github").expect("github template");
        let configs = template_tool_configs(&github);
        let create_repo = configs.get("create_repo").expect("create_repo config");
        assert!(!create_repo.enabled);
        let create_issue = configs.get("create_issue").expect("create_issue config");
        assert!(create_issue.enabled);
        assert_eq!(create_issue.confirmation, ConfirmationMode::ConfirmOnce);
        let search_repos = configs.get("search_repos").expect("search_repos config");
        assert!(search_repos.enabled);
        assert_eq!(search_repos.confirmation, ConfirmationMode::AutoAllow);
    }
}
