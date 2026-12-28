use std::path::{Path, PathBuf};
use std::process::Command;

use agent_core::error::{AppError, Result};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GrepMatch {
    pub file: String,
    pub line: usize,
    pub content: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TreeEntry {
    pub path: PathBuf,
    pub is_dir: bool,
    pub depth: usize,
}

pub const EXCLUDED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".next",
    "dist",
    "build",
    ".cache",
];

pub const SUSPICIOUS_DIR_NAMES: &[&str] = &[
    "Music",
    "StarSpace",
    "Demos",
    "HD1",
    "TEMP",
    "llm缓存",
    "Memory",
    "Music",
];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceReadAudit {
    pub dir: PathBuf,
    pub reason: &'static str,
}

pub const WORKSPACE_SCAN_GUARD_DIRS: &[&str] =
    &[".github", "StarSpace", "MEM", "MEMORY", ".webinfo"];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GlobalMarker {
    ApData,
    DriveRoot(String),
}

pub fn detect_global_marker(path: &Path) -> Option<GlobalMarker> {
    if let Some(std::path::Component::RootDir) = path.components().next() {
        return Some(GlobalMarker::DriveRoot(String::new()));
    }
    None
}

fn is_suspect_dir(dir_name: &str) -> bool {
    SUSPICIOUS_DIR_NAMES
        .iter()
        .any(|n| n.eq_ignore_ascii_case(dir_name))
}

pub fn audit_agent_workspace_relative_reads() -> Result<Vec<WorkspaceReadAudit>> {
    let mut audit = Vec::new();
    SearchEngine::walk_tree(Path::new("."), 0, 30, &mut Vec::new(), Some(&mut audit))?;
    Ok(audit)
}

pub struct SearchEngine;

impl SearchEngine {
    pub fn grep(pattern: &str, root: &Path, file_pattern: Option<&str>) -> Result<Vec<GrepMatch>> {
        let mut cmd = Command::new("rg");
        cmd.arg("--line-number")
            .arg("--with-filename")
            .arg("--color")
            .arg("never")
            .arg("-i")
            .arg(pattern)
            .arg(root.to_string_lossy().as_ref());

        if let Some(fp) = file_pattern {
            cmd.arg("-g").arg(fp);
        }

        let output = cmd.output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::Workspace("未安装 ripgrep (rg)，请先安装后再使用全文搜索。".to_string())
            } else {
                AppError::Workspace(format!("Failed to run ripgrep: {}", e))
            }
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.trim().is_empty()
                || stderr.to_lowercase().contains("no results found")
                || stderr.to_lowercase().contains("error searching")
            {
                return Ok(Vec::new());
            }
            return Err(AppError::Workspace(format!(
                "ripgrep failed: {}",
                stderr.trim()
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut matches = Vec::new();

        let re = regex::Regex::new(r"^(.+?):(\d+):(.*)$")
            .map_err(|e| AppError::Workspace(format!("Regex compilation error: {}", e)))?;

        for line in stdout.lines() {
            if line.is_empty() {
                continue;
            }
            if let Some(caps) = re.captures(line) {
                let file = caps.get(1).unwrap().as_str().to_string();
                let line_num = caps.get(2).unwrap().as_str().parse::<usize>().unwrap_or(0);
                let content = caps.get(3).unwrap().as_str().to_string();
                matches.push(GrepMatch {
                    file,
                    line: line_num,
                    content,
                });
            }
        }

        Ok(matches)
    }

    pub fn glob(pattern: &str, root: &Path) -> Result<Vec<PathBuf>> {
        let glob_pattern = glob::Pattern::new(pattern).map_err(|e| {
            AppError::InvalidInput(format!("无效的 glob 模式 '{}'：{}", pattern, e))
        })?;

        let mut results = Vec::new();
        Self::walk_glob(root, root, &glob_pattern, &mut results)?;
        results.sort();
        Ok(results)
    }

    pub fn tree(root: &Path, max_depth: usize) -> Result<Vec<TreeEntry>> {
        let mut entries = Vec::new();
        Self::walk_tree(root, 0, max_depth, &mut entries, None)?;
        entries.sort_by(|a, b| {
            if a.is_dir != b.is_dir {
                if a.is_dir {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                }
            } else {
                a.path.cmp(&b.path)
            }
        });
        Ok(entries)
    }

    pub fn is_rg_available() -> bool {
        Command::new("rg")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn walk_glob(
        root: &Path,
        dir: &Path,
        pattern: &glob::Pattern,
        results: &mut Vec<PathBuf>,
    ) -> Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }

        let read_dir = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(_) => return Ok(()),
        };

        for entry in read_dir {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();

            if path.is_dir() {
                let dir_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if EXCLUDED_DIRS.contains(&dir_name) {
                    continue;
                }
                Self::walk_glob(root, &path, pattern, results)?;
            } else if path.is_file() {
                if let Ok(relative) = path.strip_prefix(root) {
                    if pattern.matches_path(relative) {
                        results.push(path);
                    } else if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                        if pattern.matches(fname) {
                            results.push(path);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    pub fn walk_tree(
        dir: &Path,
        depth: usize,
        max_depth: usize,
        entries: &mut Vec<TreeEntry>,
        mut audit: Option<&mut Vec<WorkspaceReadAudit>>,
    ) -> Result<()> {
        if depth > max_depth || !dir.is_dir() {
            return Ok(());
        }

        let read_dir = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(_) => return Ok(()),
        };

        let mut local_entries: Vec<(PathBuf, bool)> = Vec::new();

        for entry in read_dir {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();
            let is_dir = path.is_dir();

            if is_dir {
                let dir_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if EXCLUDED_DIRS.contains(&dir_name) {
                    continue;
                }
                if is_suspect_dir(dir_name) {
                    if let Some(audit) = audit.as_deref_mut() {
                        audit.push(WorkspaceReadAudit {
                            dir: path.clone(),
                            reason: "suspect_dir_name",
                        });
                    }
                    continue;
                }
            }

            local_entries.push((path, is_dir));
        }

        local_entries.sort_by(|(path_a, is_dir_a), (path_b, is_dir_b)| {
            if is_dir_a != is_dir_b {
                if *is_dir_a {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                }
            } else {
                path_a.cmp(path_b)
            }
        });

        for (path, is_dir) in &local_entries {
            entries.push(TreeEntry {
                path: path.clone(),
                is_dir: *is_dir,
                depth,
            });

            if *is_dir {
                Self::walk_tree(path, depth + 1, max_depth, entries, audit.as_deref_mut())?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn is_suspect_dir_matches_case_insensitive_names() {
        assert!(is_suspect_dir("StarSpace"));
        assert!(is_suspect_dir("music"));
        assert!(!is_suspect_dir("MyProject"));
        assert!(!is_suspect_dir("demosx"));
    }

    #[test]
    fn walk_tree_stops_at_suspect_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("StarSpace")).unwrap();
        fs::write(dir.path().join("StarSpace").join("inner.txt"), "x").unwrap();
        fs::write(dir.path().join("root.txt"), "root").unwrap();

        let mut entries = Vec::new();
        let mut audit = Vec::new();
        SearchEngine::walk_tree(dir.path(), 0, 10, &mut entries, Some(&mut audit)).unwrap();

        assert_eq!(audit.len(), 1, "{audit:?}");
        assert!(!entries.iter().any(|e| e.path.ends_with("inner.txt")));
        assert!(entries.iter().any(|e| e.path.ends_with("root.txt")));
    }

    fn create_test_dir() -> tempfile::TempDir {
        let dir = tempfile::TempDir::new().unwrap();
        fs::write(dir.path().join("hello.txt"), "hello world\nfoo bar").unwrap();
        fs::write(dir.path().join("test.rs"), "fn test() {}\n// hello").unwrap();
        fs::create_dir_all(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/nested.txt"), "nested content").unwrap();
        dir
    }

    #[test]
    fn test_glob_finds_files() {
        let dir = create_test_dir();
        let results = SearchEngine::glob("*.txt", dir.path()).unwrap();
        assert!(!results.is_empty());
        assert!(results.iter().any(|p| p.ends_with("hello.txt")));
    }

    #[test]
    fn test_tree_entries() {
        let dir = create_test_dir();
        let entries = SearchEngine::tree(dir.path(), 2).unwrap();
        assert!(!entries.is_empty());
        assert!(entries.iter().any(|e| e.path.ends_with("hello.txt")));
        assert!(entries.iter().any(|e| e.path.ends_with("sub")));
    }

    #[test]
    fn test_glob_nonexistent_pattern() {
        let dir = create_test_dir();
        let results = SearchEngine::glob("*.nonexistent", dir.path()).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn test_grep_if_rg_available() {
        if SearchEngine::is_rg_available() {
            let dir = create_test_dir();
            let results = SearchEngine::grep("hello", dir.path(), None).unwrap();
            assert!(!results.is_empty());
            assert!(results.iter().any(|m| m.content.contains("hello")));
        }
    }
}
