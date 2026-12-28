use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::Duration;

use chrono::Utc;
use tokio::sync::Mutex;

use agent_core::db::repository::Database;
use agent_core::error::AppError;
use agent_engine::overview::{OverviewRequest, OverviewResponse, ProjectOverviewProvider};
use agent_features::overview::facts;
use agent_features::overview::fingerprint::{self, Fingerprints};
use agent_features::overview::prompt;
use agent_features::overview::store::{OverviewProfile, OverviewStore, SECTION_NAMES};
use agent_llm::provider::{ApprovalGate, ProviderRegistry};

const RETRY_COOLDOWN_SECS: i64 = 600;
const DEFAULT_MODEL_TIMEOUT_SECS: u64 = 180;

#[async_trait::async_trait]
pub trait OverviewModel: Send + Sync {
    async fn complete(&self, prompt_id: &str, user_prompt: String) -> Result<String, String>;
}

pub struct DefaultOverviewModel {
    providers: Arc<Mutex<ProviderRegistry>>,
    prompts: agent_core::prompts::PromptStore,
}

impl DefaultOverviewModel {
    pub fn new(
        providers: Arc<Mutex<ProviderRegistry>>,
        prompts: agent_core::prompts::PromptStore,
    ) -> Self {
        Self { providers, prompts }
    }
}

#[async_trait::async_trait]
impl OverviewModel for DefaultOverviewModel {
    async fn complete(&self, prompt_id: &str, user_prompt: String) -> Result<String, String> {
        let system_prompt = agent_core::prompts::snapshot(&self.prompts)
            .get(prompt_id)
            .to_string();
        let provider = {
            let providers = self.providers.lock().await;
            let mid = providers.default_model_id();
            if mid.is_empty() {
                return Err("No default model configured".to_string());
            }
            providers.get(mid).map_err(|error| error.to_string())?
        };
        let result = tokio::time::timeout(
            Duration::from_secs(DEFAULT_MODEL_TIMEOUT_SECS),
            provider.prompt(&system_prompt, &user_prompt, None),
        )
        .await
        .map_err(|_| "Overview model call timed out".to_string())?;
        result.map_err(|error| error.to_string())
    }
}

#[derive(Clone)]
struct GenerateContext {
    store: OverviewStore,
    model: Arc<dyn OverviewModel>,
    store_lock: Arc<StdMutex<()>>,
    inflight: Arc<Mutex<HashSet<String>>>,
}

fn lock_store(mutex: &StdMutex<()>) -> MutexGuard<'_, ()> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub struct OverviewService {
    store: OverviewStore,
    model: Arc<dyn OverviewModel>,
    db: Arc<Mutex<Database>>,
    inflight: Arc<Mutex<HashSet<String>>>,
    store_lock: Arc<StdMutex<()>>,
}

impl OverviewService {
    pub fn new(
        data_dir: &Path,
        providers: Arc<Mutex<ProviderRegistry>>,
        prompts: agent_core::prompts::PromptStore,
        db: Arc<Mutex<Database>>,
    ) -> Arc<Self> {
        let model: Arc<dyn OverviewModel> = Arc::new(DefaultOverviewModel::new(providers, prompts));
        Self::with_model(data_dir, model, db)
    }

    pub fn with_model(
        data_dir: &Path,
        model: Arc<dyn OverviewModel>,
        db: Arc<Mutex<Database>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store: OverviewStore::new(data_dir),
            model,
            db,
            inflight: Arc::new(Mutex::new(HashSet::new())),
            store_lock: Arc::new(StdMutex::new(())),
        })
    }

    fn context(&self) -> GenerateContext {
        GenerateContext {
            store: self.store.clone(),
            model: self.model.clone(),
            store_lock: self.store_lock.clone(),
            inflight: self.inflight.clone(),
        }
    }

    pub fn on_branch_merged(
        &self,
        root: &Path,
        target_branch: &str,
        source_branch: &str,
        change_signal: Option<String>,
    ) -> Result<bool, AppError> {
        let _guard = lock_store(&self.store_lock);
        self.store
            .on_merge(root, source_branch, target_branch, change_signal)
    }

    async fn resolve_branch_key(&self, root: &Path, session_id: Option<&str>) -> String {
        if let Some(id) = session_id {
            let session_branch = {
                let db = self.db.lock().await;
                db.get_session(id)
                    .ok()
                    .flatten()
                    .and_then(|session| session.branch)
                    .filter(|branch| !branch.trim().is_empty())
            };
            if let Some(branch) = session_branch {
                return branch;
            }
        }
        if let Ok(git) = agent_features::workspace::git::GitIntegration::open(root) {
            if let Ok(Some(branch)) = git.current_branch() {
                if !branch.trim().is_empty() {
                    return branch;
                }
            }
        }
        "*".to_string()
    }

    async fn try_approve(
        &self,
        gate: Option<Arc<dyn ApprovalGate>>,
        kind: &str,
        root: &Path,
        branch: &str,
    ) -> bool {
        let Some(gate) = gate else {
            return false;
        };
        gate.request(
            &format!("project-overview-{}", uuid::Uuid::new_v4()),
            "project_overview",
            &serde_json::json!({
                "kind": kind,
                "workspace": root.to_string_lossy(),
                "branch": branch,
            }),
            "生成或刷新项目概况需要调用模型，请确认",
        )
        .await
    }

    async fn record_failure(
        &self,
        root: &Path,
        branch: &str,
        current: &Fingerprints,
        old: &OverviewProfile,
    ) {
        record_failure(&self.context(), root, branch, current, old).await;
    }
}

#[async_trait::async_trait]
impl ProjectOverviewProvider for OverviewService {
    async fn overview(
        &self,
        workspace_root: PathBuf,
        trigger_session_id: Option<String>,
        gate: Option<Arc<dyn ApprovalGate>>,
        request: OverviewRequest,
    ) -> Result<OverviewResponse, String> {
        let root = workspace_root;
        let branch = self
            .resolve_branch_key(&root, trigger_session_id.as_deref())
            .await;
        let facts = facts::collect(&root, 2).map_err(|error| error.to_string())?;
        let facts_json = serde_json::to_value(&facts).map_err(|error| error.to_string())?;
        let current = fingerprint::compute(&root).map_err(|error| error.to_string())?;
        let old = self
            .store
            .get(&root, &branch)
            .map_err(|error| error.to_string())?;

        let old = match old {
            Some(profile) => profile,
            None => {
                if !self.try_approve(gate, "initial", &root, &branch).await {
                    return Ok(empty_response(
                        true,
                        facts_json,
                        Some("首次生成项目概况需要确认，已跳过模型调用".to_string()),
                        &request.section,
                    ));
                }
                let trigger = if request.refresh {
                    "refresh"
                } else {
                    "initial"
                };
                let ctx = self.context();
                return match run_generate(&ctx, &root, &branch, &current, None, trigger, "").await {
                    Ok(profile) => Ok(profile_response(
                        &profile,
                        false,
                        facts_json,
                        None,
                        &request.section,
                    )),
                    Err(error) => Ok(empty_response(
                        true,
                        facts_json,
                        Some(format!("首次生成项目概况失败: {error}")),
                        &request.section,
                    )),
                };
            }
        };

        let is_stale =
            old.fingerprints != current || old.stale_marked || old.change_signal.is_some();

        if !is_stale && !request.refresh {
            return Ok(profile_response(
                &old,
                false,
                facts_json,
                None,
                &request.section,
            ));
        }

        if request.refresh {
            if !self.try_approve(gate, "refresh", &root, &branch).await {
                return Ok(profile_response(
                    &old,
                    true,
                    facts_json,
                    Some("刷新项目概况需要确认，已保留旧语义概况".to_string()),
                    &request.section,
                ));
            }
            let signal = change_signal_for(&old, &current);
            let ctx = self.context();
            match run_generate(
                &ctx,
                &root,
                &branch,
                &current,
                Some(&old),
                "refresh",
                &signal,
            )
            .await
            {
                Ok(profile) => {
                    return Ok(profile_response(
                        &profile,
                        false,
                        facts_json,
                        None,
                        &request.section,
                    ));
                }
                Err(error) => {
                    self.record_failure(&root, &branch, &current, &old).await;
                    return Ok(profile_response(
                        &old,
                        true,
                        facts_json,
                        Some(format!("刷新项目概况失败: {error}")),
                        &request.section,
                    ));
                }
            }
        }

        if in_cooldown(&old, &current) {
            return Ok(profile_response(
                &old,
                true,
                facts_json,
                Some("上次刷新失败，冷却中".to_string()),
                &request.section,
            ));
        }
        if !self.try_approve(gate, "refresh", &root, &branch).await {
            return Ok(profile_response(
                &old,
                true,
                facts_json,
                Some("项目概况已过期，刷新需要确认，已返回旧语义概况".to_string()),
                &request.section,
            ));
        }

        let key = normalize_key(&root);
        let acquired = {
            let mut set = self.inflight.lock().await;
            if set.contains(&key) {
                false
            } else {
                set.insert(key.clone());
                true
            }
        };
        if !acquired {
            return Ok(profile_response(
                &old,
                true,
                facts_json,
                Some("已有后台刷新在进行中，本次返回旧语义概况".to_string()),
                &request.section,
            ));
        }

        let ctx = self.context();
        let signal = change_signal_for(&old, &current);
        let task_root = root.clone();
        let task_branch = branch.clone();
        let task_current = current.clone();
        let task_old = old.clone();
        tokio::spawn(async move {
            let result = run_generate(
                &ctx,
                &task_root,
                &task_branch,
                &task_current,
                Some(&task_old),
                "refresh",
                &signal,
            )
            .await;
            match result {
                Ok(_) => log::info!(
                    "project overview refreshed in background for {}@{}",
                    task_root.display(),
                    task_branch
                ),
                Err(error) => {
                    log::warn!(
                        "background project overview refresh failed for {}@{}: {error}",
                        task_root.display(),
                        task_branch
                    );
                    record_failure(&ctx, &task_root, &task_branch, &task_current, &task_old).await;
                }
            }
            ctx.inflight.lock().await.remove(&key);
        });

        Ok(profile_response(
            &old,
            true,
            facts_json,
            Some("检测到项目变化，已开始后台刷新；本次返回旧语义概况".to_string()),
            &request.section,
        ))
    }
}

async fn run_generate(
    ctx: &GenerateContext,
    root: &Path,
    branch: &str,
    current: &Fingerprints,
    old: Option<&OverviewProfile>,
    trigger: &str,
    signal: &str,
) -> Result<OverviewProfile, String> {
    let collected = facts::collect(root, 2).map_err(|error| error.to_string())?;
    let excerpt = facts::read_docs_excerpt(root, &collected.docs);
    let digest = prompt::inputs_digest(&collected, &excerpt);
    let (prompt_id, user_prompt) = match old {
        Some(previous) => (
            agent_core::prompts::ids::OVERVIEW_UPDATE,
            prompt::build_update_user_prompt(&collected, &previous.sections, signal, &excerpt),
        ),
        None => (
            agent_core::prompts::ids::OVERVIEW_GENERATE,
            prompt::build_initial_user_prompt(&collected, &excerpt),
        ),
    };
    let output = ctx
        .model
        .complete(prompt_id, user_prompt)
        .await
        .map_err(|error| error.to_string())?;
    let sections = prompt::parse_sections(&output);
    if sections
        .get("overview")
        .map(|body| body.trim().is_empty())
        .unwrap_or(true)
    {
        return Err("empty overview section in model output".to_string());
    }
    let head = agent_features::workspace::git::GitIntegration::open(root)
        .ok()
        .and_then(|git| git.head().ok().flatten());
    let profile = OverviewProfile {
        schema_version: 1,
        generated_at: Utc::now().to_rfc3339(),
        trigger: trigger.to_string(),
        generated_from_branch: Some(branch.to_string()),
        generated_from_commit: head,
        fingerprints: current.clone(),
        inputs_digest: digest,
        sections,
        stale_marked: false,
        change_signal: None,
        last_failed_fingerprint: None,
        failed_at: None,
        failed_attempts: 0,
    };
    {
        let _guard = lock_store(&ctx.store_lock);
        ctx.store
            .put(root, branch, &profile)
            .map_err(|error| error.to_string())?;
    }
    Ok(profile)
}

async fn record_failure(
    ctx: &GenerateContext,
    root: &Path,
    branch: &str,
    current: &Fingerprints,
    old: &OverviewProfile,
) {
    let mut failed = old.clone();
    failed.last_failed_fingerprint = Some(current.overall());
    failed.failed_at = Some(Utc::now().to_rfc3339());
    failed.failed_attempts = failed.failed_attempts.saturating_add(1);
    let result = {
        let _guard = lock_store(&ctx.store_lock);
        ctx.store.put(root, branch, &failed)
    };
    if let Err(error) = result {
        log::warn!(
            "failed to persist project overview failure for {}@{}: {error}",
            root.display(),
            branch
        );
    }
}

fn change_signal_for(old: &OverviewProfile, current: &Fingerprints) -> String {
    let mut parts = current.diff_summary(&old.fingerprints);
    if let Some(signal) = old.change_signal.as_ref().filter(|text| !text.is_empty()) {
        parts.push(signal.clone());
    }
    if parts.is_empty() {
        parts.push("manual refresh".to_string());
    }
    parts.join("\n")
}

fn in_cooldown(old: &OverviewProfile, current: &Fingerprints) -> bool {
    let overall = current.overall();
    if old.last_failed_fingerprint.as_deref() != Some(overall.as_str()) {
        return false;
    }
    let Some(failed_at) = old.failed_at.as_deref() else {
        return false;
    };
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(failed_at) else {
        return false;
    };
    let elapsed = Utc::now().signed_duration_since(parsed.with_timezone(&Utc));
    elapsed.num_seconds() < RETRY_COOLDOWN_SECS
}

fn normalize_key(root: &Path) -> String {
    let abs = std::fs::canonicalize(root).unwrap_or_else(|_| {
        if root.is_absolute() {
            root.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(root))
                .unwrap_or_else(|_| root.to_path_buf())
        }
    });
    let text = abs.to_string_lossy().replace('\\', "/");
    text.trim_end_matches('/').to_string()
}

fn project_sections(
    all: &BTreeMap<String, String>,
    section: &Option<String>,
) -> BTreeMap<String, String> {
    match section {
        Some(name) => {
            let mut map = BTreeMap::new();
            map.insert(name.clone(), all.get(name).cloned().unwrap_or_default());
            map
        }
        None => {
            let mut map = BTreeMap::new();
            for name in SECTION_NAMES {
                map.insert(name.to_string(), all.get(name).cloned().unwrap_or_default());
            }
            map
        }
    }
}

fn profile_response(
    profile: &OverviewProfile,
    stale: bool,
    facts_json: serde_json::Value,
    notice: Option<String>,
    section: &Option<String>,
) -> OverviewResponse {
    OverviewResponse {
        stale,
        sections: project_sections(&profile.sections, section),
        facts: facts_json,
        generated_at: if profile.generated_at.is_empty() {
            None
        } else {
            Some(profile.generated_at.clone())
        },
        generated_from_branch: profile.generated_from_branch.clone(),
        generated_from_commit: profile.generated_from_commit.clone(),
        notice,
    }
}

fn empty_response(
    stale: bool,
    facts_json: serde_json::Value,
    notice: Option<String>,
    _section: &Option<String>,
) -> OverviewResponse {
    OverviewResponse {
        stale,
        sections: BTreeMap::new(),
        facts: facts_json,
        generated_at: None,
        generated_from_branch: None,
        generated_from_commit: None,
        notice,
    }
}
