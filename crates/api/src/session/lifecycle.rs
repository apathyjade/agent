use super::*;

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

#[derive(Serialize)]
pub(crate) struct BranchMergedPayload<'a> {
    target_branch: &'a str,
    source_branch: &'a str,
    base_commit: &'a str,
    merge_commit: &'a str,
    changed_paths: &'a [String],
}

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

fn merge_into_branch(
    git: &GitIntegration,
    branch: &str,
    base_commit: &str,
) -> Result<ArchiveGitStep> {
    match git.merge_branch(branch)? {
        MergeOutcome::Conflict { paths } => Ok(ArchiveGitStep::Conflict { paths }),
        MergeOutcome::UpToDate { head } => {
            let changed_paths = git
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
            let changed_paths = git.changed_paths_between(base_commit, &merge_commit)?;
            Ok(ArchiveGitStep::Merged {
                merge_commit,
                changed_paths,
                fast_forward: false,
            })
        }
        MergeOutcome::FastForward { merge_commit } => {
            let changed_paths = git.changed_paths_between(base_commit, &merge_commit)?;
            Ok(ArchiveGitStep::Merged {
                merge_commit,
                changed_paths,
                fast_forward: true,
            })
        }
    }
}

fn cleanup_temp_worktree(main_git: &GitIntegration, path: &std::path::Path) -> Result<()> {
    let mut result = main_git.remove_worktree(path);
    if path.exists() {
        let _ = std::fs::remove_dir_all(path);
        result = main_git.remove_worktree(path);
    }
    result
}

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
    temp_root: &std::path::Path,
) -> Result<ArchiveGitStep> {
    let main_git = GitIntegration::open(project_root)?;
    let worktree_git = GitIntegration::open(worktree_path)?;

    if worktree_path.is_dir() && worktree_git.is_dirty()? {
        let message = commit_message
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| format!("session: {title} ({id})"));
        worktree_git.commit_all(&message)?;
    }

    main_git.validate_anchor_branch(base_branch)?;

    let current = main_git.current_branch()?;
    let on_current_branch = current.as_deref() == Some(base_branch);
    if on_current_branch && main_git.is_dirty()? {
        return Err(AppError::Workspace(
            "main workspace has uncommitted changes; commit or stash them manually before archiving"
                .to_string(),
        ));
    }
    if !on_current_branch && main_git.is_branch_checked_out(base_branch)? {
        return Err(AppError::Workspace(format!(
            "anchor branch '{base_branch}' is checked out in another worktree; switch away from it or remove that worktree before archiving"
        )));
    }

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
    if worktree_changes.is_empty() && worktree_head == base_commit {
        return Ok(ArchiveGitStep::NothingToMerge);
    }

    if on_current_branch {
        return merge_into_branch(&main_git, branch, base_commit);
    }

    let temp_path = temp_root.join(format!("archive-{id}"));
    if temp_path.exists() {
        let _ = cleanup_temp_worktree(&main_git, &temp_path);
    }
    if let Err(error) = main_git.attach_worktree(&temp_path, base_branch) {
        let _ = cleanup_temp_worktree(&main_git, &temp_path);
        return Err(error);
    }
    let outcome = GitIntegration::open(&temp_path)
        .and_then(|temp_git| merge_into_branch(&temp_git, branch, base_commit));
    let cleanup = cleanup_temp_worktree(&main_git, &temp_path);
    match outcome {
        Ok(step) => {
            cleanup?;
            Ok(step)
        }
        Err(error) => {
            if let Err(cleanup_error) = cleanup {
                log::warn!("failed to cleanup archive temp worktree: {cleanup_error}");
            }
            Err(error)
        }
    }
}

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

    let owned_binding = crate::blocking::run_db(&state.db, {
        let lookup_id = id.clone();
        move |db| db.load_owned_git_binding(&lookup_id)
    })
    .await?;
    let Some(binding) = owned_binding else {
        crate::blocking::run_db(&state.db, {
            let id = id.clone();
            move |db| db.set_session_archived(&id, true)
        })
        .await?;
        return Ok(ArchiveOutcome::Legacy { archived: true });
    };
    let worktree_string = binding.worktree_path;
    let branch = binding.branch;
    let base_branch = binding.base_branch;
    let base_commit = binding.base_commit;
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
        let temp_root = state.paths.data_dir.join("archive-worktrees");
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
                &temp_root,
            )
        })
        .await?
    };

    match step {
        ArchiveGitStep::Conflict { paths } => Ok(ArchiveOutcome::Conflict {
            paths,
            message: format!(
                "合并冲突（目标分支 '{base_branch}'），已回滚该分支；会话分支与 worktree 保留，请手动解决后重试"
            ),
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

pub async fn list_archived_sessions(state: &AppState) -> Result<Vec<SessionSummary>> {
    let db = state.db.lock().await;
    let all = db.list_sessions()?;
    Ok(all
        .iter()
        .filter(|s| s.archived && !is_subagent(s))
        .map(SessionSummary::from)
        .collect())
}

pub async fn unarchive_session(state: &AppState, id: String) -> Result<()> {
    let session = crate::blocking::run_db(&state.db, {
        let lookup_id = id.clone();
        move |db| {
            db.get_session(&lookup_id)?
                .ok_or_else(|| AppError::NotFound(format!("Session not found: {lookup_id}")))
        }
    })
    .await?;
    if !session.archived {
        return Err(AppError::InvalidInput(
            "session is not archived".to_string(),
        ));
    }
    crate::blocking::run_db(&state.db, move |db| db.set_session_archived(&id, false)).await
}

pub async fn get_session(state: &AppState, id: String) -> Result<Option<SessionDetail>> {
    let db = state.db.lock().await;
    db.get_session(&id)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionDeleteRisk {
    pub dirty_files: Vec<String>,
    pub unmerged_commits: usize,
    pub has_worktree: bool,
}

pub async fn session_delete_risk(state: &AppState, id: &str) -> Result<SessionDeleteRisk> {
    let owned_binding = crate::blocking::run_db(&state.db, {
        let lookup_id = id.to_string();
        move |db| {
            db.get_session(&lookup_id)?
                .ok_or_else(|| AppError::NotFound(format!("Session not found: {lookup_id}")))?;
            db.load_owned_git_binding(&lookup_id)
        }
    })
    .await?;
    let Some(binding) = owned_binding else {
        return Ok(SessionDeleteRisk::default());
    };
    let (dirty_files, unmerged_commits, has_worktree) = crate::blocking::run_blocking(move || {
        crate::project::worktree_parts(Some(&binding.worktree_path), Some(&binding.base_commit))
    })
    .await?;
    Ok(SessionDeleteRisk {
        dirty_files,
        unmerged_commits,
        has_worktree,
    })
}

pub async fn delete_session(state: &AppState, id: String, force: bool) -> Result<()> {
    if let Some(active) = state.turn_logs.turn_for_session(&id) {
        return Err(AppError::Busy(format!(
            "session has an active turn ({active}); finish or cancel it before deleting"
        )));
    }
    let found = crate::blocking::run_db(&state.db, {
        let lookup_id = id.clone();
        move |db| {
            let Some(session) = db.get_session(&lookup_id)? else {
                return Ok(None);
            };
            let binding = db.load_owned_git_binding(&lookup_id)?;
            Ok(Some((session, binding)))
        }
    })
    .await?;
    let Some((session, owned_binding)) = found else {
        return Ok(());
    };

    if let Some(binding) = owned_binding.clone() {
        let risk_binding = binding.clone();
        let (dirty_files, unmerged_commits, _) = crate::blocking::run_blocking(move || {
            crate::project::worktree_parts(
                Some(&risk_binding.worktree_path),
                Some(&risk_binding.base_commit),
            )
        })
        .await?;
        if (!dirty_files.is_empty() || unmerged_commits > 0) && !force {
            return Err(AppError::InvalidInput(
                "session has uncommitted changes or unmerged commits; confirmation required"
                    .to_string(),
            ));
        }
    }

    if let (Some(binding), Some(project_id)) = (owned_binding, session.project_id.clone()) {
        let worktree = binding.worktree_path;
        let branch = binding.branch;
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
