//! 项目概况快照存储：按 `<data_dir>/project-overviews/<root hash>.json`
//! 分文件，内部再按分支分区，写入采用临时文件 + rename 原子替换。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use agent_core::error::AppError;
use serde::{Deserialize, Serialize};

use super::fingerprint::{self, sha256_hex, Fingerprints};

/// 固定的 5 个语义分节名。
pub const SECTION_NAMES: [&str; 5] = [
    "overview",
    "structure",
    "entrypoints",
    "conventions",
    "docs",
];

/// 单个分支的概况快照。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OverviewProfile {
    /// 快照结构版本，固定 1。
    pub schema_version: u32,
    /// 生成时间（RFC3339）。
    pub generated_at: String,
    /// `initial` | `refresh` | `promoted`。
    pub trigger: String,
    pub generated_from_branch: Option<String>,
    pub generated_from_commit: Option<String>,
    pub fingerprints: Fingerprints,
    /// L1 事实与文档摘录的输入摘要。
    pub inputs_digest: String,
    /// 5 个固定节。
    pub sections: BTreeMap<String, String>,
    #[serde(default)]
    pub stale_marked: bool,
    #[serde(default)]
    pub change_signal: Option<String>,
    #[serde(default)]
    pub last_failed_fingerprint: Option<String>,
    #[serde(default)]
    pub failed_at: Option<String>,
    #[serde(default)]
    pub failed_attempts: u32,
}

/// 一个工作区根的按分支快照集合。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BranchProfiles {
    pub schema_version: u32,
    pub root: String,
    /// key 为分支名或 `"*"`。
    pub branches: BTreeMap<String, OverviewProfile>,
}

/// 项目概况快照存储。
#[derive(Debug, Clone)]
pub struct OverviewStore {
    base_dir: PathBuf,
}

impl OverviewStore {
    /// 根目录为 `<data_dir>/project-overviews`；按需创建。
    pub fn new(data_dir: &Path) -> Self {
        Self {
            base_dir: data_dir.join("project-overviews"),
        }
    }

    fn file_path(&self, root: &Path) -> PathBuf {
        let normalized = normalize_root(root);
        let hash = sha256_hex(normalized.as_bytes());
        self.base_dir.join(format!("{hash}.json"))
    }

    /// 读取某个工作区根的全部分支快照；文件不存在返回空集合。
    pub fn load(&self, root: &Path) -> Result<BranchProfiles, AppError> {
        let path = self.file_path(root);
        if !path.exists() {
            return Ok(BranchProfiles::default());
        }
        let content = std::fs::read_to_string(&path)?;
        serde_json::from_str(&content)
            .map_err(|e| AppError::Workspace(format!("Corrupted overview store: {e}")))
    }

    /// 原子写入整份分支快照集合。
    pub fn save(&self, root: &Path, profiles: &BranchProfiles) -> Result<(), AppError> {
        std::fs::create_dir_all(&self.base_dir)?;
        let path = self.file_path(root);
        let content = serde_json::to_string_pretty(profiles)?;
        let tmp = self.base_dir.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        if let Err(err) = std::fs::write(&tmp, content) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
        if let Err(err) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
        Ok(())
    }

    /// 读取某个分支的快照。
    pub fn get(&self, root: &Path, branch: &str) -> Result<Option<OverviewProfile>, AppError> {
        let profiles = self.load(root)?;
        Ok(profiles.branches.get(branch).cloned())
    }

    /// 读-改-写整份文件（由调用方串行化）。
    pub fn put(
        &self,
        root: &Path,
        branch: &str,
        profile: &OverviewProfile,
    ) -> Result<(), AppError> {
        let mut profiles = self.load(root)?;
        profiles.schema_version = 1;
        profiles.root = normalize_root(root);
        profiles
            .branches
            .insert(branch.to_string(), profile.clone());
        self.save(root, &profiles)
    }

    /// 合并成功后调用：会话快照指纹与当前树一致时把 `from_branch` 提升为
    /// `to_branch` 并删除源条目；不一致或不存在时把目标标 stale 并写入变更信号。
    pub fn on_merge(
        &self,
        root: &Path,
        from_branch: &str,
        to_branch: &str,
        change_signal: Option<String>,
    ) -> Result<bool, AppError> {
        let mut profiles = self.load(root)?;
        let Some(source) = profiles.branches.get(from_branch).cloned() else {
            return Ok(false);
        };
        let current = fingerprint::compute(root)?;
        if source.fingerprints == current {
            let mut promoted = source;
            promoted.trigger = "promoted".to_string();
            promoted.stale_marked = false;
            promoted.change_signal = None;
            profiles.branches.insert(to_branch.to_string(), promoted);
            if from_branch != to_branch {
                profiles.branches.remove(from_branch);
            }
            self.save(root, &profiles)?;
            return Ok(true);
        }
        if let Some(target) = profiles.branches.get_mut(to_branch) {
            target.stale_marked = true;
            if change_signal.is_some() {
                target.change_signal = change_signal;
            }
        }
        self.save(root, &profiles)?;
        Ok(false)
    }
}

/// 规范化 root 为绝对、正斜杠、无尾部斜杠的路径字符串。
fn normalize_root(root: &Path) -> String {
    let abs = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(root))
            .unwrap_or_else(|_| root.to_path_buf())
    };
    let text = abs.to_string_lossy().replace('\\', "/");
    text.trim_end_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "agent-overview-store-{}-{}",
            tag,
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("create temp dir");
        root
    }

    fn profile(fingerprint: Fingerprints, sections_value: &str) -> OverviewProfile {
        let mut sections = BTreeMap::new();
        sections.insert("overview".to_string(), sections_value.to_string());
        OverviewProfile {
            schema_version: 1,
            generated_at: "2026-12-17T00:00:00Z".to_string(),
            trigger: "initial".to_string(),
            generated_from_branch: Some("feat".to_string()),
            generated_from_commit: None,
            fingerprints: fingerprint,
            inputs_digest: "digest".to_string(),
            sections,
            ..Default::default()
        }
    }

    #[test]
    fn overview_store_put_get_roundtrip() {
        let data = temp_dir("data");
        let workspace = temp_dir("ws");
        let store = OverviewStore::new(&data);
        let fp = fingerprint::compute(&workspace).expect("fp");
        let p = profile(fp.clone(), "body");
        store.put(&workspace, "main", &p).expect("put");
        let got = store
            .get(&workspace, "main")
            .expect("get")
            .expect("profile exists");
        assert_eq!(
            got.sections.get("overview").map(String::as_str),
            Some("body")
        );
        assert_eq!(got.fingerprints, fp);

        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn overview_store_isolates_different_roots() {
        let data = temp_dir("data");
        let ws_a = temp_dir("ws-a");
        let ws_b = temp_dir("ws-b");
        let store = OverviewStore::new(&data);
        let fp = Fingerprints::default();
        store
            .put(&ws_a, "main", &profile(fp.clone(), "a"))
            .expect("put a");
        store
            .put(&ws_b, "main", &profile(fp.clone(), "b"))
            .expect("put b");
        assert_eq!(
            store
                .get(&ws_a, "main")
                .expect("get a")
                .expect("a")
                .sections["overview"],
            "a"
        );
        assert_eq!(
            store
                .get(&ws_b, "main")
                .expect("get b")
                .expect("b")
                .sections["overview"],
            "b"
        );

        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&ws_a);
        let _ = std::fs::remove_dir_all(&ws_b);
    }

    #[test]
    fn overview_store_on_merge_promotes_when_fingerprint_matches() {
        let data = temp_dir("data");
        let workspace = temp_dir("ws");
        let store = OverviewStore::new(&data);
        let current = fingerprint::compute(&workspace).expect("fp");
        store
            .put(&workspace, "feat", &profile(current.clone(), "from-feat"))
            .expect("put feat");

        let promoted = store
            .on_merge(&workspace, "feat", "main", Some("signal".to_string()))
            .expect("on_merge");
        assert!(promoted);
        let target = store
            .get(&workspace, "main")
            .expect("get")
            .expect("target exists");
        assert_eq!(target.trigger, "promoted");
        assert_eq!(target.sections["overview"], "from-feat");
        assert_eq!(target.fingerprints, current);
        assert!(store.get(&workspace, "feat").expect("get").is_none());

        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn overview_store_on_merge_marks_stale_on_mismatch() {
        let data = temp_dir("data");
        let workspace = temp_dir("ws");
        let store = OverviewStore::new(&data);
        let mut old_fp = fingerprint::compute(&workspace).expect("fp");
        old_fp.paths = "stale".to_string();
        store
            .put(&workspace, "feat", &profile(old_fp, "from-feat"))
            .expect("put feat");
        store
            .put(
                &workspace,
                "main",
                &profile(Fingerprints::default(), "main-body"),
            )
            .expect("put main");

        let promoted = store
            .on_merge(&workspace, "feat", "main", Some("changed".to_string()))
            .expect("on_merge");
        assert!(!promoted);
        let target = store
            .get(&workspace, "main")
            .expect("get")
            .expect("target exists");
        assert!(target.stale_marked);
        assert_eq!(target.change_signal.as_deref(), Some("changed"));
        assert_eq!(target.sections["overview"], "main-body");
        assert!(store.get(&workspace, "feat").expect("get").is_some());

        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn overview_store_reports_corrupted_file() {
        let data = temp_dir("data");
        let workspace = temp_dir("ws");
        let store = OverviewStore::new(&data);
        std::fs::create_dir_all(&store.base_dir).expect("mkdir");
        let path = store.file_path(&workspace);
        std::fs::write(&path, "{not json").expect("write corrupt");
        assert!(store.load(&workspace).is_err());

        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&workspace);
    }
}
