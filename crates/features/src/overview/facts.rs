//! L1 事实扫描：代码库索引、目录树与关键文档清单。

use std::path::{Path, PathBuf};

use agent_core::error::AppError;
use agent_core::util::truncate_chars;
use serde::{Deserialize, Serialize};

use super::fingerprint::is_key_doc;
use crate::workspace::indexer::{CodebaseIndex, CodebaseIndexer};
use crate::workspace::search::is_excluded_dir;
use crate::workspace::tree::{build_tree, ProjectTreeNode};

/// 关键文档清单上限。
const MAX_DOCS: usize = 100;
/// 单篇文档摘录字符上限。
const MAX_DOC_EXCERPT_CHARS: usize = 4000;
/// 全部文档摘录总字符上限。
const MAX_TOTAL_EXCERPT_CHARS: usize = 24000;

/// 项目 L1 事实。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Facts {
    pub index: CodebaseIndex,
    pub tree: String,
    /// 关键文档相对路径，最多 100 条，排序。
    pub docs: Vec<String>,
}

/// 实时扫描 root：代码库索引 + 目录树 + 关键文档清单。
pub fn collect(root: &Path, max_depth: usize) -> Result<Facts, AppError> {
    let index = CodebaseIndexer::index(root).map_err(|e| AppError::Workspace(e.to_string()))?;
    let nodes = build_tree(root, Some(max_depth as u32))?;
    let mut tree = String::new();
    for node in &nodes {
        render_tree(node, 0, &mut tree);
    }
    let docs = collect_docs(root)?;
    Ok(Facts { index, tree, docs })
}

fn render_tree(node: &ProjectTreeNode, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    out.push_str(&indent);
    out.push_str(&node.name);
    if node.is_dir {
        out.push('/');
    }
    out.push('\n');
    for child in &node.children {
        render_tree(child, depth + 1, out);
    }
}

fn collect_docs(root: &Path) -> Result<Vec<String>, AppError> {
    let mut docs = Vec::new();
    collect_docs_inner(root, root, &mut docs)?;
    docs.sort();
    docs.truncate(MAX_DOCS);
    Ok(docs)
}

fn collect_docs_inner(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), AppError> {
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
            collect_docs_inner(root, &path, out)?;
        } else if file_type.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            if is_key_doc(&rel) {
                out.push(rel);
            }
        }
    }
    Ok(())
}

/// 读取关键文档开头（每个最多 4000 字符，总上限 24000 字符），供 L2 生成。
pub fn read_docs_excerpt(root: &Path, docs: &[String]) -> String {
    let mut out = String::new();
    for rel in docs {
        if out.chars().count() >= MAX_TOTAL_EXCERPT_CHARS {
            break;
        }
        let path: PathBuf = root.join(rel);
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let excerpt = truncate_chars(&content, MAX_DOC_EXCERPT_CHARS);
        let piece = format!("## {}\n{}\n", rel, excerpt);
        let remaining = MAX_TOTAL_EXCERPT_CHARS.saturating_sub(out.chars().count());
        if remaining == 0 {
            break;
        }
        out.push_str(truncate_chars(&piece, remaining));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "agent-overview-facts-{}-{}",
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
    fn facts_collect_tree_docs_and_excerpt() {
        let root = temp_root("basic");
        write(&root, "Cargo.toml", "[package]\nname = \"demo\"\n");
        write(&root, "src/main.rs", "fn main() {}\n");
        write(&root, "README.md", "# Demo Readme\n");
        write(&root, "docs/guide.md", "guide body\n");

        let facts = collect(&root, 2).expect("collect");
        assert!(facts.tree.contains("src"), "{}", facts.tree);
        assert!(facts.tree.contains("docs"), "{}", facts.tree);
        assert!(facts.docs.contains(&"README.md".to_string()));
        assert!(facts.docs.contains(&"docs/guide.md".to_string()));

        let excerpt = read_docs_excerpt(&root, &facts.docs);
        assert!(excerpt.contains("Demo Readme"), "{excerpt}");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn facts_excerpt_truncates_on_char_boundary() {
        let root = temp_root("trunc");
        let long = "中".repeat(6000);
        write(&root, "README.md", &long);

        let excerpt = read_docs_excerpt(&root, &["README.md".to_string()]);
        assert!(excerpt.chars().count() < 6000);

        let _ = std::fs::remove_dir_all(&root);
    }
}
