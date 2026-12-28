use serde::{Deserialize, Serialize};

use crate::PROTOCOL_VERSION;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InitializeParams {
    #[serde(default)]
    pub client_version: String,
    #[serde(default)]
    pub since_seq: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitializeResult {
    pub protocol_version: u32,
    pub server_version: String,
    pub busy: bool,
    pub last_seq: u64,
    #[serde(default)]
    pub pid: u32,
}

impl InitializeResult {
    pub fn is_compatible(&self) -> bool {
        self.protocol_version == PROTOCOL_VERSION
    }
}

#[cfg(windows)]
const PIPE_PREFIX: &str = r"\\.\pipe\agent-";

fn user_slug(user: &str) -> String {
    let mut slug = String::new();
    let mut pending_dash = false;
    for ch in user.chars() {
        let ch = ch.to_ascii_lowercase();
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(ch);
        } else {
            pending_dash = true;
        }
    }

    if slug.is_empty() {
        slug.push_str("default");
    }
    slug
}

pub fn pipe_name_for(user: &str) -> String {
    let slug = user_slug(user);
    #[cfg(windows)]
    {
        format!("{PIPE_PREFIX}{slug}")
    }
    #[cfg(unix)]
    {
        let file = format!("agent-{slug}.sock");
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()) {
            return std::path::Path::new(&dir)
                .join(&file)
                .to_string_lossy()
                .into_owned();
        }
        std::env::temp_dir()
            .join(&file)
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(not(any(windows, unix)))]
    {
        format!("agent-{slug}")
    }
}

pub fn default_pipe_name() -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    pipe_name_for(&user)
}
