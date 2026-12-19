//! 极简 frontmatter 解析：只认 `---` 包围的 `key: value` 行。

use std::collections::BTreeMap;

/// 解析 frontmatter，返回（字段表，正文）。缺少合法头或未闭合时返回 `None`。
pub fn parse(text: &str) -> Option<(BTreeMap<String, String>, String)> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;

    let mut fields = BTreeMap::new();
    let mut cursor = rest;
    loop {
        let (line, after) = split_line(cursor);
        if line.trim() == "---" {
            return Some((fields, after.trim().to_string()));
        }
        if let Some((key, value)) = line.split_once(':') {
            fields.insert(
                key.trim().to_string(),
                value.trim().trim_matches('"').to_string(),
            );
        }
        if after.len() == cursor.len() {
            return None;
        }
        cursor = after;
    }
}

fn split_line(text: &str) -> (&str, &str) {
    match text.find('\n') {
        Some(index) => (&text[..index], &text[index + 1..]),
        None => (text, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fields_and_body() {
        let (fields, body) =
            parse("---\nid: a.b\ntitle: 标题\n---\n正文\n第二行\n").expect("parse");
        assert_eq!(fields.get("id").map(String::as_str), Some("a.b"));
        assert_eq!(body, "正文\n第二行");
    }

    #[test]
    fn rejects_missing_frontmatter() {
        assert!(parse("正文").is_none());
        assert!(parse("---\nid: a.b\n").is_none());
    }
}
