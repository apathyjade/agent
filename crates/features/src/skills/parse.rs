//! CLI 输出解析：ANSI 清洗、表格/框架符号解析与列表接受判定。

use agent_core::error::{AppError, Result};

use super::cli;
use super::RepoSkill;
use crate::skills::list;

/// 解析 `skills add <source> --list` 打印的技能列表。
///
/// 应用内以管道方式调用 CLI，因此会观察到两种渲染：
///
/// * 带边框的多行行：名称一行，随后是缩进更深的描述行；
/// * 单行行：`name   description` 在同一行。
///
/// 两者前面都可能有标题（`Available Skills`）与噪声（`Source:`、
/// `Fetching`、`Found N skills` 等）。存在 `Available Skills` 标题时从标题
/// 之后开始解析，否则考虑所有非噪声行。标题与噪声行永远不会被当作技能返回。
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

        // 单行形式：第一段连续 2 个以上空格分隔名称与描述。
        if let Some((name, description)) = split_inline_row(text) {
            skills.push(RepoSkill {
                name: name.to_string(),
                description: Some(description.to_string()),
            });
            i += 1;
            continue;
        }

        // 多行形式：下一行缩进更深，说明本行是名称，后续更深的行是它的
        // （可能换行的）描述。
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

        // 与标题同深度的裸行是残留装饰，不是技能。
        if header_depth.is_some_and(|header| *depth <= header) {
            i += 1;
            continue;
        }

        // 技能深度上的其他行按「只有名称、没有描述」处理。
        skills.push(RepoSkill {
            name: text.clone(),
            description: None,
        });
        i += 1;
    }

    skills
}

/// 在第一段连续两个以上空格处切分单行列表行。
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

/// 列表起始标题，包括 `Available Skills:`、`Available Skills (5)` 等变体。
fn is_available_skills_header(text: &str) -> bool {
    text.trim().to_lowercase().starts_with("available skills")
}

/// 绝不能被误认为技能的标题/进度行。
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

/// 纯边框/分隔线：只含制表符、破折号或空格。
fn is_rule_line(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_whitespace() || c == '-' || ('\u{2500}'..='\u{257F}').contains(&c))
}

/// CLI 在每行内容前加的边框符号。单行渲染以 `ℹ` 开头。
fn is_frame_glyph(c: char) -> bool {
    matches!(c, '│' | '└' | '├' | '◇' | '●' | '•' | 'ℹ')
}

/// 去掉行首的边框符号，同时保留符号之后的正文缩进。
///
/// 符号前的空格会随符号一起消耗；若后面没有符号，则保留原始前导空格，
/// 使纯缩进的测试样例仍具有可度量的深度。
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

/// 判断一次 `skills list` 调用是否可用。
///
/// 退出码 0 始终接受。非零退出只有在仍产出至少一个条目时才接受；失败运行
/// 返回空列表在界面上与「没有安装技能」无法区分，因此作为错误返回并附带
/// CLI 失败细节。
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

/// 每个 `(scope, name)` 组合只保留第一行。
pub(super) fn dedupe_entries(entries: Vec<list::RawListEntry>) -> Vec<list::RawListEntry> {
    let mut seen = std::collections::HashSet::new();
    entries
        .into_iter()
        .filter(|entry| seen.insert((entry.scope.clone(), entry.name.clone())))
        .collect()
}

/// 用换行连接 stdout 与 stderr（两者都有时）。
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

/// 去除 CLI 输出中的 ANSI 转义序列（CSI 与 OSC）。
///
/// 每次调用都设置了 `NO_COLOR=1`，但 npx 与部分 shim 在 stdout 是管道时
/// 仍会输出颜色，因此解析前先清洗。
pub(super) fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }

        match chars.peek().copied() {
            // CSI：ESC [ ... 结束字节在 0x40..=0x7e
            Some('[') => {
                chars.next();
                for next in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&next) {
                        break;
                    }
                }
            }
            // OSC：ESC ] ... BEL 或 ESC \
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
            // 其他转义序列：丢弃 ESC 及其后一个字符。
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }

    out
}

/// 描述一次失败 CLI 调用的单行可操作信息。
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
