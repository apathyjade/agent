//! `fetch` 工具：抓取 URL 并把 HTML 转成可读文本。
//!
//! 只允许 http/https。非 2xx 也返回正文，交给调用方判断。正文超过 5 MB 会被
//! 截断，正文再按 `start` / `max_chars` 分页，末尾给出下一页的 `start`。

use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

/// 正文上限：5 MB。
const MAX_BODY_BYTES: usize = 5 * 1024 * 1024;
/// 分页默认与上限。
const DEFAULT_MAX_CHARS: usize = 20_000;
const MAX_CHARS_CAP: usize = 200_000;

/// fetch 参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FetchArgs {
    /// 要抓取的 URL，仅支持 http/https。
    pub url: String,
    /// `text` 时把 HTML 转文本；`html` 保留原始标记。默认 `text`。
    pub format: Option<String>,
    /// 正文分页起点（字节偏移）。
    pub start: Option<usize>,
    /// 单次返回的最大字符数，默认 20000，上限 200000。
    pub max_chars: Option<usize>,
}

/// fetch 工具。
#[derive(Clone, Copy, Debug, Default)]
pub struct Fetch;

impl Tool for Fetch {
    const NAME: &'static str = "fetch";
    type Args = FetchArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "Fetch a URL and return its status, content type and (for HTML) readable text".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<FetchArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Fetch")
            .with_read_only(true)
            .with_destructive(false)
            .with_open_world(true)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let url = reqwest::Url::parse(&args.url)
            .map_err(|e| ToolExecutionError::invalid_args(format!("invalid url: {e}")))?;
        let scheme = url.scheme();
        if scheme != "http" && scheme != "https" {
            return Err(ToolExecutionError::other(
                "only http/https URLs are supported",
            ));
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(format!("agent/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| ToolExecutionError::other(format!("failed to build http client: {e}")))?;

        let resp = client
            .get(url.clone())
            .send()
            .await
            .map_err(|e| ToolExecutionError::network(format!("request failed: {e}")))?;
        let status = resp.status();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| ToolExecutionError::network(format!("failed to read body: {e}")))?;
        let total = bytes.len();
        let body_bytes = &bytes[..total.min(MAX_BODY_BYTES)];
        let raw = String::from_utf8_lossy(body_bytes).into_owned();

        let format = args.format.as_deref().unwrap_or("text");
        let body = if converts_html(&content_type, format) {
            html_to_text(&raw)
        } else {
            raw
        };

        let start = args.start.unwrap_or(0);
        let max_chars = args.max_chars.unwrap_or(DEFAULT_MAX_CHARS);
        let page = paginate_text(&body, start, max_chars);

        Ok(format!(
            "url={} status={} type={} bytes={}\n\n{}",
            url,
            status.as_u16(),
            content_type,
            total,
            page
        ))
    }
}

/// 判断是否需要把正文从 HTML 转为文本。
pub fn converts_html(content_type: &str, format: &str) -> bool {
    content_type.to_ascii_lowercase().contains("html") && format == "text"
}

fn block_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)<(script|style|noscript)\b[^>]*>.*?</(script|style|noscript)\s*>")
            .unwrap()
    })
}

fn break_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)<\s*/?\s*(br|p|div|li|ul|ol|tr|table|h[1-6]|section|article|header|footer|pre|blockquote)\b[^>]*>",
        )
        .unwrap()
    })
}

fn tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<[^>]+>").unwrap())
}

fn blank_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\n{3,}").unwrap())
}

fn numeric_entity_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"&#(?:([0-9]+)|[xX]([0-9a-fA-F]+));").unwrap())
}

/// 把 HTML 粗转为纯文本：去脚本样式、块级标签转换行、去标签、解码实体。
pub fn html_to_text(html: &str) -> String {
    let without_blocks = block_regex().replace_all(html, " ");
    let with_breaks = break_regex().replace_all(&without_blocks, "\n");
    let without_tags = tag_regex().replace_all(&with_breaks, "");
    let decoded = decode_entities(&without_tags);
    let trimmed = decoded.trim();
    blank_regex().replace_all(trimmed, "\n\n").to_string()
}

fn decode_entities(text: &str) -> String {
    let numeric = numeric_entity_regex().replace_all(text, |caps: &regex::Captures| {
        let code = if let Some(dec) = caps.get(1) {
            dec.as_str().parse::<u32>().ok()
        } else {
            caps.get(2)
                .and_then(|hex| u32::from_str_radix(hex.as_str(), 16).ok())
        };
        code.and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default()
    });
    // `&amp;` 最后解码，避免二次解码。
    numeric
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// 按字符区间分页，末尾附脚注。
pub fn paginate_text(text: &str, start: usize, max_chars: usize) -> String {
    let n = text.len();
    let max = max_chars.clamp(1, MAX_CHARS_CAP);
    let mut s = start.min(n);
    while s < n && !text.is_char_boundary(s) {
        s += 1;
    }
    let mut e = (s + max).min(n);
    while e < n && !text.is_char_boundary(e) {
        e += 1;
    }
    format!(
        "{}\n\n--- showing {s}..{e} of {n} chars; call again with start={e} ---",
        &text[s..e]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_to_text_strips_scripts_and_decodes_entities() {
        let html = "<style>.x{}</style><p>A &amp; B</p><script>bad()</script><div>C</div>";
        let text = html_to_text(html);
        assert!(text.contains("A & B"), "{text}");
        assert!(!text.contains("bad()"), "{text}");
        assert!(!text.contains(".x{}"), "{text}");
        assert!(text.lines().count() >= 2, "{text}");
    }

    #[test]
    fn json_is_not_rewritten() {
        assert!(!converts_html("application/json", "text"));
        assert!(converts_html("text/html; charset=utf-8", "text"));
        assert!(!converts_html("text/html", "html"));
    }

    #[test]
    fn pagination_reports_next_start() {
        let text = "x".repeat(100);
        let page = paginate_text(&text, 0, 10);
        assert!(page.contains("showing 0..10 of 100"), "{page}");
        assert!(page.contains("start=10"), "{page}");
    }
}
