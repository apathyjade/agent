use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, TimeZone, Timelike, Utc};

use crate::error::{AppError, Result};

pub struct CronSchedule {
    minutes: [bool; 60],
    hours: [bool; 24],
    days_of_month: [bool; 32],
    months: [bool; 13],
    days_of_week: [bool; 7],
    dom_restricted: bool,
    dow_restricted: bool,
}

impl CronSchedule {
    pub fn parse(expr: &str) -> Result<Self> {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        if fields.len() != 5 {
            return Err(AppError::InvalidInput(format!(
                "Cron expression must have 5 fields: '{}'",
                expr
            )));
        }

        let minutes = parse_field(fields[0], 0, 59)?;
        let hours = parse_field(fields[1], 0, 23)?;
        let days = parse_field(fields[2], 1, 31)?;
        let months = parse_field(fields[3], 1, 12)?;
        let dow_raw = parse_field(fields[4], 0, 7)?;

        let mut minute_table = [false; 60];
        for value in minutes {
            minute_table[value as usize] = true;
        }
        let mut hour_table = [false; 24];
        for value in hours {
            hour_table[value as usize] = true;
        }
        let mut day_table = [false; 32];
        for value in days {
            day_table[value as usize] = true;
        }
        let mut month_table = [false; 13];
        for value in months {
            month_table[value as usize] = true;
        }
        let mut dow_table = [false; 7];
        for value in dow_raw {
            dow_table[(value % 7) as usize] = true;
        }

        Ok(Self {
            minutes: minute_table,
            hours: hour_table,
            days_of_month: day_table,
            months: month_table,
            days_of_week: dow_table,
            dom_restricted: fields[2] != "*",
            dow_restricted: fields[4] != "*",
        })
    }

    pub fn matches_local(&self, at: &NaiveDateTime) -> bool {
        if !self.minutes[at.minute() as usize]
            || !self.hours[at.hour() as usize]
            || !self.months[at.month() as usize]
        {
            return false;
        }
        let dom_ok = self.days_of_month[at.day() as usize];
        let dow_ok = self.days_of_week[at.weekday().num_days_from_sunday() as usize];
        if self.dom_restricted && self.dow_restricted {
            dom_ok || dow_ok
        } else {
            dom_ok && dow_ok
        }
    }

    pub fn next_after(&self, after: &DateTime<Utc>) -> Option<DateTime<Utc>> {
        let local_after = after.with_timezone(&Local).naive_local();
        let start = local_after
            .with_second(0)?
            .with_nanosecond(0)?
            .checked_add_signed(Duration::minutes(1))?;
        let limit = start.checked_add_signed(Duration::days(366 * 5))?;

        let mut candidate = start;
        while candidate <= limit {
            if self.matches_local(&candidate) {
                if let Some(local) = Local.from_local_datetime(&candidate).earliest() {
                    let utc = local.with_timezone(&Utc);
                    if utc > *after {
                        return Some(utc);
                    }
                }
            }
            candidate = candidate.checked_add_signed(Duration::minutes(1))?;
        }
        None
    }
}

fn parse_field(field: &str, min: u32, max: u32) -> Result<Vec<u32>> {
    let mut values = Vec::new();
    for part in field.split(',') {
        if part.is_empty() {
            return Err(AppError::InvalidInput(format!(
                "Invalid cron field '{}'",
                field
            )));
        }
        let mut segments = part.split('/');
        let base = segments.next().unwrap_or("");
        let step_token = segments.next();
        let step = match step_token {
            Some(raw) => raw
                .parse::<u32>()
                .map_err(|_| AppError::InvalidInput(format!("Invalid cron step '{}'", part)))?,
            None => 1,
        };
        if segments.next().is_some() || step == 0 {
            return Err(AppError::InvalidInput(format!(
                "Invalid cron step in '{}'",
                part
            )));
        }

        let (range_start, range_end) = if base == "*" {
            (min, max)
        } else if let Some((left, right)) = base.split_once('-') {
            let start = parse_value(left, min, max)?;
            let end = parse_value(right, min, max)?;
            if start > end {
                return Err(AppError::InvalidInput(format!(
                    "Invalid cron range '{}'",
                    part
                )));
            }
            (start, end)
        } else {
            let value = parse_value(base, min, max)?;
            if step_token.is_some() {
                (value, max)
            } else {
                (value, value)
            }
        };

        let mut value = range_start;
        while value <= range_end {
            values.push(value);
            value += step;
        }
    }
    if values.is_empty() {
        return Err(AppError::InvalidInput(format!(
            "Invalid cron field '{}'",
            field
        )));
    }
    Ok(values)
}

fn parse_value(raw: &str, min: u32, max: u32) -> Result<u32> {
    let value = raw
        .parse::<u32>()
        .map_err(|_| AppError::InvalidInput(format!("Invalid cron value '{}'", raw)))?;
    if value < min || value > max {
        return Err(AppError::InvalidInput(format!(
            "Cron value '{}' out of range {}..={}",
            raw, min, max
        )));
    }
    Ok(value)
}

pub fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern = pattern.replace('\\', "/");
    let text = text.replace('\\', "/");
    let pattern_parts: Vec<&str> = pattern.split('/').collect();
    let text_parts: Vec<&str> = text.split('/').collect();
    match_segments(&pattern_parts, &text_parts)
}

fn match_segments(pattern: &[&str], text: &[&str]) -> bool {
    if pattern.is_empty() {
        return text.is_empty();
    }
    if pattern[0] == "**" {
        if match_segments(&pattern[1..], text) {
            return true;
        }
        if !text.is_empty() && match_segments(pattern, &text[1..]) {
            return true;
        }
        return false;
    }
    if text.is_empty() {
        return false;
    }
    match_segment(pattern[0], text[0]) && match_segments(&pattern[1..], &text[1..])
}

fn match_segment(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut pattern_index = 0usize;
    let mut text_index = 0usize;
    let mut star_index: Option<usize> = None;
    let mut star_text_index = 0usize;

    while text_index < text.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == '?' || pattern[pattern_index] == text[text_index])
        {
            pattern_index += 1;
            text_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
            star_index = Some(pattern_index);
            star_text_index = text_index;
            pattern_index += 1;
        } else if let Some(star) = star_index {
            pattern_index = star + 1;
            star_text_index += 1;
            text_index = star_text_index;
        } else {
            return false;
        }
    }

    while pattern_index < pattern.len() && pattern[pattern_index] == '*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

pub fn matches_file_watch(watch_path: &str, pattern: &str, changed: &Path) -> bool {
    let root = expand_home(watch_path);
    let Some(relative) = relative_path(&root, changed) else {
        return false;
    };
    let relative_display = relative.to_string_lossy().replace('\\', "/");
    if pattern.contains('/') || pattern.contains('\\') {
        if relative_display.is_empty() {
            let name = changed
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            return glob_match(pattern, &name);
        }
        return glob_match(pattern, &relative_display);
    }
    let name = if relative_display.is_empty() {
        changed
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        relative_display
    };
    let base = Path::new(&name)
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or(name);
    glob_match(pattern, &base)
}

fn relative_path(root: &Path, changed: &Path) -> Option<PathBuf> {
    if changed == root {
        return Some(PathBuf::new());
    }
    changed.strip_prefix(root).ok().map(Path::to_path_buf)
}

pub fn expand_home(path: &str) -> PathBuf {
    if path == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(path));
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, NaiveDate, TimeZone, Timelike};

    fn local_dt(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .expect("valid date")
            .and_hms_opt(hour, minute, 0)
            .expect("valid time")
    }

    #[test]
    fn cron_matches_step_fields() {
        let schedule = CronSchedule::parse("*/5 * * * *").expect("valid cron");
        assert!(schedule.matches_local(&local_dt(2026, 1, 1, 9, 0)));
        assert!(schedule.matches_local(&local_dt(2026, 1, 1, 9, 5)));
        assert!(!schedule.matches_local(&local_dt(2026, 1, 1, 9, 3)));
    }

    #[test]
    fn cron_matches_ranges_lists_and_weekdays() {
        let schedule = CronSchedule::parse("30 8-10 * * 1-5").expect("valid cron");
        assert!(schedule.matches_local(&local_dt(2026, 1, 2, 8, 30)));
        assert!(schedule.matches_local(&local_dt(2026, 1, 2, 10, 30)));
        assert!(!schedule.matches_local(&local_dt(2026, 1, 3, 8, 30)));
        assert!(!schedule.matches_local(&local_dt(2026, 1, 2, 11, 30)));

        let list = CronSchedule::parse("0 9 1,15 * *").expect("valid cron");
        assert!(list.matches_local(&local_dt(2026, 1, 1, 9, 0)));
        assert!(list.matches_local(&local_dt(2026, 1, 15, 9, 0)));
        assert!(!list.matches_local(&local_dt(2026, 1, 2, 9, 0)));
    }

    #[test]
    fn cron_treats_seven_as_sunday() {
        let schedule = CronSchedule::parse("0 0 * * 7").expect("valid cron");
        assert!(schedule.matches_local(&local_dt(2026, 1, 4, 0, 0)));
        assert!(!schedule.matches_local(&local_dt(2026, 1, 5, 0, 0)));
    }

    #[test]
    fn cron_next_after_returns_next_local_occurrence() {
        let schedule = CronSchedule::parse("0 9 * * *").expect("valid cron");
        let base = Local
            .with_ymd_and_hms(2026, 1, 1, 8, 30, 0)
            .single()
            .expect("local time")
            .with_timezone(&Utc);
        let next_local = schedule
            .next_after(&base)
            .expect("next run")
            .with_timezone(&Local);
        assert_eq!(
            next_local.date_naive(),
            NaiveDate::from_ymd_opt(2026, 1, 1).expect("date")
        );
        assert_eq!((next_local.hour(), next_local.minute()), (9, 0));

        let exact = Local
            .with_ymd_and_hms(2026, 1, 1, 9, 0, 0)
            .single()
            .expect("local time")
            .with_timezone(&Utc);
        let next_day = schedule
            .next_after(&exact)
            .expect("next day")
            .with_timezone(&Local);
        assert_eq!(
            next_day.date_naive(),
            NaiveDate::from_ymd_opt(2026, 1, 2).expect("date")
        );
    }

    #[test]
    fn cron_next_after_respects_step() {
        let schedule = CronSchedule::parse("*/5 * * * *").expect("valid cron");
        let base = Local
            .with_ymd_and_hms(2026, 1, 1, 9, 2, 10)
            .single()
            .expect("local time")
            .with_timezone(&Utc);
        let next_local = schedule
            .next_after(&base)
            .expect("next run")
            .with_timezone(&Local);
        assert_eq!((next_local.hour(), next_local.minute()), (9, 5));
    }

    #[test]
    fn cron_rejects_invalid_expression() {
        assert!(CronSchedule::parse("61 * * * *").is_err());
        assert!(CronSchedule::parse("0 9 * *").is_err());
        assert!(CronSchedule::parse("not a cron").is_err());
        assert!(CronSchedule::parse("*/0 * * * *").is_err());
    }

    #[test]
    fn glob_matches_names_and_nested_paths() {
        assert!(glob_match("*.md", "notes.md"));
        assert!(!glob_match("*.md", "sub/notes.md"));
        assert!(glob_match("**/*.md", "sub/notes.md"));
        assert!(glob_match("**/*.md", "notes.md"));
        assert!(glob_match("report-??.pdf", "report-12.pdf"));
        assert!(!glob_match("report-??.pdf", "report-123.pdf"));
    }

    #[test]
    fn file_watch_respects_root_and_pattern() {
        let root = std::env::temp_dir().join("agent-watch-root");
        let root_text = root.to_string_lossy().to_string();
        assert!(matches_file_watch(
            &root_text,
            "*.txt",
            &root.join("note.txt")
        ));
        assert!(matches_file_watch(
            &root_text,
            "*.txt",
            &root.join("nested").join("note.txt")
        ));
        assert!(!matches_file_watch(
            &root_text,
            "*.txt",
            &root.join("note.md")
        ));
        let other = std::env::temp_dir()
            .join("agent-watch-other")
            .join("note.txt");
        assert!(!matches_file_watch(&root_text, "*.txt", &other));
        assert!(matches_file_watch(
            &root_text,
            "logs/**/*.log",
            &root.join("logs").join("a").join("b.log")
        ));
        assert!(!matches_file_watch(
            &root_text,
            "logs/**/*.log",
            &root.join("other").join("b.log")
        ));
    }
}
