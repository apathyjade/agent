//! 工作区检索（ripgrep 包装）。
//!
//! 实现已下沉到 `agent_engine::search`（引擎的 code_explorer worker 直接使用），
//! 此处保留同名转出。

pub use agent_engine::search::*;

/// 判断目录名是否应被遍历 / 监听跳过。
///
/// 统一沿用引擎的 `EXCLUDED_DIRS`，另补上监听侧历史沿用的虚拟环境与
/// 构建产物目录，并显式过滤 `.git`。
pub fn is_excluded_dir(name: &str) -> bool {
    if name == ".git" {
        return true;
    }
    agent_engine::search::EXCLUDED_DIRS.contains(&name)
        || matches!(name, "__pycache__" | ".venv" | "venv" | ".svelte-kit")
}

#[cfg(test)]
mod tests {
    use super::is_excluded_dir;

    #[test]
    fn is_excluded_dir_matches_ignored_names() {
        assert!(is_excluded_dir(".git"));
        assert!(is_excluded_dir("node_modules"));
        assert!(is_excluded_dir("target"));
        assert!(!is_excluded_dir("src"));
        assert!(!is_excluded_dir("docs"));
    }
}
