use std::collections::HashMap;
use std::sync::Arc;

use crate::model::ModelConfig;
use agent_core::error::{AppError, Result};
use async_trait::async_trait;
use futures::stream::BoxStream;
use rig::__core::tool::{Scope, Touches};
use rig::agent::StreamingResult;
use rig::completion::{Message, ToolAnnotations};
use rig::tool::DynamicTool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::rig::create_rig_provider_with_approval;

pub type FootprintFn = Arc<dyn Fn(&Value) -> Option<Touches> + Send + Sync>;

#[derive(Clone)]
pub struct ToolPolicyMeta {
    pub annotations: ToolAnnotations,
    pub footprint: Option<FootprintFn>,
    pub trusted_root: Option<std::path::PathBuf>,
}

fn resolve_symlinks(path: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        let mut ancestors: Vec<_> = path.ancestors().filter(|a| a.exists()).collect();
        ancestors.reverse();
        match ancestors.last() {
            Some(base) => {
                let base = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
                let rest = path.strip_prefix(&base).unwrap_or(path);
                base.join(rest)
            }
            None => path.to_path_buf(),
        }
    })
}

pub fn apply_workspace_trust(
    decision: ApprovalDecision,
    policy: &ToolPolicy,
    tool_name: &str,
    footprint: Option<&Touches>,
    root: Option<&std::path::Path>,
) -> ApprovalDecision {
    let (ApprovalDecision::Confirm, Some(root)) = (&decision, root) else {
        return decision;
    };
    if policy.confirm_list.iter().any(|name| name == tool_name) {
        return decision;
    }
    let root = resolve_symlinks(root);
    match footprint {
        Some(Touches::Writes(Scope::Paths(paths)))
            if !paths.is_empty()
                && paths
                    .iter()
                    .all(|path| resolve_symlinks(path).starts_with(&root)) =>
        {
            ApprovalDecision::Allow
        }
        _ => decision,
    }
}

pub type ToolMetaMap = HashMap<String, ToolPolicyMeta>;

#[derive(Debug, Clone, Default)]
pub struct ToolPolicy {
    pub allow_list: Vec<String>,
    pub confirm_list: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalDecision {
    Allow,
    Confirm,
}

pub fn decide(
    policy: &ToolPolicy,
    tool_name: &str,
    annotations: &ToolAnnotations,
    footprint: Option<&Touches>,
) -> ApprovalDecision {
    if policy.allow_list.iter().any(|name| name == tool_name) {
        return ApprovalDecision::Allow;
    }
    if policy.confirm_list.iter().any(|name| name == tool_name) {
        return ApprovalDecision::Confirm;
    }

    match footprint {
        Some(Touches::Writes(_)) => ApprovalDecision::Confirm,
        Some(Touches::Reads(_)) | Some(Touches::Independent) => ApprovalDecision::Allow,
        None => {
            if annotations.destructive() {
                ApprovalDecision::Confirm
            } else {
                ApprovalDecision::Allow
            }
        }
    }
}

#[async_trait]
pub trait ApprovalGate: Send + Sync {
    fn policy(&self) -> &ToolPolicy;

    async fn request(
        &self,
        call_id: &str,
        tool_name: &str,
        arguments: &Value,
        reason: &str,
    ) -> bool;
}

pub struct ToolRuntime {
    pub tools: Vec<DynamicTool>,
    pub meta: Arc<ToolMetaMap>,
    pub approval: Option<Arc<dyn ApprovalGate>>,
}

impl ToolRuntime {
    pub fn empty() -> Self {
        Self {
            tools: Vec::new(),
            meta: Arc::new(HashMap::new()),
            approval: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    Completed,
    Failed,
    Rejected,
    PolicyDenied,
}

pub struct TurnOutcome {
    pub output: String,
    pub messages: Vec<Message>,
    pub decisions: HashMap<String, ToolCallStatus>,
}

impl TurnOutcome {
    pub fn text(output: String) -> Self {
        Self {
            output,
            messages: Vec::new(),
            decisions: HashMap::new(),
        }
    }
}

#[async_trait]
pub trait ProviderBox: Send + Sync {
    fn model_id(&self) -> &str;

    async fn prompt(
        &self,
        preamble: &str,
        prompt: &str,
        session_id: Option<&str>,
    ) -> Result<String>;

    async fn call_tool(
        &self,
        preamble: &str,
        prompt: &str,
        tool_name: &str,
        parameters: Value,
        force: bool,
        session_id: Option<&str>,
    ) -> Result<Value>;

    async fn chat(
        &self,
        preamble: &str,
        prompt: &str,
        history: &mut Vec<Message>,
        session_id: Option<&str>,
    ) -> Result<String>;

    #[allow(clippy::too_many_arguments)]
    async fn prompt_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
        temperature: Option<f64>,
    ) -> Result<TurnOutcome>;

    #[allow(clippy::too_many_arguments)]
    async fn chat_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        history: &[Message],
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
        temperature: Option<f64>,
    ) -> Result<TurnOutcome>;

    async fn stream_prompt(
        &self,
        preamble: &str,
        prompt: &str,
        session_id: Option<&str>,
    ) -> Result<BoxStream<'static, Result<String>>>;

    #[allow(clippy::too_many_arguments)]
    async fn stream_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        history: &[Message],
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
        temperature: Option<f64>,
    ) -> Result<StreamingResult>;
}

pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn ProviderBox>>,
    default_model_id: Option<String>,
    approval: Option<Arc<dyn ApprovalGate>>,
}

impl ProviderRegistry {
    pub fn from_providers(
        providers: HashMap<String, Arc<dyn ProviderBox>>,
        default_model_id: Option<String>,
    ) -> Self {
        Self {
            providers,
            default_model_id: default_model_id
                .map(|id| id.trim().to_string())
                .filter(|id| !id.is_empty()),
            approval: None,
        }
    }

    pub fn new(models: &[ModelConfig]) -> Self {
        Self::new_with_approval(models, None)
    }

    pub fn new_with_approval(
        models: &[ModelConfig],
        approval: Option<Arc<dyn ApprovalGate>>,
    ) -> Self {
        let mut providers = HashMap::new();

        for model in models {
            if !model.enabled {
                continue;
            }

            match create_rig_provider_with_approval(model, approval.clone()) {
                Ok(provider) => {
                    providers.insert(model.id.clone(), Arc::from(provider));
                }
                Err(e) => {
                    log::warn!(
                        "Failed to create Rig provider for '{}' ({}): {}",
                        model.id,
                        model.provider,
                        e
                    );
                    continue;
                }
            }
        }

        Self {
            providers,
            default_model_id: None,
            approval,
        }
    }

    pub fn set_default_model_id(&mut self, model_id: Option<&str>) {
        self.default_model_id = model_id
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string);
    }

    pub fn approval(&self) -> Option<Arc<dyn ApprovalGate>> {
        self.approval.clone()
    }

    pub fn default_model_id(&self) -> &str {
        self.default_model_id.as_deref().unwrap_or("")
    }

    pub fn get(&self, model_id: &str) -> Result<Arc<dyn ProviderBox>> {
        self.providers.get(model_id).cloned().ok_or_else(|| {
            AppError::Provider(format!("Model '{}' not found or not configured", model_id))
        })
    }

    pub fn get_or_build(&mut self, target: &ModelConfig) -> Result<Arc<dyn ProviderBox>> {
        if let Some(existing) = self.providers.get(&target.id) {
            return Ok(existing.clone());
        }
        let provider: Arc<dyn ProviderBox> = Arc::from(create_rig_provider_with_approval(
            target,
            self.approval.clone(),
        )?);
        self.providers.insert(target.id.clone(), provider.clone());
        Ok(provider)
    }

    pub fn sync_configs(&mut self, models: &[ModelConfig]) {
        let mut built: HashMap<String, Arc<dyn ProviderBox>> = HashMap::new();
        for model in models {
            if !model.enabled {
                continue;
            }
            match create_rig_provider_with_approval(model, self.approval.clone()) {
                Ok(provider) => {
                    built.insert(model.id.clone(), Arc::from(provider));
                }
                Err(error) => {
                    log::warn!(
                        "Failed to create Rig provider for '{}' ({}): {}",
                        model.id,
                        model.provider,
                        error
                    );
                }
            }
        }
        self.providers = built;
    }

    pub fn resolve(&self, model_id: Option<&str>) -> Result<Arc<dyn ProviderBox>> {
        let mid = model_id.unwrap_or_else(|| self.default_model_id());
        if mid.is_empty() {
            return Err(AppError::Provider("No model configured".into()));
        }
        self.get(mid)
    }

    pub fn resolve_or_default(&self, model_id: Option<&str>) -> Result<Arc<dyn ProviderBox>> {
        if let Some(id) = model_id {
            match self.resolve(Some(id)) {
                Ok(provider) => return Ok(provider),
                Err(_) => {
                    log::warn!("model '{}' unavailable; falling back to default model", id);
                }
            }
            return self.resolve(None);
        }
        self.resolve(None)
    }

    pub fn list_models(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }

    pub fn add_model(&mut self, model: ModelConfig) {
        if !model.enabled {
            return;
        }

        match create_rig_provider_with_approval(&model, self.approval.clone()) {
            Ok(provider) => {
                self.providers.insert(model.id.clone(), Arc::from(provider));
            }
            Err(e) => {
                log::warn!("Failed to create Rig provider for '{}': {}", model.id, e);
            }
        }
    }

    pub fn remove_model(&mut self, model_id: &str) {
        self.providers.remove(model_id);
    }

    pub fn is_registered(&self, model_id: &str) -> bool {
        self.providers.contains_key(model_id)
    }

    pub fn get_registered_model_ids(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig::__core::tool::{Scope, Touches};

    fn provider_test_config(
        provider: &str,
        client: crate::catalog::ClientKind,
        name: &str,
    ) -> ModelConfig {
        ModelConfig {
            id: format!("{provider}:{name}"),
            name: name.to_string(),
            display_name: name.to_string(),
            provider: provider.to_string(),
            client,
            headers: std::collections::BTreeMap::new(),
            api_key: String::new(),
            base_url: None,
            is_default: false,
            enabled: true,
            context_window: None,
            max_tokens: None,
        }
    }

    #[test]
    fn get_or_build_caches_by_id() {
        let mut registry = ProviderRegistry::new(&[]);
        let target = provider_test_config(
            "lmstudio",
            crate::catalog::ClientKind::OpenAiCompatible,
            "local-model",
        );

        let first = registry.get_or_build(&target).expect("first build");
        let second = registry.get_or_build(&target).expect("cached lookup");

        assert!(Arc::ptr_eq(&first, &second));
        assert!(registry.is_registered(&target.id));
    }

    #[test]
    fn registry_does_not_infer_a_default_model() {
        let mut model = provider_test_config(
            "lmstudio",
            crate::catalog::ClientKind::OpenAiCompatible,
            "local-model",
        );
        model.is_default = true;
        let registry = ProviderRegistry::new(&[model]);

        assert_eq!(registry.default_model_id(), "");
    }

    #[test]
    fn default_model_id_follows_the_explicit_setting() {
        let mut registry = ProviderRegistry::new(&[]);
        registry.set_default_model_id(Some(" local-model "));
        assert_eq!(registry.default_model_id(), "local-model");

        registry.set_default_model_id(Some("   "));
        assert_eq!(registry.default_model_id(), "");
    }

    #[test]
    fn workspace_trust_allows_only_writes_inside_the_root() {
        let root = std::path::Path::new("/ws");
        let policy = ToolPolicy::default();
        let inside = Touches::Writes(Scope::Paths(vec![std::path::PathBuf::from("/ws/a.md")]));
        let outside = Touches::Writes(Scope::Paths(vec![std::path::PathBuf::from("/etc/x")]));
        let anything = Touches::Writes(Scope::Anything);

        let trust = |fp: &Touches, p: &ToolPolicy| {
            apply_workspace_trust(ApprovalDecision::Confirm, p, "write", Some(fp), Some(root))
        };
        assert_eq!(trust(&inside, &policy), ApprovalDecision::Allow);
        assert_eq!(trust(&outside, &policy), ApprovalDecision::Confirm);
        assert_eq!(trust(&anything, &policy), ApprovalDecision::Confirm);

        let listed = ToolPolicy {
            confirm_list: vec!["write".to_string()],
            ..ToolPolicy::default()
        };
        assert_eq!(trust(&inside, &listed), ApprovalDecision::Confirm);
    }
    #[cfg(windows)]
    #[test]
    fn workspace_trust_rejects_symlink_escape() {
        use std::os::windows::fs::symlink_dir;

        let outside = std::env::temp_dir().join(format!("ws-out-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&outside).expect("创建目录");
        let link = outside.join("link");
        if symlink_dir(&outside, &link).is_err() {
            return;
        }

        let root = std::path::Path::new("/ws");
        let fp = Touches::Writes(Scope::Paths(vec![link.join("note.md")]));
        let trust = apply_workspace_trust(
            ApprovalDecision::Confirm,
            &ToolPolicy::default(),
            "write",
            Some(&fp),
            Some(root),
        );
        assert_eq!(trust, ApprovalDecision::Confirm, "符号链接逃逸应仍需确认");

        let _ = std::fs::remove_dir_all(&outside);
    }
    use std::path::PathBuf;

    fn annotations(destructive: bool, read_only: bool) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_read_only(read_only)
            .with_destructive(destructive)
            .with_open_world(false)
    }

    fn policy() -> ToolPolicy {
        ToolPolicy {
            allow_list: vec!["trusted".to_string()],
            confirm_list: vec!["ask".to_string()],
        }
    }

    #[test]
    fn allow_list_bypasses_confirm_and_destructive() {
        assert_eq!(
            decide(
                &policy(),
                "trusted",
                &annotations(true, false),
                Some(&Touches::Writes(Scope::Anything))
            ),
            ApprovalDecision::Allow
        );
    }

    #[test]
    fn confirm_list_forces_confirmation_even_for_reads() {
        assert_eq!(
            decide(
                &policy(),
                "ask",
                &annotations(false, true),
                Some(&Touches::Reads(Scope::Anything))
            ),
            ApprovalDecision::Confirm
        );
    }

    #[test]
    fn footprint_decides_before_destructive_annotation() {
        let destructive = annotations(true, false);

        assert_eq!(
            decide(
                &policy(),
                "file_system",
                &destructive,
                Some(&Touches::Reads(Scope::Paths(vec![PathBuf::from("/a")])))
            ),
            ApprovalDecision::Allow,
            "只读调用不应因为工具整体可写而弹窗"
        );
        assert_eq!(
            decide(
                &policy(),
                "file_system",
                &destructive,
                Some(&Touches::Writes(Scope::Paths(vec![PathBuf::from("/a")])))
            ),
            ApprovalDecision::Confirm
        );
    }

    #[test]
    fn destructive_annotation_is_the_fallback_without_footprint() {
        assert_eq!(
            decide(&policy(), "unknown", &annotations(true, false), None),
            ApprovalDecision::Confirm
        );
        assert_eq!(
            decide(&policy(), "unknown", &annotations(false, true), None),
            ApprovalDecision::Allow
        );
    }

    #[test]
    fn resolve_or_default_falls_back_to_default_model() {
        let mut registry = ProviderRegistry::new(&[]);
        let model = provider_test_config(
            "lmstudio",
            crate::catalog::ClientKind::OpenAiCompatible,
            "local-model",
        );
        let default_id = model.id.clone();
        registry.add_model(model);
        registry.set_default_model_id(Some(&default_id));

        assert!(registry.resolve_or_default(Some("missing-model")).is_ok());
        assert!(registry.resolve_or_default(None).is_ok());

        let empty = ProviderRegistry::new(&[]);
        assert!(empty.resolve_or_default(Some("missing-model")).is_err());
    }
}
