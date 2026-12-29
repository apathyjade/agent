use serde::{Deserialize, Serialize};

use crate::mcp::config::is_sensitive_key;
use crate::mcp::templates::{template_for_command, McpTemplateEnv};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedMcpCommand {
    pub command: String,
    pub args: Vec<String>,
    pub suggested_name: String,
    pub template_id: Option<String>,
    pub required_env: Vec<McpTemplateEnv>,
    pub raw_input: String,
}

fn tokenize(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in input.chars() {
        match quote {
            Some(active) => {
                if ch == active {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    has_token = true;
                } else if ch.is_whitespace() {
                    if has_token {
                        tokens.push(std::mem::take(&mut current));
                        has_token = false;
                    }
                } else {
                    current.push(ch);
                    has_token = true;
                }
            }
        }
    }
    if quote.is_some() {
        return Err("unterminated quote in MCP command".to_string());
    }
    if has_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn normalize_command(token: &str) -> String {
    let lower = token.to_ascii_lowercase();
    let stripped = lower
        .strip_suffix(".cmd")
        .or_else(|| lower.strip_suffix(".exe"))
        .unwrap_or(&lower);
    if stripped == "python3" {
        "python".to_string()
    } else {
        stripped.to_string()
    }
}

fn service_from_package(package: &str) -> Option<String> {
    let without_version = package.split('@').next_back().unwrap_or(package);
    let trimmed = package.trim_end_matches('/');
    let leaf = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    let leaf = if leaf.is_empty() {
        without_version.to_ascii_lowercase()
    } else {
        leaf
    };
    let service = leaf
        .strip_prefix("mcp-server-")
        .or_else(|| leaf.strip_suffix("-mcp-server"))
        .or_else(|| leaf.strip_suffix(".py"))
        .or_else(|| leaf.strip_suffix(".js"))
        .unwrap_or(&leaf)
        .trim_matches('-')
        .to_string();
    if service.is_empty() {
        None
    } else {
        Some(service)
    }
}

fn display_name(service: &str) -> String {
    let mut chars = service.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => service.to_string(),
    }
}

fn is_env_like(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    upper.ends_with("_TOKEN")
        || upper.ends_with("_API_KEY")
        || upper.ends_with("_SECRET")
        || upper.ends_with("_KEY")
        || is_sensitive_key(key)
}

fn env_from_key(key: &str) -> McpTemplateEnv {
    McpTemplateEnv {
        key: key.to_string(),
        required: true,
        sensitive: true,
        description: format!("Value for environment variable {}.", key),
    }
}

fn explicit_env_keys(args: &[String]) -> Vec<String> {
    let mut keys = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let candidate = if arg == "-e" || arg == "--env" {
            index += 1;
            args.get(index).cloned()
        } else {
            arg.strip_prefix("--env=").map(str::to_string)
        };
        if let Some(raw) = candidate {
            let key = raw.split('=').next().unwrap_or("").trim().to_string();
            if !key.is_empty() && is_env_like(&key) && !keys.contains(&key) {
                keys.push(key);
            }
        }
        index += 1;
    }
    keys
}

fn merge_env(target: &mut Vec<McpTemplateEnv>, incoming: McpTemplateEnv) {
    if !target.iter().any(|existing| existing.key == incoming.key) {
        target.push(incoming);
    }
}

fn package_token(args: &[String]) -> Option<&str> {
    args.iter()
        .find(|arg| !arg.starts_with('-'))
        .map(String::as_str)
}

pub fn parse_command(input: &str) -> Result<ParsedMcpCommand, String> {
    let raw_input = input.trim().to_string();
    let tokens = tokenize(&raw_input)?;
    if tokens.is_empty() {
        return Err("MCP command is empty".to_string());
    }

    let first = tokens[0].clone();
    let (command, args) = if first.starts_with('@') || first.contains('/') {
        let mut args = vec!["-y".to_string()];
        args.extend(tokens.clone());
        ("npx".to_string(), args)
    } else {
        let command = normalize_command(&first);
        (command, tokens[1..].to_vec())
    };

    match command.as_str() {
        "npx" | "uvx" => {
            if package_token(&args).is_none() {
                return Err(format!("{command} requires a package argument"));
            }
        }
        "python" | "node" => {
            if args.is_empty() || args[0].starts_with('-') {
                return Err(format!("{command} requires a script path"));
            }
        }
        "docker" => {
            if args.first().map(String::as_str) != Some("run") || args.len() < 2 {
                return Err("docker command must start with 'docker run'".to_string());
            }
        }
        other => return Err(format!("unsupported MCP command '{other}'")),
    }

    let template = template_for_command(&command, &args);
    let package = package_token(&args);
    let service = template.as_ref().map(|item| item.id.clone()).or_else(|| {
        let token = package?;
        if token.starts_with('-') {
            None
        } else {
            service_from_package(token)
        }
    });

    let mut required_env: Vec<McpTemplateEnv> = template
        .as_ref()
        .map(|item| item.required_env.clone())
        .unwrap_or_default();
    if template.is_none() {
        if let Some(service_name) = &service {
            if package
                .map(|token| token.to_ascii_lowercase().contains("mcp-server-"))
                .unwrap_or(false)
            {
                let key = format!(
                    "{}_TOKEN",
                    service_name.to_ascii_uppercase().replace('-', "_")
                );
                merge_env(&mut required_env, env_from_key(&key));
            }
        }
    }
    for key in explicit_env_keys(&args) {
        merge_env(&mut required_env, env_from_key(&key));
    }

    let suggested_name = template
        .as_ref()
        .map(|item| item.name.clone())
        .or_else(|| service.as_deref().map(display_name))
        .unwrap_or_else(|| "MCP Server".to_string());

    Ok(ParsedMcpCommand {
        command,
        args,
        suggested_name,
        template_id: template.map(|item| item.id),
        required_env,
        raw_input,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_command;

    #[test]
    fn parses_npx_command_with_flags_and_package() {
        let parsed = parse_command("npx -y @anthropic/mcp-server-github").expect("parse npx");
        assert_eq!(parsed.command, "npx");
        assert_eq!(
            parsed.args,
            vec!["-y".to_string(), "@anthropic/mcp-server-github".to_string()]
        );
        assert_eq!(parsed.template_id.as_deref(), Some("github"));
        assert_eq!(parsed.suggested_name, "GitHub API");
        assert!(parsed
            .required_env
            .iter()
            .any(|env| env.key == "GITHUB_TOKEN" && env.required));
    }

    #[test]
    fn parses_uvx_python_docker_and_node_commands() {
        let uvx = parse_command("uvx mcp-server-git --repo ./").expect("parse uvx");
        assert_eq!(uvx.command, "uvx");
        assert_eq!(
            uvx.args,
            vec![
                "mcp-server-git".to_string(),
                "--repo".to_string(),
                "./".to_string()
            ]
        );

        let python =
            parse_command("python path/to/server.py --transport stdio").expect("parse python");
        assert_eq!(python.command, "python");
        assert_eq!(
            python.args,
            vec![
                "path/to/server.py".to_string(),
                "--transport".to_string(),
                "stdio".to_string()
            ]
        );

        let docker = parse_command("docker run -i --rm ghcr.io/github/github-mcp-server")
            .expect("parse docker");
        assert_eq!(docker.command, "docker");
        assert_eq!(
            docker.args,
            vec![
                "run".to_string(),
                "-i".to_string(),
                "--rm".to_string(),
                "ghcr.io/github/github-mcp-server".to_string()
            ]
        );
        assert!(docker
            .required_env
            .iter()
            .any(|env| env.key == "GITHUB_TOKEN"));

        let node = parse_command("node dist/server.js").expect("parse node");
        assert_eq!(node.command, "node");
        assert_eq!(node.args, vec!["dist/server.js".to_string()]);
    }

    #[test]
    fn completes_bare_scoped_package_with_npx_y() {
        let parsed =
            parse_command("@anthropic/mcp-server-slack").expect("parse bare scoped package");
        assert_eq!(parsed.command, "npx");
        assert_eq!(
            parsed.args,
            vec!["-y".to_string(), "@anthropic/mcp-server-slack".to_string()]
        );
        assert_eq!(parsed.template_id.as_deref(), Some("slack"));
        assert_eq!(parsed.suggested_name, "Slack");
        assert_eq!(parsed.required_env.len(), 1);
        assert_eq!(parsed.required_env[0].key, "SLACK_TOKEN");
        assert!(parsed.required_env[0].required);
        assert!(parsed.required_env[0].sensitive);
    }

    #[test]
    fn infers_env_key_from_unknown_package_service_name() {
        let parsed =
            parse_command("npx -y @acme/mcp-server-postgres").expect("parse unknown package");
        assert!(parsed.template_id.is_none());
        assert_eq!(parsed.suggested_name, "Postgres");
        assert!(parsed
            .required_env
            .iter()
            .any(|env| env.key == "POSTGRES_TOKEN"));
    }

    #[test]
    fn detects_explicit_env_flags_and_skips_duplicates() {
        let parsed = parse_command(
            "docker run -i --rm -e GITHUB_TOKEN -e LOG_LEVEL=debug ghcr.io/github/github-mcp-server",
        )
        .expect("parse docker env");
        let keys: Vec<&str> = parsed
            .required_env
            .iter()
            .map(|env| env.key.as_str())
            .collect();
        assert_eq!(keys, vec!["GITHUB_TOKEN"]);
        assert!(parsed.required_env[0].sensitive);
    }

    #[test]
    fn respects_quoted_arguments() {
        let parsed = parse_command("python \"C:\\Program Files\\mcp server.py\" --port 3000")
            .expect("parse quoted");
        assert_eq!(parsed.command, "python");
        assert_eq!(
            parsed.args,
            vec![
                "C:\\Program Files\\mcp server.py".to_string(),
                "--port".to_string(),
                "3000".to_string()
            ]
        );
    }

    #[test]
    fn rejects_empty_or_unsupported_commands() {
        assert!(parse_command("   ").is_err());
        assert!(parse_command("rm -rf /").is_err());
        assert!(parse_command("docker ps").is_err());
        assert!(parse_command("npx").is_err());
    }
}
