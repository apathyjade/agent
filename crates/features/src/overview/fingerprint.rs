//! 项目概况指纹：路径清单、清单/锁文件、关键文档三类内容的稳定摘要。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use agent_core::error::AppError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::workspace::search::is_excluded_dir;

/// 需要记录内容摘要的清单 / 锁文件名。
pub const MANIFEST_NAMES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "package.json",
    "pnpm-lock.yaml",
    "package-lock.json",
    "yarn.lock",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "go.sum",
    "pom.xml",
    "build.gradle",
    "Gemfile",
    "composer.json",
];

/// 超过该大小的 docs 文件退化为 `size:mtime` 摘要，避免整文件读取。
const MAX_DOC_HASH_BYTES: u64 = 512 * 1024;

/// 单个文件的内容摘要。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileDigest {
    /// 相对 root 的正斜杠路径。
    pub path: String,
    /// 小写 hex；超大文件为 `size:<n>:mtime:<secs>`。
    pub sha256: String,
}

/// 一份完整指纹。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Fingerprints {
    /// 排序后全部相对路径（不含忽略目录）拼接的 sha256。
    pub paths: String,
    /// 递归匹配到的清单 / 锁文件。
    pub manifests: Vec<FileDigest>,
    /// 根 AGENTS.md / README* / docs/** 下的文本文件。
    pub docs: Vec<FileDigest>,
}

impl Fingerprints {
    /// 整份指纹的稳定摘要，用于 `last_failed_fingerprint` 与变更比较。
    pub fn overall(&self) -> String {
        let mut input = String::new();
        input.push_str("paths:");
        input.push_str(&self.paths);
        input.push('\n');
        for digest in &self.manifests {
            input.push_str("manifest:");
            input.push_str(&digest.path);
            input.push(':');
            input.push_str(&digest.sha256);
            input.push('\n');
        }
        for digest in &self.docs {
            input.push_str("doc:");
            input.push_str(&digest.path);
            input.push(':');
            input.push_str(&digest.sha256);
            input.push('\n');
        }
        sha256_hex(input.as_bytes())
    }

    /// 与旧指纹相比的人类可读变化信号。
    pub fn diff_summary(&self, previous: &Self) -> Vec<String> {
        let mut out = Vec::new();
        if self.paths != previous.paths {
            out.push("paths changed".to_string());
        }
        diff_digests("manifest", &previous.manifests, &self.manifests, &mut out);
        diff_digests("doc", &previous.docs, &self.docs, &mut out);
        out
    }
}

fn diff_digests(kind: &str, old: &[FileDigest], new: &[FileDigest], out: &mut Vec<String>) {
    let old_map: BTreeMap<&str, &str> = old
        .iter()
        .map(|d| (d.path.as_str(), d.sha256.as_str()))
        .collect();
    let new_map: BTreeMap<&str, &str> = new
        .iter()
        .map(|d| (d.path.as_str(), d.sha256.as_str()))
        .collect();

    for (path, sha) in &new_map {
        match old_map.get(path) {
            None => out.push(format!("{kind} added: {path}")),
            Some(old_sha) if old_sha != sha => out.push(format!("{kind} changed: {path}")),
            _ => {}
        }
    }
    for path in old_map.keys() {
        if !new_map.contains_key(path) {
            out.push(format!("{kind} removed: {path}"));
        }
    }
}

/// 计算 sha256 的小写 hex 摘要。
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(sha256_hex(&bytes))
}

fn relative_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// 递归收集 `(相对路径, 绝对路径)`，跳过忽略目录与符号链接。
fn walk_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), AppError> {
    let read_dir = std::fs::read_dir(dir)?;
    for entry in read_dir {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if file_type.is_dir() {
            if is_excluded_dir(&name) {
                continue;
            }
            walk_files(root, &path, out)?;
        } else if file_type.is_file() {
            out.push((relative_path(root, &path), path));
        }
    }
    Ok(())
}

/// 是否属于关键文档：根 AGENTS.md / README*，或 `docs/**`。
pub(crate) fn is_key_doc(rel: &str) -> bool {
    if let Some(rest) = rel.strip_prefix("docs/") {
        return !rest.is_empty();
    }
    !rel.contains('/') && (rel == "AGENTS.md" || rel.starts_with("README"))
}

fn doc_digest(rel: String, path: &Path) -> Result<FileDigest, AppError> {
    let metadata = std::fs::metadata(path)?;
    let sha256 = if metadata.len() > MAX_DOC_HASH_BYTES {
        let secs = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("size:{}:mtime:{}", metadata.len(), secs)
    } else {
        sha256_file(path)?
    };
    Ok(FileDigest { path: rel, sha256 })
}

/// 递归扫描 root 计算指纹；不依赖 mtime（仅超大 docs 文件退化使用）。
pub fn compute(root: &Path) -> Result<Fingerprints, AppError> {
    if !root.is_dir() {
        return Err(AppError::Workspace(format!(
            "Project root not found: {}",
            root.display()
        )));
    }

    let mut files = Vec::new();
    walk_files(root, root, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let paths_input = files
        .iter()
        .map(|(rel, _)| rel.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let paths = sha256_hex(paths_input.as_bytes());

    let mut manifests = Vec::new();
    let mut docs = Vec::new();
    for (rel, path) in files {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if MANIFEST_NAMES.contains(&file_name.as_str()) {
            let sha256 = sha256_file(&path)?;
            manifests.push(FileDigest {
                path: rel.clone(),
                sha256,
            });
        }
        if is_key_doc(&rel) {
            docs.push(doc_digest(rel, &path)?);
        }
    }

    Ok(Fingerprints {
        paths,
        manifests,
        docs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "agent-overview-fp-{}-{}",
            tag,
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("create temp root");
        root
    }

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(path, content).expect("write file");
    }

    #[test]
    fn fingerprint_is_stable_for_same_content() {
        let root = temp_root("stable");
        write(&root, "Cargo.toml", "[package]\nname = \"x\"\n");
        write(&root, "src/lib.rs", "pub fn a() {}\n");
        write(&root, "README.md", "# demo\n");
        write(&root, "docs/a.md", "guide\n");

        let first = compute(&root).expect("compute first");
        let second = compute(&root).expect("compute second");
        assert_eq!(first, second);
        assert_eq!(first.overall(), second.overall());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint_paths_change_when_new_source_file_added() {
        let root = temp_root("paths");
        write(&root, "Cargo.toml", "[package]\n");
        let before = compute(&root).expect("compute before");
        write(&root, "src/lib.rs", "pub fn a() {}\n");
        let after = compute(&root).expect("compute after");
        assert_ne!(before.paths, after.paths);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint_manifests_change_without_paths_change() {
        let root = temp_root("manifest");
        write(&root, "Cargo.toml", "[package]\nname = \"a\"\n");
        write(&root, "src/lib.rs", "pub fn a() {}\n");
        let before = compute(&root).expect("compute before");
        write(&root, "Cargo.toml", "[package]\nname = \"b\"\n");
        let after = compute(&root).expect("compute after");
        assert_eq!(before.paths, after.paths);
        assert_ne!(before.manifests, after.manifests);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint_docs_change_on_readme_or_docs_edit() {
        let root = temp_root("docs");
        write(&root, "README.md", "# one\n");
        write(&root, "docs/a.md", "one\n");
        let before = compute(&root).expect("compute before");
        write(&root, "docs/a.md", "two\n");
        let after_docs = compute(&root).expect("compute after docs");
        assert_ne!(before.docs, after_docs.docs);
        write(&root, "README.md", "# two\n");
        let after_readme = compute(&root).expect("compute after readme");
        assert_ne!(after_docs.docs, after_readme.docs);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint_ignores_node_modules_changes() {
        let root = temp_root("ignored");
        write(&root, "Cargo.toml", "[package]\n");
        write(&root, "src/lib.rs", "pub fn a() {}\n");
        let before = compute(&root).expect("compute before");
        write(&root, "node_modules/x.js", "module.exports = 1;\n");
        let after = compute(&root).expect("compute after");
        assert_eq!(before, after);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint_diff_summary_reports_changed_filename() {
        let root = temp_root("diff");
        write(&root, "Cargo.toml", "[package]\nname = \"a\"\n");
        write(&root, "README.md", "# one\n");
        let before = compute(&root).expect("compute before");
        write(&root, "Cargo.toml", "[package]\nname = \"b\"\n");
        let after = compute(&root).expect("compute after");
        let summary = after.diff_summary(&before);
        assert!(
            summary.iter().any(|line| line.contains("Cargo.toml")),
            "{summary:?}"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
