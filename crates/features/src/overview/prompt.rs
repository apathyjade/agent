//! 项目概况提示词组装与分节解析。

use std::collections::BTreeMap;

use super::facts::Facts;
use super::fingerprint::sha256_hex;
use super::store::SECTION_NAMES;

/// 按固定 `## <section>` 标题切分；未知标题忽略，缺失节补空串。
pub fn parse_sections(markdown: &str) -> BTreeMap<String, String> {
    let mut sections: BTreeMap<String, String> = SECTION_NAMES
        .iter()
        .map(|name| ((*name).to_string(), String::new()))
        .collect();
    let mut current: Option<String> = None;

    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let title = rest
                .trim()
                .trim_end_matches('#')
                .trim()
                .to_lowercase();
            if SECTION_NAMES.contains(&title.as_str()) {
                current = Some(title);
            } else {
                current = None;
            }
            continue;
        }
        if let Some(name) = &current {
            if let Some(entry) = sections.get_mut(name) {
                if !entry.is_empty() {
                    entry.push('\n');
                }
                entry.push_str(line);
            }
        }
    }

    for value in sections.values_mut() {
        *value = value.trim().to_string();
    }
    sections
}

fn facts_json(facts: &Facts) -> String {
    serde_json::to_string_pretty(facts).unwrap_or_default()
}

/// 首次生成 user prompt：L1 事实 JSON + 关键文档摘录。
pub fn build_initial_user_prompt(facts: &Facts, docs_excerpt: &str) -> String {
    format!(
        "# 项目事实（L1）\n```json\n{}\n```\n\n# 关键文档摘录\n{}\n",
        facts_json(facts),
        docs_excerpt
    )
}

/// 增量修订 user prompt：新 L1 事实 + 旧 L2 分节 + 变更信号 + 文档摘录。
pub fn build_update_user_prompt(
    facts: &Facts,
    old_sections: &BTreeMap<String, String>,
    change_signal: &str,
    docs_excerpt: &str,
) -> String {
    let mut old = String::new();
    for name in SECTION_NAMES {
        let body = old_sections.get(name).map(String::as_str).unwrap_or("");
        old.push_str(&format!("## {name}\n{body}\n\n"));
    }
    format!(
        "# 旧概况分节\n{old}\n# 变更信号\n{change_signal}\n\n# 项目事实（L1）\n```json\n{}\n```\n\n# 关键文档摘录\n{}\n",
        facts_json(facts),
        docs_excerpt
    )
}

/// 输入摘要：facts JSON + docs_excerpt 的 sha256（写 inputs_digest）。
pub fn inputs_digest(facts: &Facts, docs_excerpt: &str) -> String {
    let input = format!("{}\n{}", facts_json(facts), docs_excerpt);
    sha256_hex(input.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overview::facts;

    fn sample_facts(root: &std::path::Path) -> Facts {
        facts::collect(root, 2).expect("facts")
    }

    #[test]
    fn overview_prompt_parse_sections_handles_headers_and_noise() {
        let markdown = "前言\n## Overview\n项目概述\n## STRUCTURE\n目录结构\n## unknown\n忽略\n## entrypoints\n入口\n## Conventions\n约定\n## docs\n文档";
        let sections = parse_sections(markdown);
        assert_eq!(sections.len(), 5);
        assert_eq!(sections["overview"], "项目概述");
        assert_eq!(sections["structure"], "目录结构");
        assert_eq!(sections["entrypoints"], "入口");
        assert_eq!(sections["conventions"], "约定");
        assert_eq!(sections["docs"], "文档");
        assert!(!sections["overview"].contains("忽略"));
    }

    #[test]
    fn overview_prompt_parse_sections_fills_missing() {
        let sections = parse_sections("## overview\nonly");
        assert_eq!(sections["overview"], "only");
        assert_eq!(sections["structure"], "");
        assert_eq!(sections.len(), 5);
    }

    #[test]
    fn overview_prompt_update_contains_old_signal_and_new_facts() {
        let root = std::env::temp_dir().join(format!(
            "agent-overview-prompt-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(root.join("src")).expect("mkdir");
        std::fs::write(root.join("src/lib.rs"), "pub fn a() {}\n").expect("write");
        let f = sample_facts(&root);
        let mut old = BTreeMap::new();
        old.insert("overview".to_string(), "OLD_OVERVIEW".to_string());
        let prompt = build_update_user_prompt(&f, &old, "changed: src/lib.rs", "DOC_EXCERPT");
        assert!(prompt.contains("OLD_OVERVIEW"));
        assert!(prompt.contains("changed: src/lib.rs"));
        assert!(prompt.contains("lib.rs"));
        assert!(prompt.contains("DOC_EXCERPT"));

        let initial = build_initial_user_prompt(&f, "DOC");
        assert!(initial.contains("lib.rs"));
        assert!(initial.contains("DOC"));
        assert!(!inputs_digest(&f, "DOC").is_empty());
        assert_eq!(inputs_digest(&f, "DOC"), inputs_digest(&f, "DOC"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
