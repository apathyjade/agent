use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::mcp::config::TransportType;
use crate::mcp::templates::{
    builtin_templates, McpTemplate, McpTemplateEnv, McpTemplateTool, TOOL_RISK_HIGH,
    TOOL_RISK_SAFE, TOOL_RISK_WARNING,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpMarketItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: String,
    pub transport: TransportType,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub package: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub required_env: Vec<McpTemplateEnv>,
    #[serde(default)]
    pub tools: Vec<McpTemplateTool>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub stars: Option<u64>,
    #[serde(default)]
    pub downloads: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpMarketSearchResult {
    pub items: Vec<McpMarketItem>,
    pub total: usize,
    pub page: u32,
    pub page_size: u32,
    pub source: String,
    pub degraded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketSource {
    Builtin,
    Smithery,
    Npm,
    Community,
}

impl MarketSource {
    pub fn parse(value: Option<&str>) -> Self {
        match value
            .unwrap_or("builtin")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "smithery" => MarketSource::Smithery,
            "npm" => MarketSource::Npm,
            "community" | "awesome" => MarketSource::Community,
            _ => MarketSource::Builtin,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            MarketSource::Builtin => "builtin",
            MarketSource::Smithery => "smithery",
            MarketSource::Npm => "npm",
            MarketSource::Community => "community",
        }
    }
}

fn linear_http_item() -> McpMarketItem {
    McpMarketItem {
        id: "linear-http".to_string(),
        name: "Linear (HTTP)".to_string(),
        description: "Manage Linear issues and projects over Streamable HTTP.".to_string(),
        source: "builtin".to_string(),
        transport: TransportType::StreamableHttp,
        command: String::new(),
        args: Vec::new(),
        package: String::new(),
        url: Some("https://mcp.linear.app/mcp".to_string()),
        required_env: vec![McpTemplateEnv {
            key: "LINEAR_API_KEY".to_string(),
            required: true,
            sensitive: true,
            description: "Linear personal API key.".to_string(),
        }],
        tools: vec![
            tool("list_issues", "List issues in a workspace.", TOOL_RISK_SAFE),
            tool("create_issue", "Create a new issue.", TOOL_RISK_WARNING),
            tool(
                "delete_issue",
                "Delete an issue permanently.",
                TOOL_RISK_HIGH,
            ),
        ],
        tags: vec![
            "linear".to_string(),
            "issues".to_string(),
            "http".to_string(),
        ],
        stars: None,
        downloads: None,
    }
}

fn tool(name: &str, description: &str, risk: &str) -> McpTemplateTool {
    McpTemplateTool {
        name: name.to_string(),
        description: description.to_string(),
        risk: risk.to_string(),
    }
}

fn item_from_template(template: McpTemplate) -> McpMarketItem {
    McpMarketItem {
        id: template.id,
        name: template.name,
        description: template.description,
        source: "builtin".to_string(),
        transport: TransportType::Stdio,
        command: template.command,
        args: template.args,
        package: template.package,
        url: None,
        required_env: template.required_env,
        tools: template.tools,
        tags: template.tags,
        stars: None,
        downloads: None,
    }
}

pub fn builtin_market_items() -> Vec<McpMarketItem> {
    let mut items: Vec<McpMarketItem> = builtin_templates()
        .into_iter()
        .map(item_from_template)
        .collect();
    items.push(linear_http_item());
    items
}

fn matches_query(item: &McpMarketItem, query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return true;
    }
    item.id.to_ascii_lowercase().contains(&query)
        || item.name.to_ascii_lowercase().contains(&query)
        || item.description.to_ascii_lowercase().contains(&query)
        || item
            .tags
            .iter()
            .any(|tag| tag.to_ascii_lowercase().contains(&query))
}

pub fn search_builtin_market(query: &str, page: u32, page_size: u32) -> McpMarketSearchResult {
    let page = page.max(1);
    let page_size = page_size.clamp(1, 100);
    let filtered: Vec<McpMarketItem> = builtin_market_items()
        .into_iter()
        .filter(|item| matches_query(item, query))
        .collect();
    let total = filtered.len();
    let start = ((page - 1) as usize).saturating_mul(page_size as usize);
    let items = filtered
        .into_iter()
        .skip(start)
        .take(page_size as usize)
        .collect();
    McpMarketSearchResult {
        items,
        total,
        page,
        page_size,
        source: "builtin".to_string(),
        degraded: false,
    }
}

pub fn find_builtin_market_item(server_id: &str) -> Option<McpMarketItem> {
    let target = server_id.trim().to_ascii_lowercase();
    builtin_market_items()
        .into_iter()
        .find(|item| item.id.to_ascii_lowercase() == target)
}

pub async fn search_market_source(
    source: MarketSource,
    query: &str,
    page: u32,
    page_size: u32,
    base_url: Option<&str>,
) -> Vec<McpMarketItem> {
    if source == MarketSource::Builtin {
        return search_builtin_market(query, page, page_size).items;
    }
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .connect_timeout(Duration::from_secs(3))
        .build()
    {
        Ok(client) => client,
        Err(_) => return Vec::new(),
    };
    let page = page.max(1);
    let page_size = page_size.clamp(1, 100);
    let offset = (page - 1) * page_size;
    let response = match source {
        MarketSource::Smithery => {
            let base = base_url.unwrap_or("https://api.smithery.ai/v1");
            let url = format!(
                "{}/servers?q={}&pageSize={}&page={}",
                base.trim_end_matches('/'),
                urlencode(query),
                page_size,
                page
            );
            client.get(url).send().await
        }
        MarketSource::Npm => {
            let base = base_url.unwrap_or("https://registry.npmjs.org");
            let url = format!(
                "{}/-/v1/search?text={}&size={}&from={}",
                base.trim_end_matches('/'),
                urlencode(query),
                page_size,
                offset
            );
            client.get(url).send().await
        }
        MarketSource::Community => {
            let base = base_url.unwrap_or(
                "https://raw.githubusercontent.com/punkpeye/awesome-mcp-servers/main/servers.json",
            );
            client.get(base).send().await
        }
        MarketSource::Builtin => return search_builtin_market(query, page, page_size).items,
    };
    let response = match response {
        Ok(response) if response.status().is_success() => response,
        _ => return Vec::new(),
    };
    let text = match response.text().await {
        Ok(text) => text,
        Err(_) => return Vec::new(),
    };
    let value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    parse_remote_items(source, &value, query, page_size)
}

fn parse_remote_items(
    source: MarketSource,
    value: &serde_json::Value,
    query: &str,
    page_size: u32,
) -> Vec<McpMarketItem> {
    let raw_items = value
        .as_array()
        .cloned()
        .or_else(|| value.get("servers").and_then(|v| v.as_array()).cloned())
        .or_else(|| value.get("items").and_then(|v| v.as_array()).cloned())
        .or_else(|| value.get("objects").and_then(|v| v.as_array()).cloned())
        .or_else(|| value.get("packages").and_then(|v| v.as_array()).cloned())
        .unwrap_or_default();
    let query_lower = query.trim().to_ascii_lowercase();
    raw_items
        .iter()
        .filter_map(|entry| remote_item(source, entry))
        .filter(|item| {
            query_lower.is_empty()
                || item.id.to_ascii_lowercase().contains(&query_lower)
                || item.name.to_ascii_lowercase().contains(&query_lower)
        })
        .take(page_size as usize)
        .collect()
}

fn remote_item(source: MarketSource, entry: &serde_json::Value) -> Option<McpMarketItem> {
    let package = entry.get("package");
    let package_name = package
        .and_then(|p| p.get("name"))
        .or_else(|| entry.get("packageName"))
        .or_else(|| entry.get("name"))
        .and_then(|v| v.as_str())?
        .to_string();
    let id = entry
        .get("qualifiedName")
        .or_else(|| entry.get("id"))
        .or_else(|| entry.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or(&package_name)
        .split('/')
        .next_back()
        .unwrap_or(&package_name)
        .to_string();
    let name = entry
        .get("displayName")
        .or_else(|| entry.get("title"))
        .or_else(|| entry.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or(&id)
        .to_string();
    let description = entry
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let downloads = entry.get("downloads").and_then(|v| v.as_u64()).or_else(|| {
        entry
            .get("downloads")
            .and_then(|v| v.get("monthly"))
            .and_then(|v| v.as_u64())
    });
    let url = entry
        .get("url")
        .or_else(|| entry.get("remoteUrl"))
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let transport = if url.is_some() {
        TransportType::StreamableHttp
    } else {
        TransportType::Stdio
    };
    Some(McpMarketItem {
        id,
        name,
        description,
        source: source.as_str().to_string(),
        transport,
        command: if transport.is_http() {
            String::new()
        } else {
            "npx".to_string()
        },
        args: if transport.is_http() {
            Vec::new()
        } else {
            vec!["-y".to_string(), package_name.clone()]
        },
        package: package_name,
        url,
        required_env: Vec::new(),
        tools: Vec::new(),
        tags: vec![source.as_str().to_string()],
        stars: None,
        downloads,
    })
}

fn urlencode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_market_search_filters_and_paginates() {
        let result = search_builtin_market("github", 1, 20);
        assert!(result.items.iter().any(|item| item.id == "github"));
        assert!(result.total >= result.items.len());
        let filtered = search_builtin_market("zzz-no-match", 1, 20);
        assert!(filtered.items.is_empty());
        let first = search_builtin_market("", 1, 2);
        assert_eq!(first.items.len(), 2);
        assert!(first.total > 2);
        let second = search_builtin_market("", 2, 2);
        assert_eq!(second.items.len(), 2);
        assert_ne!(first.items[0].id, second.items[0].id);
    }

    #[test]
    fn builtin_market_includes_streamable_http_entry() {
        let item = find_builtin_market_item("linear-http").expect("linear http item");
        assert_eq!(item.transport, TransportType::StreamableHttp);
        assert_eq!(item.url.as_deref(), Some("https://mcp.linear.app/mcp"));
        assert!(item
            .required_env
            .iter()
            .any(|env| env.key == "LINEAR_API_KEY"));
    }

    #[test]
    fn builtin_templates_are_exposed_with_tool_metadata() {
        let result = search_builtin_market("github", 1, 20);
        let github = result
            .items
            .iter()
            .find(|item| item.id == "github")
            .expect("github item");
        assert_eq!(github.source, "builtin");
        assert!(!github.tools.is_empty());
        assert!(!github.command.is_empty());
        assert!(github.tags.iter().any(|tag| tag == "github"));
    }

    #[tokio::test]
    async fn remote_market_failure_degrades_to_empty_list() {
        let items = search_market_source(
            MarketSource::Smithery,
            "github",
            1,
            20,
            Some("http://127.0.0.1:9"),
        )
        .await;
        assert!(items.is_empty());
    }
}
