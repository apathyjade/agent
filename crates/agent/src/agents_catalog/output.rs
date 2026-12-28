use serde_json::{json, Value};

use crate::agents_catalog::profile::AgentProfile;

pub const METADATA_SCHEMA_VERSION: &str = "1";

const METADATA_FENCE_LANG: &str = "metadata";

pub fn schema_root(profile: &AgentProfile) -> &str {
    let schema = profile.output_schema;
    let end = schema
        .char_indices()
        .find(|(_, ch)| matches!(ch, '{' | '[' | ':' | ' '))
        .map(|(index, _)| index)
        .unwrap_or(schema.len());
    let root = schema[..end].trim();
    if root.is_empty() {
        "output"
    } else {
        root
    }
}

pub fn metadata_instruction(profile: &AgentProfile) -> String {
    format!(
        "## 输出元数据\n\
         完成后，在回复末尾附上一个标记为 `{lang}` 的 JSON 围栏代码块：\n\
         ```{lang}\n\
         {{{root}: ...}}\n\
         ```\n\
         根键必须是 `{root}`，结构必须符合：{schema}\n\
         不要重命名键，也不要在代码块外再包其他文字。",
        lang = METADATA_FENCE_LANG,
        root = schema_root(profile),
        schema = profile.output_schema
    )
}

fn is_metadata_fence(line: &str) -> bool {
    line.trim()
        .strip_prefix("```")
        .map(|rest| {
            let rest = rest.trim_start();
            rest == METADATA_FENCE_LANG
                || rest
                    .strip_prefix(METADATA_FENCE_LANG)
                    .is_some_and(|tail| tail.starts_with(char::is_whitespace))
        })
        .unwrap_or(false)
}

fn is_closing_fence(line: &str) -> bool {
    line.trim() == "```"
}

pub fn split_metadata(content: &str) -> (String, Option<Value>) {
    let mut kept: Vec<&str> = Vec::new();
    let mut payload: Option<Value> = None;
    let mut in_block = false;
    let mut block_lines: Vec<&str> = Vec::new();
    let mut fence_line: Option<&str> = None;

    for line in content.lines() {
        if in_block {
            if is_closing_fence(line) {
                in_block = false;
                fence_line = None;
                if payload.is_none() {
                    payload = serde_json::from_str(&block_lines.join("\n")).ok();
                }
            } else {
                block_lines.push(line);
            }
            continue;
        }

        if payload.is_none() && is_metadata_fence(line) {
            in_block = true;
            fence_line = Some(line);
            block_lines.clear();
            continue;
        }

        kept.push(line);
    }

    if in_block {
        if let Some(fence) = fence_line {
            kept.push(fence);
        }
        kept.extend(block_lines);
    }

    let content = kept.join("\n");
    (content.trim_end().to_string(), payload)
}

pub fn build_metadata(profile: &AgentProfile, payload: Option<Value>) -> Value {
    if payload.is_none() {
        log::warn!(
            "worker '{}' returned no parsable metadata block; storing null payload",
            profile.name
        );
    }
    let root = schema_root(profile);

    let payload = payload.map(|value| match value {
        Value::Object(mut object) => object.remove(root).unwrap_or(Value::Object(object)),
        other => other,
    });

    let mut object = serde_json::Map::new();
    object.insert("schema_version".to_string(), json!(METADATA_SCHEMA_VERSION));
    object.insert("role".to_string(), json!(profile.name));
    object.insert(root.to_string(), payload.unwrap_or(Value::Null));
    Value::Object(object)
}

pub fn context_prompt(context: Option<&Value>, summary: Option<&str>) -> Option<String> {
    let summary = summary.map(str::trim).filter(|text| !text.is_empty());
    let mut parts: Vec<String> = Vec::new();

    if let Some(context) = context {
        if !context.is_null() {
            let rendered = serde_json::to_string(context).unwrap_or_else(|_| context.to_string());
            parts.push(format!("[上游元数据]\n{}", rendered));
        }
    }
    if let Some(summary) = summary {
        parts.push(format!("[摘要]\n{}", summary));
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents_catalog::profile::{EDITOR, EXPLORER, PLANNER, RESEARCHER, REVIEWER, RUNNER};

    #[test]
    fn schema_root_is_read_from_each_builtin_profile() {
        assert_eq!(schema_root(&PLANNER), "plan");
        assert_eq!(schema_root(&EXPLORER), "findings");
        assert_eq!(schema_root(&EDITOR), "files_changed");
        assert_eq!(schema_root(&RUNNER), "commands");
        assert_eq!(schema_root(&REVIEWER), "verdict");
        assert_eq!(schema_root(&RESEARCHER), "sources");
    }

    #[test]
    fn metadata_instruction_names_the_root_and_schema() {
        let instruction = metadata_instruction(&EDITOR);
        assert!(instruction.contains("files_changed"));
        assert!(instruction.contains(EDITOR.output_schema));
        assert!(instruction.contains("```metadata"));
    }

    #[test]
    fn split_metadata_extracts_payload_and_strips_the_block() {
        let content = "changed two files\n\n```metadata\n{\"files_changed\":[{\"path\":\"a.rs\",\"kind\":\"edit\",\"summary\":\"rename\"}]}\n```\n";

        let (text, payload) = split_metadata(content);

        assert_eq!(text, "changed two files");
        let payload = payload.expect("应解析出 payload");
        assert_eq!(payload["files_changed"][0]["path"], "a.rs");
    }

    #[test]
    fn split_metadata_ignores_invalid_or_foreign_blocks() {
        let invalid = "answer\n```metadata\n{not json}\n```\n";
        let (text, payload) = split_metadata(invalid);
        assert!(payload.is_none(), "非法 JSON 不应被采纳");
        assert!(!text.contains("{not json}"), "块本身仍应被移除");

        let foreign = "answer\n```json\n{\"a\":1}\n```\n";
        let (text, payload) = split_metadata(foreign);
        assert!(payload.is_none());
        assert!(text.contains("```json"), "非 metadata 块应原样保留");
    }

    #[test]
    fn unclosed_block_is_kept_as_text() {
        let content = "answer\n```metadata\n{\"files_changed\":[]}";

        let (text, payload) = split_metadata(content);

        assert!(payload.is_none());
        assert!(text.contains("```metadata"));
    }

    #[test]
    fn build_metadata_extracts_the_root_key() {
        let metadata = build_metadata(
            &RUNNER,
            Some(json!({"commands": [{"cmd": "ls", "exit": 0}]})),
        );

        assert_eq!(metadata["schema_version"], METADATA_SCHEMA_VERSION);
        assert_eq!(metadata["role"], "runner");
        assert_eq!(metadata["commands"][0]["cmd"], "ls");
        assert!(metadata.get("payload").is_none(), "不应保留额外包装层");
    }

    #[test]
    fn build_metadata_keeps_a_direct_payload() {
        let metadata = build_metadata(&EXPLORER, Some(json!([{"path": "lib.rs"}])));

        assert_eq!(metadata["findings"][0]["path"], "lib.rs");
    }

    #[test]
    fn missing_payload_becomes_null() {
        let metadata = build_metadata(&EXPLORER, None);

        assert_eq!(metadata["schema_version"], METADATA_SCHEMA_VERSION);
        assert!(metadata["findings"].is_null());
    }

    #[test]
    fn context_prompt_renders_json_and_summary() {
        let prompt = context_prompt(
            Some(&json!({"findings": [{"path": "lib.rs"}]})),
            Some("找到 1 处实现"),
        )
        .expect("应有上下文");

        assert!(prompt.contains("[上游元数据]"));
        assert!(prompt.contains("\"lib.rs\""));
        assert!(prompt.contains("[摘要]"));
        assert!(prompt.contains("找到 1 处实现"));
    }

    #[test]
    fn context_prompt_is_none_without_input() {
        assert!(context_prompt(None, None).is_none());
        assert!(context_prompt(None, Some("   ")).is_none());
        assert!(context_prompt(Some(&Value::Null), None).is_none());
    }
}
