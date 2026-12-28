pub use agent_engine::search::*;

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
