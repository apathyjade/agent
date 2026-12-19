//! 会话生命周期：归档、删除、风险预检与 git 清理。

use super::*;

/// 归档会话的结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ArchiveOutcome {
    Merged {
        target_branch: String,
        base_commit: String,
        merge_commit: String,
        changed_paths: Vec<String>,
    },
    FastForwarded {
        target_branch: String,
        base_commit: String,
        merge_commit: String,
        changed_paths: Vec<String>,
    },
    NothingToMerge {
        target_branch: String,
    },
    Conflict {
        paths: Vec<String>,
        message: String,
    },
    Legacy {
        archived: bool,
    },
}

/// `branch_merged` 事件负载。
#[derive(Serialize)]
pub(crate) struct BranchMergedPayload<'a> {
    target_branch: &'a str,
    source_branch: &'a str,
    base_commit: &'a str,
    merge_commit: &'a str,
    changed_paths: &'a [String],
}

/// 归档 Git 阶段的结果（同步阶段内创建并释放 git 句柄，不跨 await 持有）。
pub(crate) enum ArchiveGitStep {
    Conflict {
        paths: Vec<String>,
    },
    NothingToMerge,
    Merged {
        merge_commit: String,
        changed_paths: Vec<String>,
        fast_forward: bool,
    },
}

/// 同步执行归档的 Git 阶段：提交 worktree 改动、预检主工作区、合并会话分支。
///
/// `GitIntegration` 持有非 `Send` 的 `git2::Repository`，必须在本函数内创建并
/// 释放，不能跨 `.await` 持有。
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_archive_git(
    project_root: &std::path::Path,
    worktree_path: &std::path::Path,
    branch: &str,
    base_branch: &str,
    base_commit: &str,
    title: &str,
    id: &str,
    commit_message: Option<String>,
) -> Result<ArchiveGitStep> {
    let main_git = GitIntegration::open(project_root)?;
    let worktree_git = GitIntegration::open(worktree_path)?;

    // 1) 自动提交 worktree 未提交改动。
    if worktree_path.is_dir() && worktree_git.is_dirty()? {
        let message = commit_message
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| format!("session: {title} ({id})"));
        worktree_git.commit_all(&message)?;
    }

    // 2) 预检主工作区：必须在基线分支且干净（不自动 switch / stash）。
    let current = main_git.current_branch()?;
    if current.as_deref() != Some(base_branch) {
        return Err(AppError::Workspace(format!(
            "main workspace is not on base branch '{base_branch}'; switch back before archiving"
        )));
    }
    if main_git.is_dirty()? {
        return Err(AppError::Workspace(
            "main workspace has uncommitted changes; commit or stash them manually before archiving"
                .to_string(),
        ));
    }

    // 3) 判断会话分支是否确有新提交。
    let worktree_head = worktree_git
        .head()?
        .unwrap_or_else(|| base_commit.to_string());
    let worktree_changes = if worktree_git.is_repo() {
        worktree_git
            .changed_paths_between(base_commit, &worktree_head)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let main_head = main_git.head()?;
    if worktree_changes.is_empty()
        && worktree_head == base_commit
        && main_head.as_deref() == Some(base_commit)
    {
        return Ok(ArchiveGitStep::NothingToMerge);
    }

    // 4) 合并会话分支回基线分支。
    match main_git.merge_branch(branch)? {
        MergeOutcome::Conflict { paths } => Ok(ArchiveGitStep::Conflict { paths }),
        MergeOutcome::UpToDate { head } => {
            let changed_paths = main_git
                .changed_paths_between(base_commit, &head)
                .unwrap_or_default();
            if changed_paths.is_empty() {
                Ok(ArchiveGitStep::NothingToMerge)
            } else {
                Ok(ArchiveGitStep::Merged {
                    merge_commit: head,
                    changed_paths,
                    fast_forward: false,
                })
            }
        }
        MergeOutcome::MergeCommit { merge_commit } => {
            let changed_paths = main_git.changed_paths_between(base_commit, &merge_commit)?;
            Ok(ArchiveGitStep::Merged {
                merge_commit,
                changed_paths,
                fast_forward: false,
            })
        }
        MergeOutcome::FastForward { merge_commit } => {
            let changed_paths = main_git.changed_paths_between(base_commit, &merge_commit)?;
            Ok(ArchiveGitStep::Merged {
                merge_commit,
                changed_paths,
                fast_forward: true,
            })
        }
    }
}

/// 归档成功后清理 worktree 与分支（同步阶段，同样不跨 await）。
pub(crate) fn cleanup_archive_git(
    project_root: &std::path::Path,
    worktree_path: &std::path::Path,
    branch: &str,
) -> Result<()> {
    let main_git = GitIntegration::open(project_root)?;
    if let Err(error) = main_git.remove_worktree(worktree_path) {
        log::warn!(
            "failed to remove worktree '{}': {}",
            worktree_path.display(),
            error
        );
    }
    main_git.delete_branch(branch)
}

/// 在阻塞线程池清理归档后的 worktree 与分支。
pub(crate) async fn cleanup_archive_git_blocking(
    project_root: std::path::PathBuf,
    worktree_path: std::path::PathBuf,
    branch: String,
) -> Result<()> {
    crate::blocking::run_blocking(move || {
        cleanup_archive_git(&project_root, &worktree_path, &branch)
    })
    .await
}

/// 发出 `branch_merged` 事件并通知概况服务记录变更信号。
pub(crate) fn record_branch_merged(
    state: &AppState,
    project_root: &std::path::Path,
    target_branch: &str,
    source_branch: &str,
    base_commit: &str,
    merge_commit: &str,
    changed_paths: &[String],
) {
    let payload = BranchMergedPayload {
        target_branch,
        source_branch,
        base_commit,
        merge_commit,
        changed_paths,
    };
    agent_core::events::emit_serde(
        state.events.as_ref(),
        agent_protocol::events::BRANCH_MERGED,
        None,
        None,
        &payload,
    );
    let short_sha: String = merge_commit.chars().take(7).collect();
    let raw_signal = format!(
        "merged {} into {} ({}): {}",
        source_branch,
        target_branch,
        short_sha,
        changed_paths.join(", ")
    );
    let signal = agent_core::util::truncate_chars(&raw_signal, 500).to_string();
    if let Err(error) =
        state
            .overview
            .on_branch_merged(project_root, target_branch, source_branch, Some(signal))
    {
        log::warn!("failed to record branch merge in overview: {error}");
    }
}

/// 归档会话：把会话 worktree 的改动合并回基线分支，成功后清理并标记归档。
///
/// 主工作区不在基线分支或有未提交改动时拒绝；合并冲突时回滚主工作区并保留
/// 会话分支与 worktree，返回 [`ArchiveOutcome::Conflict`]。旧会话（无 worktree）
/// 只标记归档。
pub async fn archive_session(
    state: &AppState,
    id: String,
    commit_message: Option<String>,
) -> Result<ArchiveOutcome> {
    if let Some(active) = state.turn_logs.turn_for_session(&id) {
        return Err(AppError::Busy(format!(
            "session has an active turn ({active}); finish or cancel it before archiving"
        )));
    }
    let session = crate::blocking::run_db(&state.db, {
        let lookup_id = id.clone();
        move |db| {
            db.get_session(&lookup_id)?
                .ok_or_else(|| AppError::NotFound(format!("Session not found: {lookup_id}")))
        }
    })
    .await?;
    if session.archived {
        return Err(AppError::InvalidInput(
            "session already archived".to_string(),
        ));
    }

    let (Some(worktree_string), Some(branch)) =
        (session.worktree_path.clone(), session.branch.clone())
    else {
        crate::blocking::run_db(&state.db, {
            let id = id.clone();
            move |db| db.set_session_archived(&id, true)
        })
        .await?;
        return Ok(ArchiveOutcome::Legacy { archived: true });
    };
    let base_branch = session
        .base_branch
        .clone()
        .ok_or_else(|| AppError::Workspace("cannot resolve base branch".to_string()))?;
    let base_commit = session
        .base_commit
        .clone()
        .ok_or_else(|| AppError::Workspace("cannot resolve base commit".to_string()))?;
    let project_id = session
        .project_id
        .clone()
        .ok_or_else(|| AppError::Workspace("session has no project".to_string()))?;
    let project_root = crate::blocking::run_db(&state.db, {
        let project_id = project_id.clone();
        move |db| {
            db.get_project(&project_id)?
                .map(|project| std::path::PathBuf::from(&project.path))
                .ok_or_else(|| AppError::NotFound(format!("Project not found: {project_id}")))
        }
    })
    .await?;

    let worktree_path = std::path::PathBuf::from(&worktree_string);

    let step = {
        let project_root = project_root.clone();
        let worktree_path = worktree_path.clone();
        let branch = branch.clone();
        let base_branch = base_branch.clone();
        let base_commit = base_commit.clone();
        let title = session.title.clone();
        let session_id = session.id.clone();
        crate::blocking::run_blocking(move || {
            prepare_archive_git(
                &project_root,
                &worktree_path,
                &branch,
                &base_branch,
                &base_commit,
                &title,
                &session_id,
                commit_message,
            )
        })
        .await?
    };

    match step {
        ArchiveGitStep::Conflict { paths } => Ok(ArchiveOutcome::Conflict {
            paths,
            message: "合并冲突，已回滚主工作区；会话分支与 worktree 保留，请手动解决后重试"
                .to_string(),
        }),
        ArchiveGitStep::NothingToMerge => {
            cleanup_archive_git_blocking(
                project_root.clone(),
                worktree_path.clone(),
                branch.clone(),
            )
            .await?;
            crate::blocking::run_db(&state.db, {
                let id = id.clone();
                move |db| db.set_session_archived(&id, true)
            })
            .await?;
            Ok(ArchiveOutcome::NothingToMerge {
                target_branch: base_branch,
            })
        }
        ArchiveGitStep::Merged {
            merge_commit,
            changed_paths,
            fast_forward,
        } => {
            record_branch_merged(
                state,
                &project_root,
                &base_branch,
                &branch,
                &base_commit,
                &merge_commit,
                &changed_paths,
            );
            cleanup_archive_git_blocking(
                project_root.clone(),
                worktree_path.clone(),
                branch.clone(),
            )
            .await?;
            crate::blocking::run_db(&state.db, {
                let id = id.clone();
                move |db| db.set_session_archived(&id, true)
            })
            .await?;
            if fast_forward {
                Ok(ArchiveOutcome::FastForwarded {
                    target_branch: base_branch,
                    base_commit,
                    merge_commit,
                    changed_paths,
                })
            } else {
                Ok(ArchiveOutcome::Merged {
                    target_branch: base_branch,
                    base_commit,
                    merge_commit,
                    changed_paths,
                })
            }
        }
    }
}


/// 只列出已归档会话，供归档视图使用；不含子代理子会话。
pub async fn list_archived_sessions(state: &AppState) -> Result<Vec<DbSession>> {
    let db = state.db.lock().await;
    let all = db.list_sessions()?;
    Ok(all
        .into_iter()
        .filter(|s| s.archived && !is_subagent(s))
        .collect())
}

/// 按 id 读取单个会话；不存在时返回 `Ok(None)`（而不是错误），
/// 便于前端在会话被删除后做幂等处理。
pub async fn get_session(state: &AppState, id: String) -> Result<Option<DbSession>> {
    let db = state.db.lock().await;
    db.get_session(&id)
}

/// 删除 / 放弃会话前需要确认的风险信息。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionDeleteRisk {
    pub dirty_files: Vec<String>,
    pub unmerged_commits: usize,
    pub has_worktree: bool,
}

/// 读取删除会话前需要确认的风险：worktree 未提交改动与未合并提交数。
pub async fn session_delete_risk(state: &AppState, id: &str) -> Result<SessionDeleteRisk> {
    let session = crate::blocking::run_db(&state.db, {
        let lookup_id = id.to_string();
        move |db| {
            db.get_session(&lookup_id)?
                .ok_or_else(|| AppError::NotFound(format!("Session not found: {lookup_id}")))
        }
    })
    .await?;
    let (dirty_files, unmerged_commits, has_worktree) = crate::blocking::run_blocking(move || {
        crate::project::session_worktree_parts(&session)
    })
    .await?;
    Ok(SessionDeleteRisk {
        dirty_files,
        unmerged_commits,
        has_worktree,
    })
}

/// 永久删除会话及其消息；存在未提交改动或未合并提交时需要 `force`。
///
/// 删除前清理会话 worktree（失败时退回直接删目录）与分支。
pub async fn delete_session(state: &AppState, id: String, force: bool) -> Result<()> {
    if let Some(active) = state.turn_logs.turn_for_session(&id) {
        return Err(AppError::Busy(format!(
            "session has an active turn ({active}); finish or cancel it before deleting"
        )));
    }
    let session = crate::blocking::run_db(&state.db, {
        let lookup_id = id.clone();
        move |db| db.get_session(&lookup_id)
    })
    .await?;
    let Some(session) = session else {
        return Ok(());
    };

    let risk_session = session.clone();
    let (dirty_files, unmerged_commits, _) = crate::blocking::run_blocking(move || {
        crate::project::session_worktree_parts(&risk_session)
    })
    .await?;
    if (!dirty_files.is_empty() || unmerged_commits > 0) && !force {
        return Err(AppError::InvalidInput(
            "session has uncommitted changes or unmerged commits; confirmation required"
                .to_string(),
        ));
    }

    if let (Some(worktree), Some(branch), Some(project_id)) = (
        session.worktree_path.clone(),
        session.branch.clone(),
        session.project_id.clone(),
    ) {
        let project_root = crate::blocking::run_db(&state.db, {
            let project_id = project_id.clone();
            move |db| {
                Ok(db
                    .get_project(&project_id)?
                    .map(|project| std::path::PathBuf::from(&project.path)))
            }
        })
        .await?;
        if let Some(project_root) = project_root {
            crate::blocking::run_blocking(move || -> Result<()> {
                let git = GitIntegration::open(&project_root)?;
                let path = std::path::PathBuf::from(worktree);
                if path.exists() {
                    if let Err(error) = git.remove_worktree(&path) {
                        log::warn!(
                            "failed to remove worktree '{}': {}; falling back to directory removal",
                            path.display(),
                            error
                        );
                        if let Err(fs_error) = std::fs::remove_dir_all(&path) {
                            log::warn!(
                                "failed to remove worktree directory '{}': {}",
                                path.display(),
                                fs_error
                            );
                        }
                    }
                }
                git.delete_branch(&branch)
            })
            .await?;
        }
    }

    crate::blocking::run_db(&state.db, move |db| db.delete_session(&id)).await
}

