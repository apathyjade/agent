use agent_core::error::{AppError, Result};

use super::cli;
use super::RepoSkill;
use crate::skills::list;

pub fn parse_available_skills(stdout: &str) -> Vec<RepoSkill> {
    let clean = strip_ansi(stdout);
    let lines: Vec<&str> = clean.lines().map(str::trim_end).collect();

    let has_header = lines
        .iter()
        .any(|line| is_available_skills_header(strip_frame_glyphs(line).trim()));

    let mut rows: Vec<(usize, String)> = Vec::new();
    let mut header_depth: Option<usize> = None;
    let mut started = !has_header;

    for line in lines {
        let stripped = strip_frame_glyphs(line);
        let text = stripped.trim();
        if text.is_empty() {
            continue;
        }
        let depth = stripped.chars().take_while(|c| *c == ' ').count();
        if is_available_skills_header(text) {
            started = true;
            header_depth = Some(depth);
            continue;
        }
        if !started
            || is_noise_line(text)
            || is_rule_line(text)
            || !text.chars().any(char::is_alphanumeric)
        {
            continue;
        }
        rows.push((depth, text.to_string()));
    }

    let mut skills: Vec<RepoSkill> = Vec::new();
    let mut i = 0;

    while i < rows.len() {
        let (depth, text) = &rows[i];

        if let Some((name, description)) = split_inline_row(text) {
            skills.push(RepoSkill {
                name: name.to_string(),
                description: Some(description.to_string()),
            });
            i += 1;
            continue;
        }

        if rows.get(i + 1).is_some_and(|(next, _)| next > depth) {
            let mut parts: Vec<String> = Vec::new();
            let mut j = i + 1;
            while j < rows.len() && rows[j].0 > *depth {
                parts.push(rows[j].1.clone());
                j += 1;
            }
            skills.push(RepoSkill {
                name: text.clone(),
                description: Some(parts.join(" ")),
            });
            i = j;
            continue;
        }

        if header_depth.is_some_and(|header| *depth <= header) {
            i += 1;
            continue;
        }

        skills.push(RepoSkill {
            name: text.clone(),
            description: None,
        });
        i += 1;
    }

    skills
}

fn split_inline_row(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == b' ' && bytes[i + 1] == b' ' {
            let name = text[..i].trim();
            let description = text[i..].trim();
            if !name.is_empty() && !description.is_empty() {
                return Some((name, description));
            }
        }
    }
    None
}

fn is_available_skills_header(text: &str) -> bool {
    text.trim().to_lowercase().starts_with("available skills")
}

fn is_noise_line(text: &str) -> bool {
    let lower = text.to_lowercase();
    is_available_skills_header(text)
        || lower.contains("use --skill")
        || (lower.starts_with("found ") && lower.contains("skill"))
        || [
            "source:",
            "local path",
            "fetching",
            "selected",
            "installing",
            "installed",
            "security",
            "done",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn is_rule_line(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_whitespace() || c == '-' || ('\u{2500}'..='\u{257F}').contains(&c))
}

fn is_frame_glyph(c: char) -> bool {
    matches!(c, '│' | '└' | '├' | '◇' | '●' | '•' | 'ℹ')
}

fn strip_frame_glyphs(line: &str) -> &str {
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches(' ');
        match trimmed.chars().next() {
            Some(c) if is_frame_glyph(c) => {
                rest = &trimmed[c.len_utf8()..];
            }
            _ => return rest,
        }
    }
}

pub(super) fn accept_listing(
    success: bool,
    entries: Vec<list::RawListEntry>,
    failure_detail: String,
) -> Result<Vec<list::RawListEntry>> {
    if success || !entries.is_empty() {
        return Ok(entries);
    }

    Err(AppError::Skill(format!(
        "`skills list` failed: {}",
        failure_detail
    )))
}

pub(super) fn dedupe_entries(entries: Vec<list::RawListEntry>) -> Vec<list::RawListEntry> {
    let mut seen = std::collections::HashSet::new();
    entries
        .into_iter()
        .filter(|entry| seen.insert((entry.scope.clone(), entry.name.clone())))
        .collect()
}

pub(super) fn combine_output(output: &cli::CliOutput) -> String {
    let stdout = output.stdout.trim_end();
    let stderr = output.stderr.trim_end();

    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout.to_string(),
        (true, false) => stderr.to_string(),
        (false, false) => format!("{stdout}\n{stderr}"),
    }
}

pub(super) fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }

        match chars.peek().copied() {
            Some('[') => {
                chars.next();
                for next in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                while let Some(next) = chars.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' {
                        if chars.peek() == Some(&'\\') {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }

    out
}

pub(super) fn cli_failure_detail(output: &cli::CliOutput) -> String {
    let stderr = output
        .stderr
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty());
    match stderr {
        Some(line) => line.to_string(),
        None => output
            .code
            .map(|code| format!("exit code {code}"))
            .unwrap_or_else(|| "unknown error".to_string()),
    }
}
