use agent_core::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 工作区中单个文件的 git 状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileStatus {
    pub path: String,
    /// 取值："modified"、"added"、"deleted"、"renamed"、"untracked"、"typechange"
    pub status: String,
    /// 是否存在已暂存的改动
    pub staged: bool,
}

/// 相对 HEAD 的一个改动文件。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileChange {
    pub path: String,
    /// 取值："added"、"modified"、"deleted"、"renamed"、"untracked"、"typechange"
    pub status: String,
    /// 是否存在已暂存的改动
    pub staged: bool,
    pub additions: u32,
    pub deletions: u32,
}

/// 一条提交记录。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitInfo {
    pub hash: String,
    pub author: String,
    pub timestamp: String,
    pub message: String,
}

/// blame 结果中的一行。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlameLine {
    pub line: usize,
    pub content: String,
    pub commit_hash: String,
    pub author: String,
    pub timestamp: String,
}

/// 工作区 Git 概览状态。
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

/// 分支列表中的一项。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchInfo {
    pub name: String,
    pub is_current: bool,
    pub is_remote: bool,
}

/// 合并操作的结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MergeOutcome {
    MergeCommit { merge_commit: String },
    FastForward { merge_commit: String },
    UpToDate { head: String },
    Conflict { paths: Vec<String> },
}

/// `git` 命令行调用的输出。
#[derive(Debug, Clone)]
pub struct GitCommandOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// 基于 git2 与系统 `git` CLI 的工作区 git 集成。
///
/// 打开路径不在仓库内时不报错，而是退化为「非仓库」状态，所有查询返回空
/// 结果，使调用方无需区分两种情况。
pub struct GitIntegration {
    repo: Option<git2::Repository>,
    /// 命令行 git 的工作目录（仓库根）；非仓库为 `None`。
    root: Option<PathBuf>,
}

impl GitIntegration {
    /// 打开路径所属的仓库；找不到仓库时返回一个空的集成实例。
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

    /// 当前分支名；非仓库或游离 HEAD 返回 `None`。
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
                // 尚无提交（unborn）：从头引用的符号目标解析分支名。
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

    /// 当前 HEAD 提交 sha；无提交或非仓库返回 `None`。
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

    /// 汇总工作区状态：分支、HEAD、脏文件数、远端与 ahead/behind。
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

    /// 列出全部本地与远端分支，并标记当前分支。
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

    /// 工作区是否存在未提交改动（含未跟踪文件）。
    pub fn is_dirty(&self) -> Result<bool> {
        Ok(!self.status()?.is_empty())
    }

    /// 返回有改动的文件路径列表。
    pub fn dirty_files(&self) -> Result<Vec<String>> {
        Ok(self.status()?.into_iter().map(|item| item.path).collect())
    }

    /// 暂存并提交工作区全部改动；与 HEAD 无变化时返回 `Ok(None)`。
    pub fn commit_all(&self, message: &str) -> Result<Option<String>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Err(AppError::Workspace("not a git repository".to_string())),
        };
        Self::commit_all_in_repo(repo, message)
    }

    /// 在指定仓库上执行 `commit_all` 的逻辑。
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
            // 与 HEAD 树一致时不做空提交。
            if parent.tree_id() == tree_id {
                return Ok(None);
            }
        }

        let tree = repo
            .find_tree(tree_id)
            .map_err(|e| AppError::Workspace(format!("Git find tree error: {e}")))?;
        Self::ensure_identity(repo)?;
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

    /// 仓库未配置 `user.name`/`user.email` 时写入本地兜底身份，避免初始化或提交失败。
    fn ensure_identity(repo: &git2::Repository) -> Result<()> {
        if repo.signature().is_ok() {
            return Ok(());
        }
        let mut config = repo
            .config()
            .map_err(|e| AppError::Workspace(format!("Git config error: {e}")))?;
        config
            .set_str("user.name", "Agent")
            .map_err(|e| AppError::Workspace(format!("Git config error: {e}")))?;
        config
            .set_str("user.email", "agent@local")
            .map_err(|e| AppError::Workspace(format!("Git config error: {e}")))?;
        log::warn!("git identity not configured; applied fallback identity (Agent <agent@local>)");
        Ok(())
    }

    /// 在 `root` 初始化仓库（初始分支 `main`）并提交全部现有文件。
    ///
    /// 已初始化的仓库幂等返回当前 HEAD 提交；空目录会创建空树初始提交。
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

    /// 调用系统 `git` CLI；参数始终以数组传入，不拼接 shell 字符串。
    fn run_git(&self, args: &[&str]) -> Result<GitCommandOutput> {
        let root = self
            .root
            .as_ref()
            .ok_or_else(|| AppError::Workspace("not a git repository".to_string()))?;
        let output = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .map_err(|e| AppError::Workspace(format!("run git failed: {e}")))?;
        Ok(GitCommandOutput {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        })
    }

    /// 从 `base_commit` 创建新分支并检出到独立 worktree。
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

    /// 移除 worktree 并清理残留元数据；目录不存在视为成功。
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

    /// 强制删除分支；分支不存在视为成功。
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

    /// 把 `branch` 合并进当前分支；冲突时回滚并返回冲突路径。
    pub fn merge_branch(&self, branch: &str) -> Result<MergeOutcome> {
        if let Some(repo) = &self.repo {
            Self::ensure_identity(repo)?;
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

    /// 创建分支。
    pub fn create_branch(&self, name: &str) -> Result<()> {
        let out = self.run_git(&["branch", name])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(())
    }

    /// 切换到指定分支。
    pub fn switch_branch(&self, name: &str) -> Result<()> {
        let out = self.run_git(&["checkout", name])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(())
    }

    /// 仅快进拉取远端更新。
    pub fn pull(&self) -> Result<String> {
        let out = self.run_git(&["pull", "--ff-only"])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(out.stdout)
    }

    /// 推送当前分支到远端；只应由用户显式点击触发。
    pub fn push(&self) -> Result<String> {
        let out = self.run_git(&["push"])?;
        if !out.success {
            return Err(AppError::Workspace(out.stderr.trim().to_string()));
        }
        Ok(out.stdout)
    }

    /// 返回 `from` 到 `to` 之间改动过的路径（去重排序）。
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

    /// 打开的路径是否位于 git 仓库内。
    pub fn is_repo(&self) -> bool {
        self.repo.is_some()
    }

    /// 列出工作区中所有有状态变化的文件。
    ///
    /// 同时包含暂存区与工作区改动；状态优先级为新增、修改、删除、重命名、
    /// 类型变化，其他状态（如忽略）跳过。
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

    /// 输出工作区相对暂存区的 diff，可按路径过滤。
    ///
    /// 返回带 `+` / `-` / 空格前缀的补丁文本；非仓库返回占位字符串。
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
                // 丢弃原有的 +/-/空格 前缀，改用我们自己加的前缀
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

    /// 列出相对 HEAD（无 HEAD 时相对索引）有改动的文件及增删行数。
    ///
    /// 状态和暂存标记沿用 `status()` 的结果；仅 `WT_NEW` 的未跟踪文件
    /// 记为 `untracked`。
    pub fn changes(&self) -> Result<Vec<GitFileChange>> {
        let repo = match &self.repo {
            Some(r) => r,
            None => return Ok(Vec::new()),
        };

        let stats = self.head_stats()?;
        let mut results = Vec::new();
        for entry in self.status()? {
            // 未跟踪判断需要原始状态位，`status()` 已把 WT_NEW 归入 added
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

    /// 以 HEAD tree 为基准输出工作区 diff，可按路径过滤。
    ///
    /// 覆盖已暂存与未暂存改动，未跟踪文件按整文件新增输出；空仓库退化为
    /// 「索引 vs 工作区」。前缀约定与 `diff()` 一致。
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
        // HEAD → 索引：已暂存改动
        if let Some(tree) = &head_tree {
            let diff = repo
                .diff_tree_to_index(Some(tree), None, Some(&mut opts))
                .map_err(|e| {
                    agent_core::error::AppError::Workspace(format!("Git diff error: {}", e))
                })?;
            Self::append_patch(&diff, &mut result)?;
        }
        // 索引 → 工作区：未暂存改动与未跟踪文件
        let diff = repo
            .diff_index_to_workdir(None, Some(&mut opts))
            .map_err(|e| {
                agent_core::error::AppError::Workspace(format!("Git diff error: {}", e))
            })?;
        Self::append_patch(&diff, &mut result)?;

        Ok(result)
    }

    /// 按既有前缀约定把补丁追加到输出。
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

    /// 统计每个路径相对 HEAD 的增删行数；返回 (路径, 新增, 删除)。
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

    /// 逐行累计 +/- 行数。
    fn accumulate_stats(diff: &git2::Diff, stats: &mut Vec<(String, u32, u32)>) -> Result<()> {
        diff.print(git2::DiffFormat::Patch, |delta, _hunk, line| {
            let path = delta
                .new_file()
                .path()
                .or_else(|| delta.old_file().path())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            // 行回调中按需创建条目，避免多处借用
            if !stats.iter().any(|(p, _, _)| *p == path) {
                stats.push((path.clone(), 0, 0));
            }
            let content = std::str::from_utf8(line.content()).unwrap_or("");
            // 跳过 "+++ b/x" / "--- a/x" 文件头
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

    /// 按时间倒序返回最近 `n` 条提交。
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

    /// 对指定文件做逐行 blame。
    ///
    /// 未被任何提交覆盖的行（例如未跟踪内容）以全零 hash 与 `unknown`
    /// 作者占位。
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

            // 找到该行所属的 hunk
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

        // 配置测试用户
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config.set_str("user.email", "test@test.com").unwrap();

        // 创建初始提交
        fs::write(dir.path().join("README.md"), "# Test\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("README.md")).unwrap();
        index.write().unwrap(); // 把索引写回 .git/index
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

        // 修改一个文件
        fs::write(dir.path().join("README.md"), "# Test\nModified content\n").unwrap();

        // 新增一个未跟踪文件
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

        // README.md 应为 modified
        let readme = statuses.iter().find(|s| s.path == "README.md");
        assert!(readme.is_some(), "README.md should be in status");
        assert_eq!(readme.unwrap().status, "modified");

        // new.rs 应为未跟踪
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

        // 追加一个已暂存的新文件
        let repo = git2::Repository::open(dir.path()).unwrap();
        fs::write(dir.path().join("staged.rs"), "let a = 1;\nlet b = 2;\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("staged.rs")).unwrap();
        index.write().unwrap();

        let git = GitIntegration::open(dir.path()).unwrap();
        let changes = git.changes().unwrap();

        // 已修改：README.md 新增 1 行
        let readme = changes.iter().find(|c| c.path == "README.md").unwrap();
        assert_eq!(readme.status, "modified");
        assert_eq!((readme.additions, readme.deletions), (1, 0));

        // 未跟踪：new.rs 整文件计为新增
        let new_file = changes.iter().find(|c| c.path == "new.rs").unwrap();
        assert_eq!(new_file.status, "untracked");
        assert_eq!((new_file.additions, new_file.deletions), (1, 0));

        // 已暂存：staged.rs 两行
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
        // 未跟踪文件按整文件新增输出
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
        // 无 HEAD 不应报错，未跟踪文件仍可见
        let output = git.diff_vs_head(None).unwrap();
        assert!(output.contains("+hello"), "empty repo diff: {output}");
        assert!(git.changes().unwrap().iter().any(|c| c.path == "a.txt"));
    }

    /// 预写入 .git/config 提供测试身份，让 init_repo 的自建仓库可直接提交。
    fn seed_git_config(dir: &TempDir) {
        let git_dir = dir.path().join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(
            git_dir.join("config"),
            "[user]\n\tname = Test\n\temail = test@test.com\n",
        )
        .unwrap();
    }

    /// 创建带一次干净初始提交的仓库夹具。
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
        // 本地未配置 user.name/user.email 时也应能提交（使用仓库本地兜底身份）。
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

        // 分支侧修改并提交
        let wt_git = GitIntegration::open(&wt_path).unwrap();
        fs::write(wt_path.join("base.txt"), "branch side\n").unwrap();
        wt_git.commit_all("branch change").unwrap().unwrap();

        // 主工作区修改同一文件并提交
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
}
