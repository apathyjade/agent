pub fn truncate_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &s[..byte_idx],
        None => s,
    }
}

pub fn extract_abs_paths(command: &str) -> Vec<std::path::PathBuf> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)(?:^|[\s"'`\(|;&])(?P<p>[a-z]:[\\/][^\s"'`*?<>|()]*|/(?:[^\s"'`*?<>|()]+/?)+)"#,
        )
        .expect("shell abs path regex valid")
    });
    let mut seen = std::collections::HashSet::new();
    re.captures_iter(command)
        .filter_map(|c| c.name("p"))
        .map(|m| {
            m.as_str()
                .trim_end_matches(['\'', '"'].as_slice())
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .filter_map(|s| {
            let p = std::path::PathBuf::from(&s);
            let is_abs = p.is_absolute() || s.starts_with('/');
            if is_abs && seen.insert(s) {
                Some(p)
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_by_characters_not_bytes() {
        assert_eq!(truncate_chars("你好世界", 2), "你好");
        assert_eq!(truncate_chars("你好世界", 2).len(), 6);
    }

    #[test]
    fn returns_whole_string_when_shorter_than_limit() {
        assert_eq!(truncate_chars("abc", 10), "abc");
        assert_eq!(truncate_chars("", 5), "");
    }

    #[test]
    fn handles_limit_at_exact_boundary() {
        assert_eq!(truncate_chars("abc", 3), "abc");
        assert_eq!(truncate_chars("abc", 2), "ab");
    }

    #[test]
    fn zero_limit_yields_empty_string() {
        assert_eq!(truncate_chars("你好", 0), "");
    }

    #[test]
    fn extract_abs_paths_finds_drive_and_unix_absolute() {
        let paths = extract_abs_paths("cd C:\\Users\\jade && echo done; ls /usr/local/bin");
        assert!(paths.contains(&std::path::PathBuf::from("C:\\Users\\jade")));
        assert!(paths.contains(&std::path::PathBuf::from("/usr/local/bin")));
        assert!(extract_abs_paths("echo hello").is_empty());
    }

    #[test]
    fn mixed_ascii_and_chinese() {
        assert_eq!(truncate_chars("a你b好c", 3), "a你b");
    }
}
