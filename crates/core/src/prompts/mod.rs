pub mod frontmatter;
pub mod ids;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use thiserror::Error;

const BUILTIN_SOURCES: &[&str] = &[
    include_str!("builtin/task_protocol/common.md"),
    include_str!("builtin/task_protocol/auto.md"),
    include_str!("builtin/task_protocol/todo.md"),
    include_str!("builtin/task_protocol/dag.md"),
    include_str!("builtin/session/default.md"),
    include_str!("builtin/session/scaffold.md"),
    include_str!("builtin/session/continuation.md"),
    include_str!("builtin/session/closure.md"),
    include_str!("builtin/session/retry.md"),
    include_str!("builtin/role/planner.md"),
    include_str!("builtin/role/explorer.md"),
    include_str!("builtin/role/editor.md"),
    include_str!("builtin/role/runner.md"),
    include_str!("builtin/role/reviewer.md"),
    include_str!("builtin/role/researcher.md"),
    include_str!("builtin/role/default.md"),
    include_str!("builtin/role/cot_steps.md"),
    include_str!("builtin/role/thinker.md"),
    include_str!("builtin/role/critic.md"),
    include_str!("builtin/role/mcp_bridge.md"),
    include_str!("builtin/planner/system.md"),
    include_str!("builtin/planner/decompose.md"),
    include_str!("builtin/routing/scope.md"),
    include_str!("builtin/workflow/generate.md"),
    include_str!("builtin/overview/generate.md"),
    include_str!("builtin/overview/update.md"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PromptCategory {
    TaskProtocol,
    Session,
    Role,
    Planner,
    Routing,
    Clarification,
    Workflow,
    Tool,
}

impl PromptCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TaskProtocol => "task_protocol",
            Self::Session => "session",
            Self::Role => "role",
            Self::Planner => "planner",
            Self::Routing => "routing",
            Self::Clarification => "clarification",
            Self::Workflow => "workflow",
            Self::Tool => "tool",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "task_protocol" => Some(Self::TaskProtocol),
            "session" => Some(Self::Session),
            "role" => Some(Self::Role),
            "planner" => Some(Self::Planner),
            "routing" => Some(Self::Routing),
            "clarification" => Some(Self::Clarification),
            "workflow" => Some(Self::Workflow),
            "tool" => Some(Self::Tool),
            _ => None,
        }
    }

    pub fn is_critical(&self) -> bool {
        matches!(
            self,
            Self::TaskProtocol
                | Self::Session
                | Self::Role
                | Self::Planner
                | Self::Routing
                | Self::Clarification
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptSource {
    Builtin,
    Global(PathBuf),
    Project(PathBuf),
}

impl PromptSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Global(_) => "global",
            Self::Project(_) => "project",
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Builtin => None,
            Self::Global(path) | Self::Project(path) => Some(path),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PromptDoc {
    pub id: String,
    pub title: String,
    pub category: PromptCategory,
    pub description: String,
    pub body: String,
    pub source: PromptSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideScope {
    Global,
    Project,
}

impl OverrideScope {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "global" => Some(Self::Global),
            "project" => Some(Self::Project),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Project => "project",
        }
    }
}

#[derive(Debug, Error)]
pub enum PromptError {
    #[error("unknown prompt id: {0}")]
    UnknownId(String),
    #[error("prompt body is empty or only placeholders")]
    EmptyBody,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Default, Clone)]
pub struct PromptCatalog {
    effective: BTreeMap<String, PromptDoc>,
    invalid: BTreeSet<String>,
}

impl PromptCatalog {
    pub fn load(global_root: Option<&Path>, project_root: Option<&Path>) -> Self {
        let mut builtin = BTreeMap::new();
        for text in BUILTIN_SOURCES {
            match parse_doc(text, PromptSource::Builtin) {
                Some(doc) => {
                    builtin.insert(doc.id.clone(), doc);
                }
                None => log::warn!("builtin prompt failed to parse"),
            }
        }

        let mut catalog = Self {
            effective: builtin,
            invalid: BTreeSet::new(),
        };
        if let Some(root) = global_root {
            catalog.apply_root(root, false);
        }
        if let Some(root) = project_root {
            catalog.apply_root(root, true);
        }
        catalog
    }

    pub fn get(&self, id: &str) -> &str {
        match self.effective.get(id) {
            Some(doc) => doc.body.as_str(),
            None => {
                log::warn!("prompt not found: {}", id);
                ""
            }
        }
    }

    pub fn doc(&self, id: &str) -> Option<&PromptDoc> {
        self.effective.get(id)
    }

    pub fn docs(&self) -> Vec<&PromptDoc> {
        let mut docs: Vec<&PromptDoc> = self.effective.values().collect();
        docs.sort_by(|a, b| {
            a.category
                .as_str()
                .cmp(b.category.as_str())
                .then_with(|| a.id.cmp(&b.id))
        });
        docs
    }

    pub fn is_invalid(&self, id: &str) -> bool {
        self.invalid.contains(id)
    }

    fn apply_root(&mut self, root: &Path, project: bool) {
        let dir = root.join("prompts");
        if !dir.is_dir() {
            return;
        }
        for path in walk_markdown(&dir) {
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_string();
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) => {
                    log::warn!("cannot read prompt '{}': {}", path.display(), error);
                    self.invalid.insert(stem);
                    continue;
                }
            };
            let source = if project {
                PromptSource::Project(path.clone())
            } else {
                PromptSource::Global(path.clone())
            };
            let parsed = parse_doc(&text, source).filter(|doc| doc.id == stem);
            match parsed {
                Some(doc) => {
                    if doc.body.trim().is_empty()
                        || (doc.category.is_critical() && is_placeholder_body(&doc.body))
                    {
                        log::warn!(
                            "prompt override '{}' is blank; keeping previous",
                            path.display()
                        );
                        self.invalid.insert(doc.id);
                        continue;
                    }
                    self.invalid.remove(&doc.id);
                    self.effective.insert(doc.id.clone(), doc);
                }
                None => {
                    log::warn!("prompt override '{}' is malformed; ignored", path.display());
                    self.invalid.insert(stem);
                }
            }
        }
    }
}

pub type PromptStore = Arc<RwLock<Arc<PromptCatalog>>>;

pub fn new_store(global_root: Option<&Path>, project_root: Option<&Path>) -> PromptStore {
    Arc::new(RwLock::new(Arc::new(PromptCatalog::load(
        global_root,
        project_root,
    ))))
}

pub fn snapshot(store: &PromptStore) -> Arc<PromptCatalog> {
    match store.read() {
        Ok(guard) => Arc::clone(&guard),
        Err(poisoned) => Arc::clone(&poisoned.into_inner()),
    }
}

pub fn builtin_catalog() -> Arc<PromptCatalog> {
    Arc::new(PromptCatalog::load(None, None))
}

pub fn builtin_store() -> PromptStore {
    Arc::new(RwLock::new(builtin_catalog()))
}

pub fn is_placeholder_body(body: &str) -> bool {
    let mut rest = String::new();
    let mut cursor = body;
    while let Some(start) = cursor.find("{{") {
        rest.push_str(&cursor[..start]);
        match cursor[start..].find("}}") {
            Some(end) => cursor = &cursor[start + end + 2..],
            None => {
                cursor = "";
                break;
            }
        }
    }
    rest.push_str(cursor);
    rest.trim().is_empty()
}

pub fn save_override(
    global_root: &Path,
    project_root: &Path,
    id: &str,
    body: &str,
    scope: OverrideScope,
) -> Result<PathBuf, PromptError> {
    let catalog = PromptCatalog::load(Some(global_root), Some(project_root));
    let doc = catalog
        .doc(id)
        .ok_or_else(|| PromptError::UnknownId(id.to_string()))?;
    if doc.category.is_critical() && is_placeholder_body(body) {
        return Err(PromptError::EmptyBody);
    }

    let root = match scope {
        OverrideScope::Global => global_root,
        OverrideScope::Project => project_root,
    };
    let path = root
        .join("prompts")
        .join(doc.category.as_str())
        .join(format!("{id}.md"));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = format!(
        "---\nid: {id}\ntitle: {}\ncategory: {}\ndescription: {}\n---\n{}\n",
        doc.title,
        doc.category.as_str(),
        doc.description,
        body.trim_end()
    );
    std::fs::write(&path, content)?;
    Ok(path)
}

pub fn reset_override(
    global_root: &Path,
    project_root: &Path,
    id: &str,
    scope: OverrideScope,
) -> Result<bool, PromptError> {
    let catalog = PromptCatalog::load(Some(global_root), Some(project_root));
    let category = catalog
        .doc(id)
        .map(|doc| doc.category)
        .ok_or_else(|| PromptError::UnknownId(id.to_string()))?;
    let root = match scope {
        OverrideScope::Global => global_root,
        OverrideScope::Project => project_root,
    };
    let path = root
        .join("prompts")
        .join(category.as_str())
        .join(format!("{id}.md"));
    if !path.exists() {
        return Ok(false);
    }
    std::fs::remove_file(path)?;
    Ok(true)
}

pub fn reset_all(
    global_root: &Path,
    project_root: &Path,
    scope: OverrideScope,
) -> Result<usize, PromptError> {
    let root = match scope {
        OverrideScope::Global => global_root,
        OverrideScope::Project => project_root,
    };
    let dir = root.join("prompts");
    if !dir.is_dir() {
        return Ok(0);
    }
    let removed = walk_markdown(&dir).len();
    std::fs::remove_dir_all(&dir)?;
    Ok(removed)
}

fn parse_doc(text: &str, source: PromptSource) -> Option<PromptDoc> {
    let (fields, body) = frontmatter::parse(text)?;
    let id = fields.get("id")?.trim().to_string();
    if id.is_empty() {
        return None;
    }
    let category = PromptCategory::parse(fields.get("category")?)?;
    Some(PromptDoc {
        title: fields.get("title").cloned().unwrap_or_else(|| id.clone()),
        description: fields.get("description").cloned().unwrap_or_default(),
        id,
        category,
        body,
        source,
    })
}

fn walk_markdown(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            log::warn!("cannot read prompts dir '{}': {}", dir.display(), error);
            return out;
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            out.extend(walk_markdown(&path));
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            out.push(path);
        }
    }
    out
}
