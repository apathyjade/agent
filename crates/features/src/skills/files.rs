//! 技能文件读取：定位目标技能并受限读取 `SKILL.md`。

use std::io::Read;
use std::path::Path;

use agent_core::error::{AppError, Result};

use super::InstalledSkill;

/// 单次 `SKILL.md` 读取上限：256 KiB。
pub(super) const MAX_CONTENT_BYTES: u64 = 256 * 1024;

/// 同时按名称与作用域查找已安装技能。
///
/// CLI 可能在两个作用域里报告同名技能，只按名称匹配会返回先出现的那一行。
/// 请求的作用域才是权威。
pub(super) fn find_target<'a>(
    skills: &'a [InstalledSkill],
    name: &str,
    scope: &str,
) -> Option<&'a InstalledSkill> {
    skills
        .iter()
        .find(|skill| skill.name == name && skill.scope == scope)
}

/// 读取技能的 `SKILL.md`，超过 256 KiB 时截断。
///
/// `path` 可以是技能目录或文件本身。文件缺失或不可读时返回
/// [`AppError::NotFound`]。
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
