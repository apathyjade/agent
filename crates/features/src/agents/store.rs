//! agent 定义文件的 id 校验与落盘辅助。

use std::path::{Path, PathBuf};

/// 单个 id 允许的最大长度（字符数）。
const MAX_ID_CHARS: usize = 200;
/// Windows 与通配符语义下不允许出现在路径段里的字符。
const ILLEGAL_CHARS: &[char] = &['\\', ':', '*', '?', '"', '<', '>', '|'];

/// 校验 id：相对路径、以 `/` 分段、不含越界或非法字符。
pub fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("agent id must not be empty".to_string());
    }
    if id.chars().count() > MAX_ID_CHARS {
        return Err(format!(
            "agent id must be at most {MAX_ID_CHARS} characters"
        ));
    }
    for segment in id.split('/') {
        if segment.is_empty() {
            return Err(format!("agent id `{id}` contains an empty segment"));
        }
        if segment == "." || segment == ".." {
            return Err(format!("agent id `{id}` contains a relative segment"));
        }
        if segment.starts_with('.') || segment.ends_with('.') {
            return Err(format!(
                "agent id `{id}` segment must not start or end with a dot"
            ));
        }
        if segment.starts_with(' ') || segment.ends_with(' ') {
            return Err(format!(
                "agent id `{id}` segment must not start or end with a space"
            ));
        }
        if segment
            .chars()
            .any(|c| ILLEGAL_CHARS.contains(&c) || c.is_control())
        {
            return Err(format!("agent id `{id}` contains an illegal character"));
        }
    }
    Ok(())
}

/// 计算 id 在根目录下的 Markdown 文件路径，并确认仍在根目录之内。
pub fn agent_file_path(root: &Path, id: &str) -> Result<PathBuf, String> {
    validate_id(id)?;
    let mut path = root.to_path_buf();
    let segments: Vec<&str> = id.split('/').collect();
    let (last, parents) = segments
        .split_last()
        .ok_or_else(|| "agent id must not be empty".to_string())?;
    for segment in parents {
        path.push(segment);
    }
    path.push(format!("{last}.md"));
    if !path.starts_with(root) {
        return Err(format!("agent id `{id}` escapes its root directory"));
    }
    Ok(path)
}

/// 读取 agent 文件原文；不存在或读取失败都返回错误。
pub fn read_agent_file(root: &Path, id: &str) -> Result<String, String> {
    let path = agent_file_path(root, id)?;
    std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read agent file `{}`: {error}", path.display()))
}

/// 原子写入 agent 文件：同目录临时文件 + rename，失败时清理临时文件。
pub fn write_agent_file(root: &Path, id: &str, raw: &str) -> Result<PathBuf, String> {
    let path = agent_file_path(root, id)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create agents dir `{}`: {error}", parent.display()))?;
    }

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("agent path `{}` has no file name", path.display()))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = path.with_file_name(format!(".{file_name}.tmp-{}-{nanos}", std::process::id()));

    if let Err(error) = std::fs::write(&temp, raw) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!(
            "cannot write agent temp file `{}`: {error}",
            temp.display()
        ));
    }

    if let Err(first_error) = std::fs::rename(&temp, &path) {
        // Windows 下 rename 不能直接覆盖已存在的目标：先删再试一次。
        if path.exists() {
            if let Err(remove_error) = std::fs::remove_file(&path) {
                let _ = std::fs::remove_file(&temp);
                return Err(format!(
                    "cannot replace agent file `{}`: {remove_error}",
                    path.display()
                ));
            }
            if let Err(error) = std::fs::rename(&temp, &path) {
                let _ = std::fs::remove_file(&temp);
                return Err(format!(
                    "cannot move agent file into place `{}`: {error}",
                    path.display()
                ));
            }
        } else {
            let _ = std::fs::remove_file(&temp);
            return Err(format!(
                "cannot move agent file into place `{}`: {first_error}",
                path.display()
            ));
        }
    }
    Ok(path)
}

/// 删除 agent 文件；文件本来不存在返回 `Ok(false)`。
pub fn delete_agent_file(root: &Path, id: &str) -> Result<bool, String> {
    let path = agent_file_path(root, id)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!(
            "cannot delete agent file `{}`: {error}",
            path.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("agent_store_{name}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn validate_id_accepts_nested_ascii_ids() {
        for id in [
            "reviewer",
            "team/reviewer",
            "code-review_2",
            "team/sub/agent.v2",
        ] {
            assert!(validate_id(id).is_ok(), "should accept {id}");
        }
    }

    #[test]
    fn validate_id_rejects_bad_ids() {
        let long = "a".repeat(201);
        let cases = [
            "",
            "../x",
            "/abs",
            "a/../b",
            "a\\b",
            "C:x",
            ".",
            "..",
            "a//b",
            "a/",
            "/a",
            ".hidden",
            "trail.",
            "trail ",
            "a/b ",
            "a:b",
            "a*b",
            "a?b",
            "a\"b",
            "a<b",
            "a>b",
            "a|b",
            "a\nb",
            long.as_str(),
        ];
        for id in cases {
            assert!(validate_id(id).is_err(), "should reject {:?}", id);
        }
    }

    #[test]
    fn write_creates_nested_dirs_and_overwrites() {
        let root = temp_dir("write");
        let path = write_agent_file(&root, "team/reviewer", "first").expect("write");
        assert_eq!(path, root.join("team").join("reviewer.md"));
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "first");

        let path = write_agent_file(&root, "team/reviewer", "second").expect("overwrite");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "second");

        let leftovers: Vec<_> = std::fs::read_dir(root.join("team"))
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name != "reviewer.md")
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp files left behind: {leftovers:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_and_delete_round_trip() {
        let root = temp_dir("roundtrip");
        assert!(read_agent_file(&root, "ghost").is_err());
        assert!(!delete_agent_file(&root, "ghost").expect("delete missing"));

        write_agent_file(&root, "reviewer", "content").expect("write");
        assert_eq!(read_agent_file(&root, "reviewer").expect("read"), "content");
        assert!(delete_agent_file(&root, "reviewer").expect("delete"));
        assert!(!root.join("reviewer.md").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn agent_file_path_stays_under_root() {
        let root = temp_dir("path");
        let path = agent_file_path(&root, "team/reviewer").expect("path");
        assert!(path.starts_with(&root));
        assert!(agent_file_path(&root, "../escape").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
