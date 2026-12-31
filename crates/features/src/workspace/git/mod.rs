mod cli;
mod identity;

pub use cli::GitCommandOutput;

use agent_core::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileStatus {
    pub path: String,
    pub status: String,
    pub staged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileChange {
    pub path: String,
    pub status: String,
    pub staged: bool,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitInfo {
    pub hash: String,
    pub author: String,
    pub timestamp: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlameLine {
    pub line: usize,
    pub content: String,
    pub commit_hash: String,
    pub author: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GitStatusInfo {
    pub initialized: bool,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub dirty_count: usize,
    pub has_remote: bool,
    pub ahead: usize,
    pub behind: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchInfo {
    pub name: String,
    pub is_current: bool,
    pub is_remote: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnchorLocalBranch {
    pub name: String,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub can_fast_forward: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnchorRemoteBranch {
    pub remote: String,
    pub name: String,
    pub local_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AnchorBranchList {
    pub local: Vec<AnchorLocalBranch>,
    pub remote: Vec<AnchorRemoteBranch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MergeOutcome {
    MergeCommit { merge_commit: String },
    FastForward { merge_commit: String },
    UpToDate { head: String },
    Conflict { paths: Vec<String> },
}

pub struct GitIntegration {
    repo: Option<git2::Repository>,
    root: Option<PathBuf>,
}

impl GitIntegration {
    pub fn open(path: &Path) -> Result<Self> {
        match git2::Repository::discover(path) {
            Ok(repo) => {
                let root = repo
                    .workdir()
                    .map(Path::to_path_buf)
                    .or_else(|| repo.path().parent().map(Path::to_path_buf));
                Ok(Self {
                    repo: Some(repo),
                    root,
                })
            }
            Err(_) => Ok(Self {
                repo: None,
                root: None,
            }),
        }
    }

    pub fn current_branch(&self) -> Result<Option<String>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(None),
        };
        match repo.head() {
            Ok(head) => Ok(if head.is_branch() {
                head.shorthand().map(str::to_string)
            } else {
                None
            }),
            Err(_) => {
                let head_ref = repo
                    .find_reference("HEAD")
                    .map_err(|e| AppError::Workspace(format!("Git head error: {e}")))?;
                Ok(head_ref
                    .symbolic_target()
                    .and_then(|target| target.strip_prefix("refs/heads/"))
                    .map(str::to_string))
            }
        }
    }

    pub fn head(&self) -> Result<Option<String>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(None),
        };
        match repo.head() {
            Ok(head) => Ok(head.peel_to_commit().ok().map(|c| c.id().to_string())),
            Err(_) => Ok(None),
        }
    }

    pub fn status_summary(&self) -> Result<GitStatusInfo> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(GitStatusInfo::default()),
        };

        let branch = self.current_branch()?;
        let head = self.head()?;
        let dirty_count = self.status()?.len();
        let has_remote = repo
            .remotes()
            .map(|remotes| !remotes.is_empty())
            .unwrap_or(false);

        let mut ahead = 0usize;
        let mut behind = 0usize;
        if let Some(name) = branch.as_deref() {
            if let Ok(local) = repo.find_branch(name, git2::BranchType::Local) {
                if let Ok(upstream) = local.upstream() {
                    let local_oid = local
                        .get()
                        .target()
                        .and_then(|oid| repo.find_commit(oid).ok().map(|c| c.id()));
                    let upstream_oid = upstream
                        .get()
                        .target()
                        .and_then(|oid| repo.find_commit(oid).ok().map(|c| c.id()));
                    if let (Some(local_oid), Some(upstream_oid)) = (local_oid, upstream_oid) {
                        if let Ok((a, b)) = repo.graph_ahead_behind(local_oid, upstream_oid) {
                            ahead = a;
                            behind = b;
                        }
                    }
                }
            }
        }

        Ok(GitStatusInfo {
            initialized: true,
            branch,
            head,
            dirty_count,
            has_remote,
            ahead,
            behind,
        })
    }

    pub fn list_branches(&self) -> Result<Vec<BranchInfo>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };
        let current = self.current_branch()?;
        let mut results = Vec::new();
        let branches = repo
            .branches(None)
            .map_err(|e| AppError::Workspace(format!("Git branches error: {e}")))?;
        for item in branches {
            let (branch, branch_type) =
                item.map_err(|e| AppError::Workspace(format!("Git branch error: {e}")))?;
            let Some(name) = branch.name().ok().flatten().map(str::to_string) else {
                continue;
            };
            let is_remote = branch_type == git2::BranchType::Remote;
            let is_current = !is_remote && current.as_deref() == Some(name.as_str());
            results.push(BranchInfo {
                name,
                is_current,
                is_remote,
            });
        }
        Ok(results)
    }

    fn checked_out_branches(&self) -> Result<BTreeSet<String>> {
        let out = self.run_git(&["worktree", "list", "--porcelain"])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        let mut branches = BTreeSet::new();
        for line in out.stdout.lines() {
            if let Some(name) = line.strip_prefix("branch refs/heads/") {
                branches.insert(name.trim().to_string());
            }
        }
        Ok(branches)
    }

    fn repository(&self) -> Result<&git2::Repository> {
        self.repo
            .as_ref()
            .ok_or_else(|| AppError::Workspace("not a git repository".to_string()))
    }

    pub fn validate_anchor_branch(&self, name: &str) -> Result<String> {
        if name.trim().is_empty() || name.starts_with("ai/") || name.starts_with('-') {
            return Err(AppError::InvalidInput(format!(
                "invalid anchor branch '{name}': must be a local branch and cannot start with 'ai/'"
            )));
        }
        let repo = self.repository()?;
        let branch = repo
            .find_branch(name, git2::BranchType::Local)
            .map_err(|_| AppError::Workspace(format!("anchor branch '{name}' does not exist")))?;
        let commit = branch
            .get()
            .peel_to_commit()
            .map_err(|e| AppError::Workspace(format!("anchor branch '{name}' error: {e}")))?;
        Ok(commit.id().to_string())
    }

    pub fn list_anchor_branches(&self) -> Result<AnchorBranchList> {
        let Some(repo) = &self.repo else {
            return Ok(AnchorBranchList::default());
        };
        let current = self.current_branch()?;
        let checked_out = self.checked_out_branches()?;
        let remotes = repo
            .remotes()
            .map_err(|e| AppError::Workspace(format!("Git remotes error: {e}")))?;
        let mut remote_names: Vec<String> = remotes.iter().flatten().map(str::to_string).collect();
        remote_names.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));

        let mut local = Vec::new();
        let branches = repo
            .branches(Some(git2::BranchType::Local))
            .map_err(|e| AppError::Workspace(format!("Git branches error: {e}")))?;
        for item in branches {
            let (branch, _) =
                item.map_err(|e| AppError::Workspace(format!("Git branch error: {e}")))?;
            let Some(name) = branch.name().ok().flatten().map(str::to_string) else {
                continue;
            };
            if name.starts_with("ai/") {
                continue;
            }
            let is_current = current.as_deref() == Some(name.as_str());
            let mut upstream = None;
            let mut ahead = 0usize;
            let mut behind = 0usize;
            let mut can_fast_forward = false;
            if let Ok(upstream_branch) = branch.upstream() {
                let upstream_ref = upstream_branch.get();
                let upstream_name = upstream_ref.name().unwrap_or("");
                if let Some(short) = upstream_name.strip_prefix("refs/remotes/") {
                    upstream = Some(short.to_string());
                }
                if let (Some(local_oid), Some(upstream_oid)) =
                    (branch.get().target(), upstream_ref.target())
                {
                    if let Ok((a, b)) = repo.graph_ahead_behind(local_oid, upstream_oid) {
                        ahead = a;
                        behind = b;
                    }
                }
                if let Some((_, remote_branch)) = upstream_name
                    .strip_prefix("refs/remotes/")
                    .and_then(|rest| rest.split_once('/'))
                {
                    can_fast_forward = remote_branch == name
                        && ahead == 0
                        && behind > 0
                        && !checked_out.contains(&name);
                }
            }
            local.push(AnchorLocalBranch {
                name,
                is_current,
                upstream,
                ahead,
                behind,
                can_fast_forward,
            });
        }
        local.sort_by(|a, b| {
            b.is_current
                .cmp(&a.is_current)
                .then_with(|| a.name.cmp(&b.name))
        });

        let mut remote = Vec::new();
        let remote_branches = repo
            .branches(Some(git2::BranchType::Remote))
            .map_err(|e| AppError::Workspace(format!("Git branches error: {e}")))?;
        for item in remote_branches {
            let (branch, _) =
                item.map_err(|e| AppError::Workspace(format!("Git branch error: {e}")))?;
            let Some(full_name) = branch.name().ok().flatten().map(str::to_string) else {
                continue;
            };
            let Some((remote_name, branch_name)) = remote_names.iter().find_map(|remote| {
                full_name
                    .strip_prefix(&format!("{remote}/"))
                    .map(|rest| (remote.clone(), rest.to_string()))
            }) else {
                continue;
            };
            if branch_name == "HEAD" || branch_name.starts_with("ai/") {
                continue;
            }
            let local_exists = repo
                .find_branch(&branch_name, git2::BranchType::Local)
                .is_ok();
            remote.push(AnchorRemoteBranch {
                remote: remote_name,
                name: branch_name,
                local_exists,
            });
        }
        remote.sort_by(|a, b| a.remote.cmp(&b.remote).then_with(|| a.name.cmp(&b.name)));

        Ok(AnchorBranchList { local, remote })
    }

    pub fn fetch_all_prune(&self) -> Result<String> {
        let out = self.run_git(&["fetch", "--all", "--prune"])?;
        if !out.success {
            let message = if out.stderr.trim().is_empty() {
                out.stdout.trim()
            } else {
                out.stderr.trim()
            };
            return Err(AppError::Workspace(format!("git fetch failed: {message}")));
        }
        Ok(out.stdout)
    }

    pub fn create_branch_from_remote(&self, remote: &str, branch: &str) -> Result<()> {
        if remote.trim().is_empty()
            || remote.starts_with('-')
            || branch.trim().is_empty()
            || branch.starts_with('-')
            || branch == "HEAD"
            || branch.starts_with("ai/")
        {
            return Err(AppError::InvalidInput(format!(
                "invalid remote branch '{remote}/{branch}'"
            )));
        }
        let repo = self.repository()?;
        repo.find_remote(remote)
            .map_err(|_| AppError::Workspace(format!("remote '{remote}' does not exist")))?;
        if repo.find_branch(branch, git2::BranchType::Local).is_ok() {
            return Err(AppError::InvalidInput(format!(
                "local branch '{branch}' already exists"
            )));
        }
        let remote_ref = format!("refs/remotes/{remote}/{branch}");
        if repo.find_reference(&remote_ref).is_err() {
            return Err(AppError::Workspace(format!(
                "remote branch '{remote}/{branch}' does not exist"
            )));
        }
        let tracking_target = format!("{remote}/{branch}");
        let out = self.run_git(&["branch", "--track", branch, &tracking_target])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(())
    }

    pub fn fast_forward_branch(&self, local_branch: &str) -> Result<String> {
        if local_branch.trim().is_empty()
            || local_branch.starts_with('-')
            || local_branch.starts_with("ai/")
        {
            return Err(AppError::InvalidInput(format!(
                "invalid local branch '{local_branch}'"
            )));
        }
        let repo = self.repository()?;
        let local = repo
            .find_branch(local_branch, git2::BranchType::Local)
            .map_err(|_| {
                AppError::Workspace(format!("local branch '{local_branch}' does not exist"))
            })?;
        if local.upstream().is_err() {
            return Err(AppError::Workspace(format!(
                "branch '{local_branch}' has no upstream"
            )));
        }
        let upstream = local
            .upstream()
            .map_err(|e| AppError::Workspace(format!("Git upstream error: {e}")))?;
        let upstream_ref = upstream.get();
        let upstream_name = upstream_ref.name().unwrap_or("");
        let Some((_, remote_branch)) = upstream_name
            .strip_prefix("refs/remotes/")
            .and_then(|rest| rest.split_once('/'))
        else {
            return Err(AppError::Workspace(format!(
                "branch '{local_branch}' does not track a remote branch"
            )));
        };
        if remote_branch != local_branch {
            return Err(AppError::Workspace(format!(
                "branch '{local_branch}' does not track a remote branch with the same name"
            )));
        }
        let local_oid = local
            .get()
            .target()
            .ok_or_else(|| AppError::Workspace(format!("branch '{local_branch}' has no commit")))?;
        let upstream_oid = upstream_ref.target().ok_or_else(|| {
            AppError::Workspace(format!("upstream '{upstream_name}' has no commit"))
        })?;
        let (ahead, behind) = repo
            .graph_ahead_behind(local_oid, upstream_oid)
            .map_err(|e| AppError::Workspace(format!("Git ahead/behind error: {e}")))?;
        if ahead > 0 && behind > 0 {
            return Err(AppError::Workspace(format!(
                "branch '{local_branch}' has diverged from its upstream"
            )));
        }
        if ahead > 0 {
            return Err(AppError::Workspace(format!(
                "branch '{local_branch}' is ahead of its upstream"
            )));
        }
        if behind == 0 {
            return Err(AppError::Workspace(format!(
                "branch '{local_branch}' is not behind its upstream"
            )));
        }
        let checked_out = self.checked_out_branches()?;
        if checked_out.contains(local_branch) {
            return Err(AppError::Workspace(format!(
                "branch '{local_branch}' is checked out in a worktree; use project pull instead"
            )));
        }
        let new_oid = upstream_oid.to_string();
        let old_oid = local_oid.to_string();
        let ref_name = format!("refs/heads/{local_branch}");
        let out = self.run_git(&["update-ref", &ref_name, &new_oid, &old_oid])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(new_oid)
    }

    pub fn is_dirty(&self) -> Result<bool> {
        Ok(!self.status()?.is_empty())
    }

    pub fn dirty_files(&self) -> Result<Vec<String>> {
        Ok(self.status()?.into_iter().map(|item| item.path).collect())
    }

    pub fn commit_all(&self, message: &str) -> Result<Option<String>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Err(AppError::Workspace("not a git repository".to_string())),
        };
        Self::commit_all_in_repo(repo, message)
    }

    fn commit_all_in_repo(repo: &git2::Repository, message: &str) -> Result<Option<String>> {
        let mut index = repo
            .index()
            .map_err(|e| AppError::Workspace(format!("Git index error: {e}")))?;
        index
            .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
            .map_err(|e| AppError::Workspace(format!("Git add error: {e}")))?;
        index
            .write()
            .map_err(|e| AppError::Workspace(format!("Git index write error: {e}")))?;
        let tree_id = index
            .write_tree()
            .map_err(|e| AppError::Workspace(format!("Git write tree error: {e}")))?;

        let head_commit = repo.head().ok().and_then(|head| head.peel_to_commit().ok());

        if let Some(parent) = &head_commit {
            if parent.tree_id() == tree_id {
                return Ok(None);
            }
        }

        let tree = repo
            .find_tree(tree_id)
            .map_err(|e| AppError::Workspace(format!("Git find tree error: {e}")))?;
        identity::ensure_identity(repo)?;
        let signature = repo
            .signature()
            .map_err(|e| AppError::Workspace(format!("git identity not configured: {e}")))?;
        let parents: Vec<&git2::Commit> = head_commit.iter().collect();
        let oid = repo
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                message,
                &tree,
                &parents,
            )
            .map_err(|e| AppError::Workspace(format!("Git commit error: {e}")))?;
        Ok(Some(oid.to_string()))
    }

    pub fn init_repo(root: &Path, initial_message: &str) -> Result<String> {
        std::fs::create_dir_all(root)
            .map_err(|e| AppError::Workspace(format!("Create directory error: {e}")))?;

        let repo = match git2::Repository::open(root) {
            Ok(repo) => repo,
            Err(_) => {
                let mut opts = git2::RepositoryInitOptions::new();
                opts.initial_head("main");
                git2::Repository::init_opts(root, &opts)
                    .map_err(|e| AppError::Workspace(format!("Git init error: {e}")))?
            }
        };

        if let Ok(head) = repo.head() {
            if let Ok(commit) = head.peel_to_commit() {
                return Ok(commit.id().to_string());
            }
        }

        match Self::commit_all_in_repo(&repo, initial_message)? {
            Some(sha) => Ok(sha),
            None => Err(AppError::Workspace("repository has no commits".to_string())),
        }
    }

    fn run_git(&self, args: &[&str]) -> Result<GitCommandOutput> {
        cli::run_git(self.root.as_deref(), args)
    }

    pub fn create_worktree(&self, path: &Path, branch: &str, base_commit: &str) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::Workspace(format!("Create worktree dir error: {e}")))?;
        }
        let path_str = path.to_string_lossy().into_owned();
        let out = self.run_git(&["worktree", "add", "-b", branch, &path_str, base_commit])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(())
    }

    pub fn attach_worktree(&self, path: &Path, branch: &str) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::Workspace(format!("Create worktree dir error: {e}")))?;
        }
        let path_str = path.to_string_lossy().into_owned();
        let out = self.run_git(&["worktree", "add", &path_str, branch])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(())
    }

    pub fn is_branch_checked_out(&self, branch: &str) -> Result<bool> {
        Ok(self.checked_out_branches()?.contains(branch))
    }

    pub fn remove_worktree(&self, path: &Path) -> Result<()> {
        if path.exists() {
            let path_str = path.to_string_lossy().into_owned();
            let out = self.run_git(&["worktree", "remove", "--force", &path_str])?;
            if !out.success {
                return Err(AppError::Workspace(out.stderr.trim().to_string()));
            }
        }
        let _ = self.run_git(&["worktree", "prune"])?;
        Ok(())
    }

    pub fn delete_branch(&self, branch: &str) -> Result<()> {
        let out = self.run_git(&["branch", "-D", branch])?;
        if out.success {
            return Ok(());
        }
        let combined = format!("{}\n{}", out.stdout, out.stderr);
        if combined.to_lowercase().contains("not found") {
            return Ok(());
        }
        Err(AppError::Workspace(out.stderr.trim().to_string()))
    }

    pub fn merge_branch(&self, branch: &str) -> Result<MergeOutcome> {
        if let Some(repo) = &self.repo {
            identity::ensure_identity(repo)?;
        }
        let out = self.run_git(&["merge", "--no-edit", branch])?;
        if out.success {
            let head = self.head()?.unwrap_or_default();
            let stdout_lower = out.stdout.to_lowercase();
            if stdout_lower.contains("already up to date") {
                return Ok(MergeOutcome::UpToDate { head });
            }
            if stdout_lower.contains("fast-forward") {
                return Ok(MergeOutcome::FastForward { merge_commit: head });
            }
            return Ok(MergeOutcome::MergeCommit { merge_commit: head });
        }

        let conflicts = self.run_git(&["diff", "--name-only", "--diff-filter=U"])?;
        let paths: Vec<String> = conflicts
            .stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        if paths.is_empty() {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        let _ = self.run_git(&["merge", "--abort"])?;
        Ok(MergeOutcome::Conflict { paths })
    }

    pub fn create_branch(&self, name: &str) -> Result<()> {
        let out = self.run_git(&["branch", name])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(())
    }

    pub fn switch_branch(&self, name: &str) -> Result<()> {
        let out = self.run_git(&["checkout", name])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(())
    }

    pub fn pull(&self) -> Result<String> {
        let out = self.run_git(&["pull", "--ff-only"])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(out.stdout)
    }

    pub fn push(&self) -> Result<String> {
        let out = self.run_git(&["push"])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(out.stdout)
    }

    pub fn changed_paths_between(&self, from: &str, to: &str) -> Result<Vec<String>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };
        let from_tree = repo
            .revparse_single(from)
            .and_then(|obj| obj.peel_to_tree())
            .map_err(|e| AppError::Workspace(format!("Git resolve '{from}' error: {e}")))?;
        let to_tree = repo
            .revparse_single(to)
            .and_then(|obj| obj.peel_to_tree())
            .map_err(|e| AppError::Workspace(format!("Git resolve '{to}' error: {e}")))?;
        let diff = repo
            .diff_tree_to_tree(Some(&from_tree), Some(&to_tree), None)
            .map_err(|e| AppError::Workspace(format!("Git diff error: {e}")))?;

        let mut paths = BTreeSet::new();
        for delta in diff.deltas() {
            if let Some(path) = delta.new_file().path() {
                paths.insert(path.to_string_lossy().to_string());
            }
            if let Some(path) = delta.old_file().path() {
                paths.insert(path.to_string_lossy().to_string());
            }
        }
        Ok(paths.into_iter().collect())
    }

    pub fn is_repo(&self) -> bool {
        self.repo.is_some()
    }

    pub fn status(&self) -> Result<Vec<GitFileStatus>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };

        let statuses = repo.statuses(None).map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git status error: {}", e))
        })?;

        let mut results = Vec::new();
        for entry in statuses.iter() {
            let flags = entry.status();
            let path = entry.path().unwrap_or("").to_string();

            let staged = flags.intersects(
                git2::Status::INDEX_NEW
                    | git2::Status::INDEX_MODIFIED
                    | git2::Status::INDEX_DELETED
                    | git2::Status::INDEX_RENAMED
                    | git2::Status::INDEX_TYPECHANGE,
            );

            let status = if flags.contains(git2::Status::WT_NEW)
                || flags.contains(git2::Status::INDEX_NEW)
            {
                "added"
            } else if flags.contains(git2::Status::WT_MODIFIED)
                || flags.contains(git2::Status::INDEX_MODIFIED)
            {
                "modified"
            } else if flags.contains(git2::Status::WT_DELETED)
                || flags.contains(git2::Status::INDEX_DELETED)
            {
                "deleted"
            } else if flags.contains(git2::Status::WT_RENAMED)
                || flags.contains(git2::Status::INDEX_RENAMED)
            {
                "renamed"
            } else if flags.contains(git2::Status::WT_TYPECHANGE)
                || flags.contains(git2::Status::INDEX_TYPECHANGE)
            {
                "typechange"
            } else {
                continue;
            };

            results.push(GitFileStatus {
                path,
                status: status.to_string(),
                staged,
            });
        }

        Ok(results)
    }

    pub fn diff(&self, path: Option<&str>) -> Result<String> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok("(not a git repository)".to_string()),
        };

        let mut opts = git2::DiffOptions::new();
        if let Some(p) = path {
            opts.pathspec(p);
        }

        let diff = repo
            .diff_index_to_workdir(None, Some(&mut opts))
            .map_err(|e| {
                agent_core::error::AppError::Workspace(format!("Git diff error: {}", e))
            })?;

        let mut result = String::new();
        diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
            let prefix = match line.origin() {
                '+' => "+",
                '-' => "-",
                ' ' => " ",
                _ => " ",
            };
            if let Ok(content) = std::str::from_utf8(line.content()) {
                let content = content.trim_end_matches('\n');
                result.push_str(&format!("{}{}\n", prefix, content));
            }
            true
        })
        .map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git diff print error: {}", e))
        })?;

        Ok(result)
    }

    pub fn changes(&self) -> Result<Vec<GitFileChange>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };

        let stats = self.head_stats()?;
        let mut results = Vec::new();
        for entry in self.status()? {
            let untracked = repo
                .status_file(Path::new(&entry.path))
                .map(|flags| flags.contains(git2::Status::WT_NEW))
                .unwrap_or(false);
            let status = if untracked {
                "untracked".to_string()
            } else {
                entry.status
            };
            let (additions, deletions) = stats
                .iter()
                .find(|(p, _, _)| *p == entry.path)
                .map(|(_, a, d)| (*a, *d))
                .unwrap_or((0, 0));
            results.push(GitFileChange {
                path: entry.path,
                status,
                staged: entry.staged,
                additions,
                deletions,
            });
        }

        Ok(results)
    }

    pub fn diff_vs_head(&self, path: Option<&str>) -> Result<String> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok("(not a git repository)".to_string()),
        };

        let mut opts = git2::DiffOptions::new();
        opts.include_untracked(true);
        opts.show_untracked_content(true);
        if let Some(p) = path {
            opts.pathspec(p);
        }

        let mut result = String::new();
        let head_tree = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
        if let Some(tree) = &head_tree {
            let diff = repo
                .diff_tree_to_index(Some(tree), None, Some(&mut opts))
                .map_err(|e| {
                    agent_core::error::AppError::Workspace(format!("Git diff error: {}", e))
                })?;
            Self::append_patch(&diff, &mut result)?;
        }
        let diff = repo
            .diff_index_to_workdir(None, Some(&mut opts))
            .map_err(|e| {
                agent_core::error::AppError::Workspace(format!("Git diff error: {}", e))
            })?;
        Self::append_patch(&diff, &mut result)?;

        Ok(result)
    }

    fn append_patch(diff: &git2::Diff, result: &mut String) -> Result<()> {
        diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
            let prefix = match line.origin() {
                '+' => "+",
                '-' => "-",
                _ => " ",
            };
            if let Ok(content) = std::str::from_utf8(line.content()) {
                let content = content.trim_end_matches('\n');
                result.push_str(&format!("{}{}\n", prefix, content));
            }
            true
        })
        .map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git diff print error: {}", e))
        })?;
        Ok(())
    }

    fn head_stats(&self) -> Result<Vec<(String, u32, u32)>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };

        let mut opts = git2::DiffOptions::new();
        opts.include_untracked(true);
        opts.show_untracked_content(true);
        opts.context_lines(0);

        let mut stats: Vec<(String, u32, u32)> = Vec::new();
        let head_tree = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
        if let Some(tree) = &head_tree {
            let diff = repo
                .diff_tree_to_index(Some(tree), None, Some(&mut opts))
                .map_err(|e| {
                    agent_core::error::AppError::Workspace(format!("Git diff error: {}", e))
                })?;
            Self::accumulate_stats(&diff, &mut stats)?;
        }
        let diff = repo
            .diff_index_to_workdir(None, Some(&mut opts))
            .map_err(|e| {
                agent_core::error::AppError::Workspace(format!("Git diff error: {}", e))
            })?;
        Self::accumulate_stats(&diff, &mut stats)?;

        Ok(stats)
    }

    fn accumulate_stats(diff: &git2::Diff, stats: &mut Vec<(String, u32, u32)>) -> Result<()> {
        diff.print(git2::DiffFormat::Patch, |delta, _hunk, line| {
            let path = delta
                .new_file()
                .path()
                .or_else(|| delta.old_file().path())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            if !stats.iter().any(|(p, _, _)| *p == path) {
                stats.push((path.clone(), 0, 0));
            }
            let content = std::str::from_utf8(line.content()).unwrap_or("");
            let is_header = content.starts_with("+++ ") || content.starts_with("--- ");
            if let Some(entry) = stats.iter_mut().find(|(p, _, _)| *p == path) {
                if !is_header {
                    match line.origin() {
                        '+' => entry.1 += 1,
                        '-' => entry.2 += 1,
                        _ => {}
                    }
                }
            }
            true
        })
        .map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git diff stats error: {}", e))
        })?;
        Ok(())
    }

    pub fn log(&self, n: usize) -> Result<Vec<CommitInfo>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };

        let mut revwalk = repo.revwalk().map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git revwalk error: {}", e))
        })?;
        revwalk.push_head().map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git push head error: {}", e))
        })?;
        revwalk.set_sorting(git2::Sort::TIME).map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git sort error: {}", e))
        })?;

        let mut commits = Vec::new();
        for (i, oid) in revwalk.enumerate() {
            if i >= n {
                break;
            }
            let oid = oid.map_err(|e| {
                agent_core::error::AppError::Workspace(format!("Git oid error: {}", e))
            })?;
            let commit = repo.find_commit(oid).map_err(|e| {
                agent_core::error::AppError::Workspace(format!("Git find commit error: {}", e))
            })?;

            let hash = oid.to_string();
            let author = commit.author().name().unwrap_or("unknown").to_string();
            let timestamp = chrono::DateTime::from_timestamp(commit.time().seconds(), 0)
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| "unknown".to_string());
            let message = commit.summary().unwrap_or("").to_string();

            commits.push(CommitInfo {
                hash,
                author,
                timestamp,
                message,
            });
        }

        Ok(commits)
    }

    pub fn blame(&self, path: &str) -> Result<Vec<BlameLine>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };

        let repo_path = repo.path().parent().unwrap_or(Path::new("."));
        let full_path = repo_path.join(path);

        let blame = repo.blame_file(&full_path, None).map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Git blame error: {}", e))
        })?;

        let content = std::fs::read_to_string(&full_path).map_err(|e| {
            agent_core::error::AppError::Workspace(format!("Read file error: {}", e))
        })?;

        let mut results = Vec::new();
        for (i, line_content) in content.lines().enumerate() {
            let line_num = i + 1;
            let hunk_count = blame.len();
            let mut found_hunk = None;

            for hunk_idx in 0..hunk_count {
                if let Some(hunk) = blame.get_index(hunk_idx) {
                    let start = hunk.final_start_line();
                    let end = start + hunk.lines_in_hunk();
                    if line_num >= start && line_num < end {
                        found_hunk = Some(hunk);
                        break;
                    }
                }
            }

            if let Some(hunk) = found_hunk {
                let oid = hunk.final_commit_id();
                let hash = oid.to_string();
                let author = hunk
                    .final_signature()
                    .name()
                    .unwrap_or("unknown")
                    .to_string();
                let timestamp =
                    chrono::DateTime::from_timestamp(hunk.final_signature().when().seconds(), 0)
                        .map(|dt| dt.to_rfc3339())
                        .unwrap_or_else(|| "unknown".to_string());

                results.push(BlameLine {
                    line: line_num,
                    content: line_content.to_string(),
                    commit_hash: hash,
                    author,
                    timestamp,
                });
            } else {
                results.push(BlameLine {
                    line: line_num,
                    content: line_content.to_string(),
                    commit_hash: "0000000".to_string(),
                    author: "unknown".to_string(),
                    timestamp: "unknown".to_string(),
                });
            }
        }

        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn init_test_repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();

        let mut config = repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config.set_str("user.email", "test@test.com").unwrap();

        fs::write(dir.path().join("README.md"), "# Test\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("README.md")).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature = git2::Signature::now("test", "test@test.com").unwrap();
        repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            "Initial commit",
            &tree,
            &[],
        )
        .unwrap();

        fs::write(dir.path().join("README.md"), "# Test\nModified content\n").unwrap();

        fs::write(dir.path().join("new.rs"), "fn main() {}\n").unwrap();

        dir
    }

    #[test]
    fn test_open_non_repo() {
        let dir = TempDir::new().unwrap();
        let git = GitIntegration::open(dir.path()).unwrap();
        assert!(!git.is_repo());
    }

    #[test]
    fn test_status() {
        let dir = init_test_repo();
        let git = GitIntegration::open(dir.path()).unwrap();
        assert!(git.is_repo());

        let statuses = git.status().unwrap();
        assert!(
            !statuses.is_empty(),
            "should have at least one changed file"
        );

        let readme = statuses.iter().find(|s| s.path == "README.md");
        assert!(readme.is_some(), "README.md should be in status");
        assert_eq!(readme.unwrap().status, "modified");

        let new_file = statuses.iter().find(|s| s.path == "new.rs");
        assert!(new_file.is_some(), "new.rs should be in status");
    }

    #[test]
    fn test_diff() {
        let dir = init_test_repo();
        let git = GitIntegration::open(dir.path()).unwrap();
        let diff_output = git.diff(None).unwrap();
        assert!(
            diff_output.contains("Modified content"),
            "diff should show changes"
        );
    }

    #[test]
    fn test_log() {
        let dir = init_test_repo();
        let git = GitIntegration::open(dir.path()).unwrap();
        let commits = git.log(5).unwrap();
        assert_eq!(commits.len(), 1, "should have 1 commit");
        assert_eq!(commits[0].message, "Initial commit");
    }

    #[test]
    fn test_non_repo_returns_empty() {
        let dir = TempDir::new().unwrap();
        let git = GitIntegration::open(dir.path()).unwrap();
        assert!(git.status().unwrap().is_empty());
        assert_eq!(git.log(5).unwrap().len(), 0);
        assert!(git.diff(None).unwrap().contains("not a git repository"));
        assert!(git.changes().unwrap().is_empty());
        assert!(git
            .diff_vs_head(None)
            .unwrap()
            .contains("not a git repository"));
    }

    #[test]
    fn test_changes_reports_modified_untracked_and_staged() {
        let dir = init_test_repo();

        let repo = git2::Repository::open(dir.path()).unwrap();
        fs::write(dir.path().join("staged.rs"), "let a = 1;\nlet b = 2;\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("staged.rs")).unwrap();
        index.write().unwrap();

        let git = GitIntegration::open(dir.path()).unwrap();
        let changes = git.changes().unwrap();

        let readme = changes.iter().find(|c| c.path == "README.md").unwrap();
        assert_eq!(readme.status, "modified");
        assert_eq!((readme.additions, readme.deletions), (1, 0));

        let new_file = changes.iter().find(|c| c.path == "new.rs").unwrap();
        assert_eq!(new_file.status, "untracked");
        assert_eq!((new_file.additions, new_file.deletions), (1, 0));

        let staged = changes.iter().find(|c| c.path == "staged.rs").unwrap();
        assert_eq!(staged.status, "added");
        assert!(staged.staged);
        assert_eq!((staged.additions, staged.deletions), (2, 0));
    }

    #[test]
    fn test_diff_vs_head_contains_added_lines() {
        let dir = init_test_repo();
        let git = GitIntegration::open(dir.path()).unwrap();

        let output = git.diff_vs_head(None).unwrap();
        assert!(
            output.contains("+Modified content"),
            "modified line should be added: {output}"
        );
        assert!(
            output.contains("+fn main() {}"),
            "untracked file content should be added: {output}"
        );

        let single = git.diff_vs_head(Some("README.md")).unwrap();
        assert!(single.contains("+Modified content"));
    }

    #[test]
    fn test_diff_vs_head_empty_repo() {
        let dir = TempDir::new().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "test").unwrap();
            config.set_str("user.email", "test@test.com").unwrap();
        }

        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();

        let git = GitIntegration::open(dir.path()).unwrap();
        let output = git.diff_vs_head(None).unwrap();
        assert!(output.contains("+hello"), "empty repo diff: {output}");
        assert!(git.changes().unwrap().iter().any(|c| c.path == "a.txt"));
    }

    fn seed_git_config(dir: &TempDir) {
        let git_dir = dir.path().join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(
            git_dir.join("config"),
            "[user]\n\tname = Test\n\temail = test@test.com\n",
        )
        .unwrap();
    }

    fn init_clean_repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        {
            let mut config = repo.config().unwrap();
            config.set_str("user.name", "Test").unwrap();
            config.set_str("user.email", "test@test.com").unwrap();
        }
        fs::write(dir.path().join("base.txt"), "base\n").unwrap();
        let git = GitIntegration::open(dir.path()).unwrap();
        git.commit_all("initial").unwrap().unwrap();
        dir
    }

    #[test]
    fn test_init_repo_empty_dir_creates_main_and_initial_commit() {
        let dir = TempDir::new().unwrap();
        seed_git_config(&dir);
        let sha = GitIntegration::init_repo(dir.path(), "chore: initial commit").unwrap();
        assert!(!sha.is_empty());

        let git = GitIntegration::open(dir.path()).unwrap();
        assert!(git.is_repo());
        assert_eq!(git.current_branch().unwrap().as_deref(), Some("main"));
        assert_eq!(git.head().unwrap().as_deref(), Some(sha.as_str()));
        assert!(!git.is_dirty().unwrap());
    }

    #[test]
    fn test_init_repo_commits_existing_files_and_is_idempotent() {
        let dir = TempDir::new().unwrap();
        seed_git_config(&dir);
        fs::write(dir.path().join("hello.txt"), "hello\n").unwrap();
        fs::write(dir.path().join("nested.txt"), "nested\n").unwrap();

        let first = GitIntegration::init_repo(dir.path(), "init").unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("hello.txt")).unwrap(),
            "hello\n"
        );
        let git = GitIntegration::open(dir.path()).unwrap();
        assert!(!git.log(5).unwrap().is_empty());
        assert!(!git.is_dirty().unwrap());

        let second = GitIntegration::init_repo(dir.path(), "init-again").unwrap();
        assert_eq!(first, second, "重复初始化应幂等返回当前 HEAD");
    }

    #[test]
    fn test_commit_all_without_configured_identity_uses_fallback() {
        let dir = TempDir::new().unwrap();
        let _repo = git2::Repository::init(dir.path()).unwrap();
        fs::write(dir.path().join("a.txt"), "a\n").unwrap();
        let git = GitIntegration::open(dir.path()).unwrap();
        let sha = git.commit_all("init without identity").unwrap();
        assert!(sha.is_some());
        assert!(!git.is_dirty().unwrap());
        assert_eq!(git.head().unwrap(), sha);
    }

    #[test]
    fn test_dirty_and_commit_all() {
        let dir = init_clean_repo();
        fs::write(dir.path().join("base.txt"), "changed\n").unwrap();
        let git = GitIntegration::open(dir.path()).unwrap();
        assert!(git.is_dirty().unwrap());
        assert!(git.dirty_files().unwrap().iter().any(|p| p == "base.txt"));

        let first = git.commit_all("update base").unwrap();
        assert!(first.is_some());
        assert!(!git.is_dirty().unwrap());
        assert_eq!(git.commit_all("noop").unwrap(), None);
    }

    #[test]
    fn test_worktree_commit_merge_and_cleanup() {
        let main_dir = init_clean_repo();
        let main_git = GitIntegration::open(main_dir.path()).unwrap();
        let base_commit = main_git.head().unwrap().unwrap();
        let wt_dir = TempDir::new().unwrap();
        let wt_path = wt_dir.path().join("wt");
        main_git
            .create_worktree(&wt_path, "ai/test", &base_commit)
            .unwrap();

        let wt_git = GitIntegration::open(&wt_path).unwrap();
        assert_eq!(wt_git.current_branch().unwrap().as_deref(), Some("ai/test"));
        assert_eq!(
            wt_git.head().unwrap().as_deref(),
            Some(base_commit.as_str())
        );
        assert!(main_git
            .list_branches()
            .unwrap()
            .iter()
            .any(|b| b.name == "ai/test" && !b.is_remote));

        fs::write(wt_path.join("feature.txt"), "feature\n").unwrap();
        wt_git.commit_all("add feature").unwrap().unwrap();

        let outcome = main_git.merge_branch("ai/test").unwrap();
        match outcome {
            MergeOutcome::FastForward { merge_commit }
            | MergeOutcome::MergeCommit { merge_commit } => {
                assert!(!merge_commit.is_empty());
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(
            fs::read_to_string(main_dir.path().join("feature.txt"))
                .unwrap()
                .trim(),
            "feature"
        );

        main_git.remove_worktree(&wt_path).unwrap();
        assert!(!wt_path.exists());
        main_git.delete_branch("ai/test").unwrap();
        assert!(!main_git
            .list_branches()
            .unwrap()
            .iter()
            .any(|b| b.name == "ai/test"));
    }

    #[test]
    fn test_merge_conflict_aborts_and_reports_paths() {
        let main_dir = init_clean_repo();
        let main_git = GitIntegration::open(main_dir.path()).unwrap();
        let base_commit = main_git.head().unwrap().unwrap();
        let wt_dir = TempDir::new().unwrap();
        let wt_path = wt_dir.path().join("wt");
        main_git
            .create_worktree(&wt_path, "ai/conflict", &base_commit)
            .unwrap();

        let wt_git = GitIntegration::open(&wt_path).unwrap();
        fs::write(wt_path.join("base.txt"), "branch side\n").unwrap();
        wt_git.commit_all("branch change").unwrap().unwrap();

        fs::write(main_dir.path().join("base.txt"), "main side\n").unwrap();
        main_git.commit_all("main change").unwrap().unwrap();

        let outcome = main_git.merge_branch("ai/conflict").unwrap();
        match outcome {
            MergeOutcome::Conflict { paths } => {
                assert!(paths.iter().any(|p| p == "base.txt"), "paths: {paths:?}");
            }
            other => panic!("expected conflict, got {other:?}"),
        }
        let summary = main_git.status_summary().unwrap();
        assert_eq!(summary.dirty_count, 0, "冲突合并应已 abort 回滚");

        main_git.remove_worktree(&wt_path).unwrap();
        main_git.delete_branch("ai/conflict").unwrap();
    }

    #[test]
    fn test_changed_paths_between() {
        let dir = init_clean_repo();
        let git = GitIntegration::open(dir.path()).unwrap();
        let base = git.head().unwrap().unwrap();
        fs::write(dir.path().join("base.txt"), "changed\n").unwrap();
        fs::write(dir.path().join("added.txt"), "new\n").unwrap();
        let tip = git.commit_all("change").unwrap().unwrap();

        let paths = git.changed_paths_between(&base, &tip).unwrap();
        assert_eq!(paths, vec!["added.txt".to_string(), "base.txt".to_string()]);
    }

    fn run_git_cmd(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {:?} failed: stdout={} stderr={}",
            args,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn init_repo_at(dir: &Path, branch: &str) {
        fs::create_dir_all(dir).unwrap();
        run_git_cmd(dir, &["init", "-b", branch]);
        run_git_cmd(dir, &["config", "user.name", "Test"]);
        run_git_cmd(dir, &["config", "user.email", "test@test.com"]);
        fs::write(dir.join("base.txt"), "base\n").unwrap();
        run_git_cmd(dir, &["add", "-A"]);
        run_git_cmd(dir, &["commit", "-m", "init"]);
    }

    fn repo_with_remote() -> (TempDir, PathBuf, PathBuf, GitIntegration) {
        let base = TempDir::new().unwrap();
        let remote = base.path().join("remote.git");
        fs::create_dir_all(&remote).unwrap();
        run_git_cmd(&remote, &["init", "--bare"]);
        let repo = base.path().join("repo");
        init_repo_at(&repo, "main");
        let remote_str = remote.to_string_lossy().into_owned();
        run_git_cmd(&repo, &["remote", "add", "origin", &remote_str]);
        run_git_cmd(&repo, &["push", "-u", "origin", "main"]);
        run_git_cmd(&repo, &["fetch", "origin"]);
        let git = GitIntegration::open(&repo).unwrap();
        (base, repo, remote, git)
    }

    fn push_remote_commit(base: &Path, remote: &Path, branch: &str, file: &str, content: &str) {
        let other = base.join(format!("other-{branch}"));
        run_git_cmd(
            base,
            &[
                "clone",
                remote.to_string_lossy().as_ref(),
                other.to_string_lossy().as_ref(),
            ],
        );
        run_git_cmd(&other, &["config", "user.name", "Test"]);
        run_git_cmd(&other, &["config", "user.email", "test@test.com"]);
        run_git_cmd(&other, &["checkout", branch]);
        fs::write(other.join(file), content).unwrap();
        run_git_cmd(&other, &["add", "-A"]);
        run_git_cmd(&other, &["commit", "-m", "remote change"]);
        run_git_cmd(&other, &["push", "origin", branch]);
    }

    #[test]
    fn test_validate_anchor_branch_rejects_ai_and_missing() {
        let dir = init_clean_repo();
        let git = GitIntegration::open(dir.path()).unwrap();
        assert_eq!(
            git.validate_anchor_branch("master").unwrap(),
            git.head().unwrap().unwrap()
        );
        let err = git.validate_anchor_branch("ai/foo").unwrap_err();
        assert!(err.to_string().contains("ai/"), "err={err}");
        let err = git.validate_anchor_branch("missing").unwrap_err();
        assert!(err.to_string().contains("does not exist"), "err={err}");
    }

    #[test]
    fn test_list_anchor_branches_filters_and_reports_fast_forward() {
        let (base, repo, remote, git) = repo_with_remote();
        run_git_cmd(&repo, &["checkout", "-b", "feature"]);
        fs::write(repo.join("feature.txt"), "one\n").unwrap();
        run_git_cmd(&repo, &["add", "-A"]);
        run_git_cmd(&repo, &["commit", "-m", "feature one"]);
        run_git_cmd(&repo, &["push", "-u", "origin", "feature"]);
        run_git_cmd(&repo, &["checkout", "main"]);
        run_git_cmd(&repo, &["branch", "ai/hidden"]);
        run_git_cmd(
            &repo,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
            ],
        );
        push_remote_commit(base.path(), &remote, "feature", "feature.txt", "two\n");
        run_git_cmd(&repo, &["fetch", "origin"]);

        let list = git.list_anchor_branches().unwrap();
        assert!(list.local.iter().any(|b| b.name == "main" && b.is_current));
        assert!(list.local.iter().any(|b| b.name == "feature"));
        assert!(!list.local.iter().any(|b| b.name.starts_with("ai/")));

        let feature = list.local.iter().find(|b| b.name == "feature").unwrap();
        assert_eq!(feature.upstream.as_deref(), Some("origin/feature"));
        assert_eq!((feature.ahead, feature.behind), (0, 1));
        assert!(feature.can_fast_forward);

        let main = list.local.iter().find(|b| b.name == "main").unwrap();
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));
        assert_eq!((main.ahead, main.behind), (0, 0));
        assert!(!main.can_fast_forward);

        assert!(list
            .remote
            .iter()
            .any(|r| r.remote == "origin" && r.name == "feature" && r.local_exists));
        assert!(!list.remote.iter().any(|r| r.name == "HEAD"));

        let wt = base.path().join("wt-feature");
        run_git_cmd(
            &repo,
            &["worktree", "add", wt.to_string_lossy().as_ref(), "feature"],
        );
        let list = git.list_anchor_branches().unwrap();
        let feature = list.local.iter().find(|b| b.name == "feature").unwrap();
        assert!(!feature.can_fast_forward);
    }

    #[test]
    fn test_remote_branch_without_local_branch_is_reported() {
        let (base, repo, remote, git) = repo_with_remote();
        let other = base.path().join("other-topic");
        run_git_cmd(
            base.path(),
            &[
                "clone",
                remote.to_string_lossy().as_ref(),
                other.to_string_lossy().as_ref(),
            ],
        );
        run_git_cmd(&other, &["config", "user.name", "Test"]);
        run_git_cmd(&other, &["config", "user.email", "test@test.com"]);
        run_git_cmd(&other, &["checkout", "-b", "topic"]);
        fs::write(other.join("topic.txt"), "topic\n").unwrap();
        run_git_cmd(&other, &["add", "-A"]);
        run_git_cmd(&other, &["commit", "-m", "topic"]);
        run_git_cmd(&other, &["push", "origin", "topic"]);
        run_git_cmd(&repo, &["fetch", "origin"]);

        let list = git.list_anchor_branches().unwrap();
        let topic = list
            .remote
            .iter()
            .find(|r| r.remote == "origin" && r.name == "topic")
            .expect("remote topic");
        assert!(!topic.local_exists);
    }

    #[test]
    fn test_fetch_all_prune_updates_remote_refs_only() {
        let (_base, repo, remote, git) = repo_with_remote();
        run_git_cmd(&repo, &["checkout", "-b", "gone"]);
        fs::write(repo.join("gone.txt"), "gone\n").unwrap();
        run_git_cmd(&repo, &["add", "-A"]);
        run_git_cmd(&repo, &["commit", "-m", "gone"]);
        run_git_cmd(&repo, &["push", "-u", "origin", "gone"]);
        run_git_cmd(&repo, &["checkout", "main"]);
        let main_before = run_git_cmd(&repo, &["rev-parse", "refs/heads/main"]);
        run_git_cmd(&remote, &["branch", "-D", "gone"]);
        git.fetch_all_prune().unwrap();
        assert!(!run_git_cmd(&repo, &["branch", "-r"]).contains("origin/gone"));
        assert_eq!(
            run_git_cmd(&repo, &["rev-parse", "refs/heads/main"]),
            main_before
        );
        assert_eq!(
            run_git_cmd(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "main"
        );
        assert!(run_git_cmd(&repo, &["branch", "--list", "gone"]).contains("gone"));
    }

    #[test]
    fn test_fetch_all_prune_reports_failure() {
        let (_base, repo, _remote, git) = repo_with_remote();
        run_git_cmd(
            &repo,
            &[
                "remote",
                "set-url",
                "origin",
                "file:///definitely/missing/repo.git",
            ],
        );
        let err = git.fetch_all_prune().unwrap_err();
        assert!(err.to_string().contains("fetch"), "err={err}");
    }

    #[test]
    fn test_create_branch_from_remote_creates_tracking_branch_without_switch() {
        let (base, repo, remote, git) = repo_with_remote();
        let other = base.path().join("other-topic");
        run_git_cmd(
            base.path(),
            &[
                "clone",
                remote.to_string_lossy().as_ref(),
                other.to_string_lossy().as_ref(),
            ],
        );
        run_git_cmd(&other, &["config", "user.name", "Test"]);
        run_git_cmd(&other, &["config", "user.email", "test@test.com"]);
        run_git_cmd(&other, &["checkout", "-b", "topic"]);
        fs::write(other.join("topic.txt"), "topic\n").unwrap();
        run_git_cmd(&other, &["add", "-A"]);
        run_git_cmd(&other, &["commit", "-m", "topic"]);
        run_git_cmd(&other, &["push", "origin", "topic"]);
        run_git_cmd(&repo, &["fetch", "origin"]);

        git.create_branch_from_remote("origin", "topic").unwrap();
        assert_eq!(git.current_branch().unwrap().as_deref(), Some("main"));
        assert_eq!(
            run_git_cmd(&repo, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]),
            "origin/topic"
        );
        let err = git
            .create_branch_from_remote("origin", "topic")
            .unwrap_err();
        assert!(err.to_string().contains("already exists"), "err={err}");
    }

    #[test]
    fn test_fast_forward_branch_rejects_ineligible_and_updates_eligible() {
        let (base, repo, remote, git) = repo_with_remote();
        run_git_cmd(&repo, &["checkout", "-b", "feature"]);
        fs::write(repo.join("feature.txt"), "one\n").unwrap();
        run_git_cmd(&repo, &["add", "-A"]);
        run_git_cmd(&repo, &["commit", "-m", "feature one"]);
        run_git_cmd(&repo, &["push", "-u", "origin", "feature"]);
        let old_feature = run_git_cmd(&repo, &["rev-parse", "refs/heads/feature"]);
        run_git_cmd(&repo, &["branch", "busy", &old_feature]);
        run_git_cmd(&repo, &["push", "-u", "origin", "busy"]);
        run_git_cmd(&repo, &["checkout", "main"]);
        push_remote_commit(base.path(), &remote, "feature", "feature.txt", "two\n");
        push_remote_commit(base.path(), &remote, "busy", "busy.txt", "remote\n");
        run_git_cmd(&repo, &["fetch", "origin"]);
        let remote_feature = run_git_cmd(&repo, &["rev-parse", "refs/remotes/origin/feature"]);

        let err = git.fast_forward_branch("main").unwrap_err();
        assert!(err.to_string().contains("not behind"), "err={err}");

        run_git_cmd(&repo, &["branch", "local-only"]);
        let err = git.fast_forward_branch("local-only").unwrap_err();
        assert!(err.to_string().contains("no upstream"), "err={err}");

        let wt = base.path().join("wt-busy");
        run_git_cmd(
            &repo,
            &["worktree", "add", wt.to_string_lossy().as_ref(), "busy"],
        );
        let err = git.fast_forward_branch("busy").unwrap_err();
        assert!(err.to_string().contains("checked out"), "err={err}");

        let new_head = git.fast_forward_branch("feature").unwrap();
        assert_eq!(new_head, remote_feature);
        assert_eq!(
            run_git_cmd(&repo, &["rev-parse", "refs/heads/feature"]),
            remote_feature
        );
        assert_eq!(
            run_git_cmd(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "main"
        );

        run_git_cmd(&repo, &["checkout", "-b", "ahead"]);
        fs::write(repo.join("ahead.txt"), "local\n").unwrap();
        run_git_cmd(&repo, &["add", "-A"]);
        run_git_cmd(&repo, &["commit", "-m", "local ahead"]);
        run_git_cmd(&repo, &["push", "-u", "origin", "ahead"]);
        fs::write(repo.join("ahead.txt"), "local more\n").unwrap();
        run_git_cmd(&repo, &["add", "-A"]);
        run_git_cmd(&repo, &["commit", "-m", "local ahead 2"]);
        run_git_cmd(&repo, &["checkout", "main"]);
        let err = git.fast_forward_branch("ahead").unwrap_err();
        assert!(err.to_string().contains("ahead"), "err={err}");
    }
}
