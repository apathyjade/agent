use std::path::{Path, PathBuf};

use agent_core::error::{AppError, Result};

pub const DEFAULT_MAX_DEPTH: u32 = 4;
pub const MAX_TREE_NODES: usize = 2000;
pub const DEFAULT_SEARCH_LIMIT: usize = 50;
pub const MAX_READ_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectTreeNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub children: Vec<ProjectTreeNode>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectFileMatch {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectFileContent {
    pub path: String,
    pub content: String,
    pub truncated: bool,
    pub binary: bool,
    pub size: u64,
}

fn is_excluded_dir(name: &str) -> bool {
    super::search::EXCLUDED_DIRS.contains(&name)
}

fn relative_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn build_tree(root: &Path, max_depth: Option<u32>) -> Result<Vec<ProjectTreeNode>> {
    if !root.is_dir() {
        return Err(AppError::NotFound(format!(
            "Project root not found: {}",
            root.display()
        )));
    }
    let max_depth = max_depth.unwrap_or(DEFAULT_MAX_DEPTH);
    let mut count = 0usize;
    Ok(walk_dir(root, root, 0, max_depth, &mut count))
}

fn walk_dir(
    root: &Path,
    dir: &Path,
    depth: u32,
    max_depth: u32,
    count: &mut usize,
) -> Vec<ProjectTreeNode> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut entries: Vec<(PathBuf, bool, u64)> = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let name = entry.file_name().to_string_lossy().to_string();
        if is_dir && is_excluded_dir(&name) {
            continue;
        }
        entries.push((path, is_dir, if is_dir { 0 } else { meta.len() }));
    }
    entries.sort_by(|(pa, da, _), (pb, db, _)| {
        let na = pa
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let nb = pb
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        db.cmp(da)
            .then_with(|| na.cmp(&nb))
            .then_with(|| pa.cmp(pb))
    });

    let mut nodes = Vec::new();
    for (path, is_dir, size) in entries {
        if *count >= MAX_TREE_NODES {
            break;
        }
        *count += 1;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let children = if is_dir && depth + 1 < max_depth {
            walk_dir(root, &path, depth + 1, max_depth, count)
        } else {
            Vec::new()
        };
        nodes.push(ProjectTreeNode {
            name,
            path: relative_path(root, &path),
            is_dir,
            size,
            children,
        });
    }
    nodes
}

pub fn search_files(
    root: &Path,
    query: &str,
    limit: Option<usize>,
) -> Result<Vec<ProjectFileMatch>> {
    if !root.is_dir() {
        return Err(AppError::NotFound(format!(
            "Project root not found: {}",
            root.display()
        )));
    }
    let limit = limit.unwrap_or(DEFAULT_SEARCH_LIMIT);
    if limit == 0 {
        return Ok(Vec::new());
    }
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(Vec::new());
    }

    let mut hits = Vec::new();
    collect_matches(root, root, &needle, &mut hits);
    hits.sort_by(|a, b| a.path.cmp(&b.path));
    hits.truncate(limit);
    Ok(hits)
}

fn collect_matches(root: &Path, dir: &Path, needle: &str, hits: &mut Vec<ProjectFileMatch>) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = meta.is_dir();
        if is_dir && is_excluded_dir(&name) {
            continue;
        }
        let rel = relative_path(root, &path);
        if rel.to_lowercase().contains(needle) || name.to_lowercase().contains(needle) {
            hits.push(ProjectFileMatch {
                path: rel,
                name: name.clone(),
                is_dir,
            });
        }
        if is_dir {
            collect_matches(root, &path, needle, hits);
        }
    }
}

pub fn read_file(root: &Path, path: &str) -> Result<ProjectFileContent> {
    let target = resolve_in_root(root, path)?;
    if !target.is_file() {
        return Err(AppError::InvalidInput(format!("Not a file: {path}")));
    }
    let size = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);

    use std::io::Read;
    let mut file = std::fs::File::open(&target)
        .map_err(|e| AppError::Workspace(format!("Failed to open {path}: {e}")))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_READ_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| AppError::Workspace(format!("Failed to read {path}: {e}")))?;

    let binary = bytes.contains(&0);
    let truncated = !binary && size > MAX_READ_BYTES as u64;
    let content = if binary {
        String::new()
    } else {
        String::from_utf8_lossy(&bytes).to_string()
    };

    Ok(ProjectFileContent {
        path: path.replace('\\', "/"),
        content,
        truncated,
        binary,
        size,
    })
}

pub fn resolve_in_root(root: &Path, rel: &str) -> Result<PathBuf> {
    use std::path::Component;

    if rel.trim().is_empty() {
        return Err(AppError::InvalidInput("Path must not be empty".to_string()));
    }
    let candidate = Path::new(rel);
    if candidate.is_absolute()
        || candidate.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(AppError::InvalidInput(format!(
            "Path must be a relative path inside the project: {rel}"
        )));
    }

    let root_canon = root
        .canonicalize()
        .map_err(|e| AppError::Workspace(format!("Failed to resolve project root: {e}")))?;
    let target = root_canon.join(candidate);
    let target_canon = target
        .canonicalize()
        .map_err(|e| AppError::NotFound(format!("Path not found: {rel} ({e})")))?;
    if !target_canon.starts_with(&root_canon) {
        return Err(AppError::InvalidInput(format!(
            "Path escapes project root: {rel}"
        )));
    }
    Ok(target_canon)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectFilePair {
    pub path: String,
    pub old_content: String,
    pub new_content: String,
    pub binary: bool,
    pub truncated: bool,
    pub old_missing: bool,
    pub new_missing: bool,
}

struct FileSide {
    content: String,
    binary: bool,
    missing: bool,
    oversized: bool,
}

impl FileSide {
    fn missing() -> Self {
        Self {
            content: String::new(),
            binary: false,
            missing: true,
            oversized: false,
        }
    }
}

fn checked_rel_path(root: &Path, rel: &str) -> Result<PathBuf> {
    use std::path::Component;

    if rel.trim().is_empty() {
        return Err(AppError::InvalidInput("Path must not be empty".to_string()));
    }
    let candidate = Path::new(rel);
    if candidate.is_absolute()
        || candidate.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(AppError::InvalidInput(format!(
            "Path must be a relative path inside the project: {rel}"
        )));
    }

    let root_canon = root
        .canonicalize()
        .map_err(|e| AppError::Workspace(format!("Failed to resolve project root: {e}")))?;
    let target = root_canon.join(candidate);
    let resolved = target.canonicalize().unwrap_or_else(|_| target.clone());
    if !resolved.starts_with(&root_canon) {
        return Err(AppError::InvalidInput(format!(
            "Path escapes project root: {rel}"
        )));
    }
    Ok(resolved)
}

fn read_head_side(root: &Path, rel: &Path) -> FileSide {
    let Ok(repo) = git2::Repository::discover(root) else {
        return FileSide::missing();
    };
    let Some(tree) = repo.head().ok().and_then(|h| h.peel_to_tree().ok()) else {
        return FileSide::missing();
    };
    let git_path = rel.to_string_lossy().replace('\\', "/");
    let Ok(entry) = tree.get_path(Path::new(&git_path)) else {
        return FileSide::missing();
    };
    let Some(blob) = entry.to_object(&repo).ok().and_then(|o| o.into_blob().ok()) else {
        return FileSide::missing();
    };

    let bytes = blob.content();
    let oversized = bytes.len() > MAX_READ_BYTES;
    let limited = &bytes[..bytes.len().min(MAX_READ_BYTES)];
    let binary = limited.contains(&0);
    FileSide {
        content: String::from_utf8_lossy(limited).to_string(),
        binary,
        missing: false,
        oversized,
    }
}

fn read_workdir_side(target: &Path) -> Result<FileSide> {
    if !target.is_file() {
        return Ok(FileSide::missing());
    }
    let size = std::fs::metadata(target).map(|m| m.len()).unwrap_or(0);

    use std::io::Read;
    let mut file = std::fs::File::open(target)
        .map_err(|e| AppError::Workspace(format!("Failed to open {}: {e}", target.display())))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_READ_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| AppError::Workspace(format!("Failed to read {}: {e}", target.display())))?;

    let binary = bytes.contains(&0);
    Ok(FileSide {
        content: String::from_utf8_lossy(&bytes).to_string(),
        binary,
        missing: false,
        oversized: size > MAX_READ_BYTES as u64,
    })
}

pub fn read_file_pair(root: &Path, path: &str) -> Result<ProjectFilePair> {
    let rel = checked_rel_path(root, path)?;
    let rel_in_root = rel.strip_prefix(root.canonicalize().unwrap_or_else(|_| root.to_path_buf()));
    let rel_key = match rel_in_root {
        Ok(p) => p.to_path_buf(),
        Err(_) => PathBuf::from(path.replace('\\', "/")),
    };

    let old = read_head_side(root, &rel_key);
    let new = read_workdir_side(&rel)?;

    let binary = old.binary || new.binary;
    let truncated = old.oversized || new.oversized;
    let (old_content, new_content) = if binary {
        (String::new(), String::new())
    } else {
        (
            if old.missing {
                String::new()
            } else {
                old.content
            },
            if new.missing {
                String::new()
            } else {
                new.content
            },
        )
    };

    Ok(ProjectFilePair {
        path: path.replace('\\', "/"),
        old_content,
        new_content,
        binary,
        truncated,
        old_missing: old.missing,
        new_missing: new.missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(root: &Path, rel: &str, content: &str) {
        let p = root.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, content).unwrap();
    }

    #[test]
    fn tree_ignores_excluded_dirs_and_respects_depth() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        touch(root, "src/main.rs", "fn main() {}");
        touch(root, "src/deep/a/b/c.txt", "x");
        touch(root, "node_modules/pkg/index.js", "x");
        touch(root, ".git/HEAD", "x");
        touch(root, "target/debug/x", "x");

        let tree = build_tree(root, Some(2)).unwrap();
        let names: Vec<&str> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["src"], "{tree:?}");

        let src = &tree[0];
        assert_eq!(src.path, "src");
        let child_names: Vec<&str> = src.children.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(child_names, vec!["deep", "main.rs"], "目录在前、按名排序");

        let deep = src.children.iter().find(|n| n.name == "deep").unwrap();
        assert!(deep.children.is_empty());
    }

    #[test]
    fn tree_respects_node_cap() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        for i in 0..(MAX_TREE_NODES + 50) {
            touch(root, &format!("f{i}.txt"), "x");
        }
        let tree = build_tree(root, None).unwrap();
        assert_eq!(tree.len(), MAX_TREE_NODES);
    }

    #[test]
    fn search_matches_case_insensitive_and_limits() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        touch(root, "src/Main.rs", "");
        touch(root, "src/helper.rs", "");
        touch(root, "docs/readme.md", "");

        let hits = search_files(root, "main", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "src/Main.rs");
        assert_eq!(hits[0].name, "Main.rs");
        assert!(!hits[0].is_dir);

        let hits = search_files(root, "src", Some(1)).unwrap();
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn search_ignores_excluded_dirs() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        touch(root, "node_modules/hit.js", "");
        assert!(search_files(root, "hit", None).unwrap().is_empty());
    }

    #[test]
    fn read_truncates_large_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        let content = "a".repeat(MAX_READ_BYTES + 1024);
        touch(root, "big.txt", &content);

        let out = read_file(root, "big.txt").unwrap();
        assert!(out.truncated);
        assert!(!out.binary);
        assert_eq!(out.content.len(), MAX_READ_BYTES);
        assert_eq!(out.size, content.len() as u64);
    }

    #[test]
    fn read_detects_binary() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        fs::write(root.join("bin.dat"), b"abc\0def").unwrap();

        let out = read_file(root, "bin.dat").unwrap();
        assert!(out.binary);
        assert!(out.content.is_empty());
        assert_eq!(out.size, 7);
    }

    #[test]
    fn resolve_rejects_escape() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        touch(root, "a.txt", "a");
        assert!(resolve_in_root(root, "a.txt").is_ok());
        assert!(resolve_in_root(root, "../a.txt").is_err());
        assert!(resolve_in_root(root, "..").is_err());
    }

    fn init_pair_repo() -> tempfile::TempDir {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        let repo = git2::Repository::init(root).unwrap();
        {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "test").unwrap();
            config.set_str("user.email", "test@test.com").unwrap();
        }
        touch(root, "tracked.txt", "old line\n");
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("tracked.txt")).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("test", "test@test.com").unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .unwrap();
        dir
    }

    #[test]
    fn pair_returns_both_sides_for_modified_file() {
        let dir = init_pair_repo();
        let root = dir.path();
        touch(root, "tracked.txt", "new line\n");

        let pair = read_file_pair(root, "tracked.txt").unwrap();
        assert_eq!(pair.path, "tracked.txt");
        assert_eq!(pair.old_content, "old line\n");
        assert_eq!(pair.new_content, "new line\n");
        assert!(!pair.old_missing && !pair.new_missing);
        assert!(!pair.binary && !pair.truncated);
    }

    #[test]
    fn pair_marks_untracked_file_old_missing() {
        let dir = init_pair_repo();
        let root = dir.path();
        touch(root, "new.rs", "fn main() {}\n");

        let pair = read_file_pair(root, "new.rs").unwrap();
        assert!(pair.old_missing);
        assert_eq!(pair.old_content, "");
        assert!(!pair.new_missing);
        assert_eq!(pair.new_content, "fn main() {}\n");
    }

    #[test]
    fn pair_marks_deleted_file_new_missing() {
        let dir = init_pair_repo();
        let root = dir.path();
        fs::remove_file(root.join("tracked.txt")).unwrap();

        let pair = read_file_pair(root, "tracked.txt").unwrap();
        assert!(!pair.old_missing);
        assert_eq!(pair.old_content, "old line\n");
        assert!(pair.new_missing);
        assert_eq!(pair.new_content, "");
    }

    #[test]
    fn pair_detects_binary_and_clears_content() {
        let dir = init_pair_repo();
        let root = dir.path();
        fs::write(root.join("bin.dat"), b"abc\0def").unwrap();

        let pair = read_file_pair(root, "bin.dat").unwrap();
        assert!(pair.binary);
        assert_eq!(pair.old_content, "");
        assert_eq!(pair.new_content, "");
        assert!(pair.old_missing);
        assert!(!pair.new_missing);
    }

    #[test]
    fn pair_non_git_repo_has_no_old_side() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        touch(root, "a.txt", "hello\n");

        let pair = read_file_pair(root, "a.txt").unwrap();
        assert!(pair.old_missing);
        assert_eq!(pair.old_content, "");
        assert_eq!(pair.new_content, "hello\n");
    }

    #[test]
    fn pair_rejects_path_escape() {
        let dir = init_pair_repo();
        let root = dir.path();
        assert!(read_file_pair(root, "../outside.txt").is_err());
        assert!(read_file_pair(root, "a/../../b.txt").is_err());
        let abs = dir.path().join("tracked.txt");
        assert!(read_file_pair(root, abs.to_str().unwrap()).is_err());
    }
}
