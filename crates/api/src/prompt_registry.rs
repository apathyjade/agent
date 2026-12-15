//! 提示词注册表：列出生效正文、写入/删除全局与项目覆盖层。
//!
//! 写操作完成后立即重载快照并广播 `prompt_catalog_updated`，不等待
//! 文件监听的防抖窗口，保证同一回合内后续读取看到新正文。

use std::path::PathBuf;

use agent_core::prompts::{self, OverrideScope, PromptError};
use serde::Serialize;

use crate::state::AppState;

/// 一条提示词在 UI 上的完整视图。
#[derive(Debug, Clone, Serialize)]
pub struct PromptCatalogItem {
    pub id: String,
    pub title: String,
    pub category: String,
    pub description: String,
    /// `builtin` / `global` / `project`。
    pub source: String,
    /// 覆盖文件路径；内置默认没有路径。
    pub path: Option<String>,
    pub body: String,
    /// 该 id 存在被忽略的无效覆盖文件。
    pub invalid: bool,
}

/// 列出全部生效提示词，按分类与 id 排序。
pub fn list_catalog(state: &AppState) -> Vec<PromptCatalogItem> {
    let catalog = state.prompt_catalog();
    catalog
        .docs()
        .into_iter()
        .map(|doc| PromptCatalogItem {
            id: doc.id.clone(),
            title: doc.title.clone(),
            category: doc.category.as_str().to_string(),
            description: doc.description.clone(),
            source: doc.source.as_str().to_string(),
            path: doc
                .source
                .path()
                .map(|path| path.display().to_string()),
            body: doc.body.clone(),
            invalid: catalog.is_invalid(&doc.id),
        })
        .collect()
}

/// 写入一层覆盖；关键类别拒绝空白正文。
pub fn save_override(
    state: &AppState,
    id: &str,
    body: &str,
    scope: OverrideScope,
) -> Result<PathBuf, PromptError> {
    let path = prompts::save_override(
        &state.prompts_global_root,
        &state.prompts_project_root,
        id,
        body,
        scope,
    )?;
    state.reload_prompts();
    state.notify_prompts_updated();
    Ok(path)
}

/// 删除单个覆盖；返回是否真的删掉了。
pub fn reset_override(
    state: &AppState,
    id: &str,
    scope: OverrideScope,
) -> Result<bool, PromptError> {
    let removed = prompts::reset_override(
        &state.prompts_global_root,
        &state.prompts_project_root,
        id,
        scope,
    )?;
    state.reload_prompts();
    state.notify_prompts_updated();
    Ok(removed)
}

/// 清空一层覆盖；返回删除数量。
pub fn reset_all_overrides(
    state: &AppState,
    scope: OverrideScope,
) -> Result<usize, PromptError> {
    let removed = prompts::reset_all(
        &state.prompts_global_root,
        &state.prompts_project_root,
        scope,
    )?;
    state.reload_prompts();
    state.notify_prompts_updated();
    Ok(removed)
}
