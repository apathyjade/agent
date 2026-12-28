use std::fs;
use std::path::{Path, PathBuf};

use async_trait::async_trait;

use agent_core::error::{AppError, Result};

use super::provider::MemoryProvider;

pub const FILE_MEMORY_MAX_CHARS: usize = 4000;
pub const MEMORY_DIR: &str = "memory";
pub const MEMORY_FILE_NAME: &str = "MEMORY.md";

pub fn memory_file_path(base: &Path) -> PathBuf {
    base.join(MEMORY_DIR).join(MEMORY_FILE_NAME)
}

pub fn read_memory_file(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(AppError::Io(err)),
    }
}

pub fn write_memory_file(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

pub fn append_memory_entry(path: &Path, content: &str) -> Result<()> {
    let mut lines = content.lines().map(str::trim);
    let Some(first) = lines.next() else {
        return Ok(());
    };
    if first.is_empty() && lines.clone().all(str::is_empty) {
        return Ok(());
    }
    let mut block = format!("- {first}");
    for line in lines {
        block.push_str(&format!("\n  {line}"));
    }

    let mut existing = read_memory_file(path)?;
    if !existing.is_empty() && !existing.ends_with('\n') {
        existing.push('\n');
    }
    existing.push_str(&block);
    existing.push('\n');
    write_memory_file(path, &existing)
}

fn tail_chars(s: &str, max_chars: usize) -> &str {
    if max_chars == 0 {
        return "";
    }
    let total = s.chars().count();
    if total <= max_chars {
        return s;
    }
    let start = s
        .char_indices()
        .rev()
        .nth(max_chars - 1)
        .map(|(idx, _)| idx)
        .unwrap_or(0);
    &s[start..]
}

#[derive(Clone, Debug)]
pub struct FileMemoryProvider {
    global_config_dir: PathBuf,
}

impl FileMemoryProvider {
    pub fn new(global_config_dir: PathBuf) -> Self {
        Self { global_config_dir }
    }

    pub fn global_path(&self) -> PathBuf {
        memory_file_path(&self.global_config_dir)
    }

    pub fn project_path(&self, workspace: &Path) -> PathBuf {
        memory_file_path(workspace)
    }
}

#[async_trait]
impl MemoryProvider for FileMemoryProvider {
    async fn recall(
        &self,
        _query: &str,
        _limit: usize,
        workspace: Option<&Path>,
    ) -> Result<Option<String>> {
        let mut parts = Vec::new();
        let global = read_memory_file(&self.global_path())?;
        if !global.trim().is_empty() {
            parts.push(global.trim().to_string());
        }
        if let Some(ws) = workspace {
            let project = read_memory_file(&self.project_path(ws))?;
            if !project.trim().is_empty() {
                parts.push(project.trim().to_string());
            }
        }
        if parts.is_empty() {
            return Ok(None);
        }
        let combined = parts.join("\n\n");
        Ok(Some(
            tail_chars(&combined, FILE_MEMORY_MAX_CHARS).to_string(),
        ))
    }

    async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()> {
        let path = match workspace {
            Some(ws) => self.project_path(ws),
            None => self.global_path(),
        };
        append_memory_entry(&path, content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryProvider;

    #[tokio::test]
    async fn recall_reads_global_then_project() {
        let global = tempfile::tempdir().expect("global dir");
        let ws = tempfile::tempdir().expect("workspace dir");
        let provider = FileMemoryProvider::new(global.path().to_path_buf());
        write_memory_file(&provider.global_path(), "global-note").expect("write global");
        write_memory_file(&provider.project_path(ws.path()), "project-note")
            .expect("write project");
        let out = provider
            .recall("ignored", 10, Some(ws.path()))
            .await
            .expect("recall");
        assert_eq!(out.as_deref(), Some("global-note\n\nproject-note"));
    }

    #[tokio::test]
    async fn recall_returns_none_when_empty() {
        let global = tempfile::tempdir().expect("global dir");
        let provider = FileMemoryProvider::new(global.path().to_path_buf());
        let out = provider.recall("q", 10, None).await.expect("recall");
        assert!(out.is_none());
    }

    #[tokio::test]
    async fn recall_keeps_newest_chars_on_overflow() {
        let global = tempfile::tempdir().expect("global dir");
        let ws = tempfile::tempdir().expect("workspace dir");
        let provider = FileMemoryProvider::new(global.path().to_path_buf());
        write_memory_file(&provider.global_path(), &"旧".repeat(100)).expect("write global");
        write_memory_file(&provider.project_path(ws.path()), &"新".repeat(4000))
            .expect("write project");
        let out = provider
            .recall("q", 10, Some(ws.path()))
            .await
            .expect("recall")
            .expect("some");
        assert_eq!(out.chars().count(), FILE_MEMORY_MAX_CHARS);
        assert!(!out.contains('旧'));
        assert!(out.chars().all(|c| c == '新'));
    }

    #[tokio::test]
    async fn remember_appends_list_item_and_creates_dirs() {
        let global = tempfile::tempdir().expect("global dir");
        let ws = tempfile::tempdir().expect("workspace dir");
        let provider = FileMemoryProvider::new(global.path().to_path_buf());
        provider
            .remember("first", Some(ws.path()))
            .await
            .expect("remember");
        provider
            .remember("second", Some(ws.path()))
            .await
            .expect("remember");
        let path = provider.project_path(ws.path());
        let content = read_memory_file(&path).expect("read");
        assert_eq!(content, "- first\n- second\n");
    }

    #[tokio::test]
    async fn remember_without_workspace_writes_global() {
        let global = tempfile::tempdir().expect("global dir");
        let provider = FileMemoryProvider::new(global.path().to_path_buf());
        provider
            .remember("global item", None)
            .await
            .expect("remember");
        let content = read_memory_file(&provider.global_path()).expect("read");
        assert_eq!(content, "- global item\n");
    }

    #[tokio::test]
    async fn remember_indents_multiline_content() {
        let global = tempfile::tempdir().expect("global dir");
        let provider = FileMemoryProvider::new(global.path().to_path_buf());
        provider
            .remember("line1\nline2\nline3", None)
            .await
            .expect("remember");
        let content = read_memory_file(&provider.global_path()).expect("read");
        assert_eq!(content, "- line1\n  line2\n  line3\n");
    }

    #[test]
    fn read_missing_file_is_empty() {
        let dir = tempfile::tempdir().expect("dir");
        let missing = dir.path().join("missing/MEMORY.md");
        let content = read_memory_file(&missing).expect("read");
        assert_eq!(content, "");
    }

    fn _assert_path_helpers(p: &Path) -> bool {
        p.as_os_str().is_empty()
    }
}
