use std::io::Read;
use std::path::Path;

use agent_core::error::{AppError, Result};

use super::InstalledSkill;

pub(super) const MAX_CONTENT_BYTES: u64 = 256 * 1024;

pub(super) fn find_target<'a>(
    skills: &'a [InstalledSkill],
    name: &str,
    scope: &str,
) -> Option<&'a InstalledSkill> {
    skills
        .iter()
        .find(|skill| skill.name == name && skill.scope == scope)
}

pub(super) fn read_content_file(path: &Path) -> Result<String> {
    let file_path = if path.is_dir() {
        path.join("SKILL.md")
    } else {
        path.to_path_buf()
    };

    let file = std::fs::File::open(&file_path)
        .map_err(|err| AppError::NotFound(format!("cannot read {}: {err}", file_path.display())))?;

    let mut bytes = Vec::new();
    file.take(MAX_CONTENT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| AppError::Skill(format!("cannot read {}: {err}", file_path.display())))?;

    if bytes.len() as u64 > MAX_CONTENT_BYTES {
        bytes.truncate(MAX_CONTENT_BYTES as usize);
    }

    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
