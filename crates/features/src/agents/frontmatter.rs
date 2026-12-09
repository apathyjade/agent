//! 通用 YAML frontmatter 切分：返回元数据映射与正文。
//!
//! 与 `skills::frontmatter` 同源规则，但这里保留完整映射供 agent 定义使用。

use serde_yaml::{Mapping, Value};

/// 切出 frontmatter 与正文；缺失或闭合失败时返回 `None`。
pub fn split(text: &str) -> Option<(Mapping, String)> {
    // 去 BOM、归一化换行，使 LF/CRLF 行为一致。
    let source = text.strip_prefix('\u{feff}').unwrap_or(text);
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");

    let after_open = normalized.strip_prefix("---")?;
    let after_open = after_open.strip_prefix('\n')?;

    let mut offset = 0usize;
    let mut yaml_end = None;
    let mut body_start = None;
    for line in after_open.split_inclusive('\n') {
        if line.trim() == "---" {
            yaml_end = Some(offset);
            body_start = Some(offset + line.len());
            break;
        }
        offset += line.len();
    }
    let (yaml_end, body_start) = (yaml_end?, body_start?);

    let yaml = &after_open[..yaml_end];
    let body = after_open[body_start..]
        .trim_start_matches('\n')
        .to_string();

    if yaml.trim().is_empty() {
        return Some((Mapping::new(), body));
    }

    match serde_yaml::from_str::<Value>(yaml).ok()? {
        Value::Mapping(map) => Some((map, body)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_frontmatter_and_body() {
        let (data, body) = split("---\nmode: subagent\n---\n\nBody\n").expect("frontmatter");
        assert_eq!(
            data.get(Value::String("mode".into()))
                .and_then(Value::as_str),
            Some("subagent")
        );
        assert_eq!(body, "Body\n");
    }

    #[test]
    fn rejects_missing_or_unclosed_frontmatter() {
        assert!(split("# Title\nBody").is_none());
        assert!(split("---\nmode: subagent\n").is_none());
    }

    #[test]
    fn tolerates_crlf_and_bom() {
        let (data, body) =
            split("\u{feff}---\r\nmode: subagent\r\n---\r\nBody").expect("frontmatter");
        assert!(data.contains_key(Value::String("mode".into())));
        assert_eq!(body, "Body");
    }
}
