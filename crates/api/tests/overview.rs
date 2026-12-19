//! `OverviewService` 的集成测试：审批、单飞、后台刷新、失败冷却与合并事件。

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::Duration;

use agent_api::overview::{OverviewModel, OverviewService};
use agent_core::db::repository::Database;
use agent_engine::overview::{OverviewRequest, ProjectOverviewProvider};
use agent_features::overview::fingerprint;
use agent_features::overview::store::{OverviewProfile, OverviewStore};
use agent_llm::provider::{ApprovalGate, ToolPolicy};
use async_trait::async_trait;
use tokio::sync::Mutex;

fn lock<T>(mutex: &StdMutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn sample_output() -> String {
    [
        "## overview",
        "项目概述",
        "## structure",
        "架构",
        "## entrypoints",
        "入口",
        "## conventions",
        "约定",
        "## docs",
        "文档",
    ]
    .join("\n")
}

/// 可配置响应与延迟的假模型。
struct FakeModel {
    calls: StdMutex<Vec<(String, String)>>,
    responses: StdMutex<VecDeque<Result<String, String>>>,
    default_output: String,
    delay: StdMutex<Duration>,
}

impl FakeModel {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            calls: StdMutex::new(Vec::new()),
            responses: StdMutex::new(VecDeque::new()),
            default_output: sample_output(),
            delay: StdMutex::new(Duration::ZERO),
        })
    }

    fn push_error(&self, message: &str) {
        lock(&self.responses).push_back(Err(message.to_string()));
    }

    fn set_delay(&self, delay: Duration) {
        *lock(&self.delay) = delay;
    }

    fn call_count(&self) -> usize {
        lock(&self.calls).len()
    }

    fn calls_snapshot(&self) -> Vec<(String, String)> {
        lock(&self.calls).clone()
    }
}

#[async_trait]
impl OverviewModel for FakeModel {
    async fn complete(&self, prompt_id: &str, user_prompt: String) -> Result<String, String> {
        lock(&self.calls).push((prompt_id.to_string(), user_prompt));
        let delay = *lock(&self.delay);
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let queued = lock(&self.responses).pop_front();
        match queued {
            Some(result) => result,
            None => Ok(self.default_output.clone()),
        }
    }
}

/// 可配置批准与否的假审批通道，并记录被请求次数。
struct FakeGate {
    approved: bool,
    calls: AtomicUsize,
    policy: ToolPolicy,
}

impl FakeGate {
    fn new(approved: bool) -> Arc<Self> {
        Arc::new(Self {
            approved,
            calls: AtomicUsize::new(0),
            policy: ToolPolicy::default(),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ApprovalGate for FakeGate {
    fn policy(&self) -> &ToolPolicy {
        &self.policy
    }

    async fn request(
        &self,
        _call_id: &str,
        _tool_name: &str,
        _arguments: &serde_json::Value,
        _reason: &str,
    ) -> bool {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.approved
    }
}

fn workspace(root: &Path) {
    std::fs::create_dir_all(root.join("src")).expect("mkdir src");
    std::fs::create_dir_all(root.join("docs")).expect("mkdir docs");
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("write cargo");
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("write main");
    std::fs::write(root.join("README.md"), "# Demo\n").expect("write readme");
    std::fs::write(root.join("docs/guide.md"), "guide\n").expect("write guide");
}

fn build_service(data_dir: &Path, model: Arc<FakeModel>) -> Arc<OverviewService> {
    let db = Arc::new(Mutex::new(Database::new_test().expect("test db")));
    OverviewService::with_model(data_dir, model, db)
}

/// 取该 root 的唯一分支快照（测试工作区通常落在 `*` 分支）。
fn branch_profile(store: &OverviewStore, root: &Path) -> Option<OverviewProfile> {
    let profiles = store.load(root).ok()?;
    profiles.branches.into_values().next()
}

#[tokio::test]
async fn overview_first_time_rejected_approval_leaves_no_profile() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());
    let gate = FakeGate::new(false);

    let resp = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("overview");

    assert!(resp.stale);
    assert!(resp.sections.is_empty());
    assert!(resp.notice.is_some());
    assert_eq!(gate.calls(), 1);
    assert_eq!(model.call_count(), 0);
    assert!(!data.join("project-overviews").exists());
}

#[tokio::test]
async fn overview_without_gate_is_treated_as_unapproved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());

    let resp = service
        .overview(root.clone(), None, None, OverviewRequest::default())
        .await
        .expect("overview");

    assert!(resp.stale);
    assert!(resp.sections.is_empty());
    assert!(resp.notice.is_some());
    assert_eq!(model.call_count(), 0);
}

#[tokio::test]
async fn overview_first_time_approved_generates_and_persists() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());
    let gate = FakeGate::new(true);

    let resp = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("overview");

    assert!(!resp.stale);
    assert_eq!(resp.sections.len(), 5);
    assert_eq!(
        resp.sections.get("overview").map(String::as_str),
        Some("项目概述")
    );
    let calls = model.calls_snapshot();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "overview.generate");
    assert!(data.join("project-overviews").exists());
    let store = OverviewStore::new(&data);
    let profile = branch_profile(&store, &root).expect("profile persisted");
    assert_eq!(profile.trigger, "initial");
    assert_eq!(profile.sections.len(), 5);
}

#[tokio::test]
async fn overview_updates_in_background_after_change() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());
    let gate = FakeGate::new(true);

    let first = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("initial overview");
    assert!(!first.stale);

    std::fs::write(root.join("src/lib.rs"), "pub fn b() {}\n").expect("write lib");

    let second = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("stale overview");
    assert!(second.stale);
    assert_eq!(
        second.sections.get("overview").map(String::as_str),
        Some("项目概述")
    );

    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let current = service
            .overview(
                root.clone(),
                None,
                Some(gate.clone()),
                OverviewRequest::default(),
            )
            .await
            .expect("poll overview");
        if !current.stale {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "background refresh did not finish in time"
        );
    }

    let calls = model.calls_snapshot();
    assert_eq!(
        calls.last().map(|(id, _)| id.as_str()),
        Some("overview.update")
    );
}

#[tokio::test]
async fn overview_single_flight_prevents_duplicate_background_refresh() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    model.set_delay(Duration::from_millis(400));
    let service = build_service(&data, model.clone());
    let gate = FakeGate::new(true);

    let first = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("initial overview");
    assert!(!first.stale);
    assert_eq!(model.call_count(), 1);

    std::fs::write(root.join("src/lib.rs"), "pub fn c() {}\n").expect("write lib");

    let second = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("stale overview");
    assert!(second.stale);

    // 等后台任务进入模型调用，此时单飞表已被占用。
    let start_deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while model.call_count() < 2 {
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(
            tokio::time::Instant::now() < start_deadline,
            "background task did not start"
        );
    }

    let third = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("inflight overview");
    assert!(third.stale);
    assert_eq!(model.call_count(), 2, "后台刷新进行中不得重复触发");

    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let current = service
            .overview(
                root.clone(),
                None,
                Some(gate.clone()),
                OverviewRequest::default(),
            )
            .await
            .expect("poll overview");
        if !current.stale {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "background refresh did not finish"
        );
    }
    assert_eq!(
        model.call_count(),
        2,
        "单飞期间模型只应被调用两次（首次+一次后台刷新）"
    );
}

#[tokio::test]
async fn overview_failure_cooldown_skips_same_fingerprint_and_retries_after_change() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());
    let gate = FakeGate::new(true);
    let store = OverviewStore::new(&data);

    let first = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("initial overview");
    assert!(!first.stale);
    assert_eq!(model.call_count(), 1);

    // 触发一次失败的后台刷新。
    model.push_error("boom");
    std::fs::write(root.join("src/lib.rs"), "pub fn d() {}\n").expect("write lib");
    let second = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("stale overview");
    assert!(second.stale);

    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        if branch_profile(&store, &root)
            .map(|profile| profile.failed_attempts >= 1)
            .unwrap_or(false)
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "failure was not recorded"
        );
    }

    let gate_calls_after_failure = gate.calls();
    let model_calls_after_failure = model.call_count();
    let third = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("cooldown overview");
    assert!(third.stale);
    assert!(third
        .notice
        .as_deref()
        .map(|text| text.contains("冷却中"))
        .unwrap_or(false));
    assert_eq!(
        gate.calls(),
        gate_calls_after_failure,
        "冷却中不应再请求审批"
    );
    assert_eq!(
        model.call_count(),
        model_calls_after_failure,
        "冷却中不应再调用模型"
    );

    // 指纹再变后立即重试并成功。
    std::fs::write(root.join("src/extra.rs"), "pub fn e() {}\n").expect("write extra");
    let fourth = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("retry overview");
    assert!(fourth.stale);
    assert_eq!(gate.calls(), gate_calls_after_failure + 1);

    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let current = service
            .overview(
                root.clone(),
                None,
                Some(gate.clone()),
                OverviewRequest::default(),
            )
            .await
            .expect("poll overview");
        if !current.stale {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "retry did not finish"
        );
    }
    let profile = branch_profile(&store, &root).expect("profile persisted");
    assert_eq!(profile.failed_attempts, 0);
}

#[tokio::test]
async fn overview_force_refresh_regenerates_even_when_fingerprint_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());
    let gate = FakeGate::new(true);

    let first = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("initial overview");
    assert!(!first.stale);

    let refreshed = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest {
                section: None,
                refresh: true,
            },
        )
        .await
        .expect("forced overview");
    assert!(!refreshed.stale);
    let calls = model.calls_snapshot();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].0, "overview.update");
    assert_eq!(gate.calls(), 2);
}

#[tokio::test]
async fn overview_section_filter_returns_only_requested_section() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());
    let gate = FakeGate::new(true);

    let first = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest::default(),
        )
        .await
        .expect("initial overview");
    assert!(!first.stale);

    let section = service
        .overview(
            root.clone(),
            None,
            Some(gate.clone()),
            OverviewRequest {
                section: Some("structure".to_string()),
                refresh: false,
            },
        )
        .await
        .expect("section overview");
    assert!(!section.stale);
    assert_eq!(section.sections.len(), 1);
    assert_eq!(
        section.sections.get("structure").map(String::as_str),
        Some("架构")
    );
}

#[tokio::test]
async fn overview_on_branch_merged_promotes_or_marks_stale() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("ws");
    workspace(&root);
    let data = dir.path().join("data");
    let model = FakeModel::new();
    let service = build_service(&data, model.clone());
    let store = OverviewStore::new(&data);
    let current = fingerprint::compute(&root).expect("fingerprint");

    let mut sections = BTreeMap::new();
    sections.insert("overview".to_string(), "feat-body".to_string());
    let feat_profile = OverviewProfile {
        schema_version: 1,
        generated_at: "2026-12-17T00:00:00Z".to_string(),
        trigger: "initial".to_string(),
        sections,
        fingerprints: current.clone(),
        ..Default::default()
    };
    store.put(&root, "feat", &feat_profile).expect("put feat");

    let promoted = service
        .on_branch_merged(&root, "main", "feat", Some("signal".to_string()))
        .expect("on_branch_merged");
    assert!(promoted);
    let target = store
        .get(&root, "main")
        .expect("get main")
        .expect("main exists");
    assert_eq!(target.trigger, "promoted");
    assert_eq!(
        target.sections.get("overview").map(String::as_str),
        Some("feat-body")
    );

    // 指纹不一致时标 stale 并保留基线 sections。
    let mut stale_fp = current.clone();
    stale_fp.paths = "old-paths".to_string();
    let mut stale_sections = BTreeMap::new();
    stale_sections.insert("overview".to_string(), "stale-feat-body".to_string());
    let stale_feat = OverviewProfile {
        schema_version: 1,
        generated_at: "2026-12-17T00:00:00Z".to_string(),
        trigger: "initial".to_string(),
        sections: stale_sections,
        fingerprints: stale_fp,
        ..Default::default()
    };
    store
        .put(&root, "feature-x", &stale_feat)
        .expect("put feature-x");

    let mut base_sections = BTreeMap::new();
    base_sections.insert("overview".to_string(), "base-body".to_string());
    let base = OverviewProfile {
        schema_version: 1,
        generated_at: "2026-12-17T00:00:00Z".to_string(),
        trigger: "initial".to_string(),
        sections: base_sections,
        fingerprints: current,
        ..Default::default()
    };
    store.put(&root, "dev", &base).expect("put dev");

    let promoted = service
        .on_branch_merged(
            &root,
            "dev",
            "feature-x",
            Some("merged-changes".to_string()),
        )
        .expect("on_branch_merged mismatch");
    assert!(!promoted);
    let baseline = store
        .get(&root, "dev")
        .expect("get dev")
        .expect("dev exists");
    assert!(baseline.stale_marked);
    assert_eq!(baseline.change_signal.as_deref(), Some("merged-changes"));
    assert_eq!(
        baseline.sections.get("overview").map(String::as_str),
        Some("base-body")
    );
}
