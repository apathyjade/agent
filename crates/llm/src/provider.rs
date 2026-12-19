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

/// 判断一条错误文本是否表示工具循环触达最大回合上限。
///
/// Rig 的 max turns 错误意味着「本段预算用尽」而非硬失败，上层据此把段结束
/// 结构化为可续跑的边界。
pub fn is_max_turns_error(message: &str) -> bool {
    message.contains("reached the max turns limit")
}

// ---------------------------------------------------------------------------
// 工具策略：审批判定与运行时输入
// ---------------------------------------------------------------------------

/// 由 JSON 参数算出本次调用碰到的东西；参数解析失败时返回 `None`。
pub type FootprintFn = Arc<dyn Fn(&Value) -> Option<Touches> + Send + Sync>;

/// 策略层需要的工具元数据。
#[derive(Clone)]
pub struct ToolPolicyMeta {
    /// 工具级风险注解。
    pub annotations: ToolAnnotations,
    /// 按参数计算的调用级范围。
    pub footprint: Option<FootprintFn>,
    /// 工作区根目录：写入目标全部位于其内时可免确认（见 [`apply_workspace_trust`]）。
    pub trusted_root: Option<std::path::PathBuf>,
}

/// 解析路径中的符号链接：目标不存在时回退到最近存在的祖先目录拼接剩余部分。
fn resolve_symlinks(path: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        // 逐级回退，找到最近存在的祖先。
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

/// 工作区信任：写入目标全部位于 `root` 之内，且工具未被列入确认名单时，
/// 把"需要确认"放宽为"放行"。shell 等无法按路径界定的调用（`Writes(Anything)`）不受影响。
///
/// 符号链接经 [`resolve_symlinks`] 展开后再做前缀判定，避免工作区内指向外部的
/// 软链在形式上满足"在内"时被放行。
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

/// 注册名 → 策略元数据。
pub type ToolMetaMap = HashMap<String, ToolPolicyMeta>;

/// 审批名单。
#[derive(Debug, Clone, Default)]
pub struct ToolPolicy {
    /// 无条件放行。
    pub allow_list: Vec<String>,
    /// 必须人工确认。
    pub confirm_list: Vec<String>,
}

/// 一次工具调用的审批结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalDecision {
    /// 直接执行。
    Allow,
    /// 需要人工确认。
    Confirm,
}

/// 判定一次工具调用是否需要确认。
///
/// 优先级：放行名单 → 确认名单 → 调用级 footprint →
/// 工具级 `destructive` 注解 → 放行。
///
/// 这里没有「按名字直接拒绝」的分支：拒绝只能由用户在审批时给出。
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
        // 有调用级信息时以它为准：只读调用不该被工具级 destructive 拖累。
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

/// 人工确认通道（由 agent 层实现，llm 层只依赖这个接口）。
#[async_trait]
pub trait ApprovalGate: Send + Sync {
    /// 当前审批名单。
    fn policy(&self) -> &ToolPolicy;

    /// 请求确认；返回 `false` 表示拒绝或等待超时。
    async fn request(
        &self,
        call_id: &str,
        tool_name: &str,
        arguments: &Value,
        reason: &str,
    ) -> bool;
}

/// 交给 Provider 的工具集合与策略信息。
pub struct ToolRuntime {
    /// 交给 Rig 执行的工具。
    pub tools: Vec<DynamicTool>,
    /// 策略层元数据。
    pub meta: Arc<ToolMetaMap>,
    /// 审批通道；`None` 表示不启用人工确认。
    pub approval: Option<Arc<dyn ApprovalGate>>,
}

impl ToolRuntime {
    /// 没有工具的空集合。
    pub fn empty() -> Self {
        Self {
            tools: Vec::new(),
            meta: Arc::new(HashMap::new()),
            approval: None,
        }
    }
}

// ---------------------------------------------------------------------------
// 一轮工具执行的结果
// ---------------------------------------------------------------------------

/// 一次工具调用的终态。
///
/// 只区分「跑完了 / 失败了 / 被拒了 / 被策略拦了」——具体原因在 transcript
/// 的工具结果文本里，这里只做状态归类，供落库与前端展示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    /// 工具执行成功。
    Completed,
    /// 工具执行失败（工具自身报错）。
    Failed,
    /// 用户拒绝，或等待确认超时。
    Rejected,
    /// 策略 / 白名单 / 并行冲突阻止，未执行。
    PolicyDenied,
}

/// 一轮工具执行的结果：最终文本 + 本轮 transcript + 策略判定记录。
pub struct TurnOutcome {
    /// 模型的最终回答。
    pub output: String,
    /// 本轮产生的消息（assistant 轮次 + 工具结果），供落库用。
    ///
    /// 不含本轮开始前已有的历史——这是「要追加到会话历史里的部分」。
    pub messages: Vec<Message>,
    /// 本轮每个工具调用的终态（按 call id）。
    pub decisions: HashMap<String, ToolCallStatus>,
}

impl TurnOutcome {
    /// 没有工具调用的普通回答。
    pub fn text(output: String) -> Self {
        Self {
            output,
            messages: Vec::new(),
            decisions: HashMap::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// 对象安全 trait —— 把 Rig 的 completion model 包在统一接口后面，
// 让异构供应商能共存在同一个注册表里。
// ---------------------------------------------------------------------------

/// 对象安全的供应商接口，用于对 Rig 模型做类型擦除访问。
///
/// 唯一的实现 [`RigProvider`](super::rig::RigProvider) 覆盖所有后端，因此
/// [`ProviderRegistry`] 每个已配置模型只存一个装箱的 trait object。
#[async_trait]
pub trait ProviderBox: Send + Sync {
    /// 模型标识（例如 `"gpt-4o"`、`"claude-3-opus"`）。
    fn model_id(&self) -> &str;

    /// 单轮 prompt —— 系统前言 + 用户文本 → 助手文本。
    ///
    /// `session_id` 用于提示缓存路由：供应商支持时映射为 Rig 的
    /// `GenerationOptions::cache_key`；无会话上下文传 `None`（以下各方法同）。
    async fn prompt(
        &self,
        preamble: &str,
        prompt: &str,
        session_id: Option<&str>,
    ) -> Result<String>;

    /// 单轮工具调用通道：只取模型返回的工具参数，不执行工具本身。
    ///
    /// `force == true` 时要求模型必须调用 `tool_name`；不支持强制调用的后端
    /// 应返回错误，由调用方以 `force == false` 重试。模型没有产生工具调用时
    /// 同样返回错误。
    async fn call_tool(
        &self,
        preamble: &str,
        prompt: &str,
        tool_name: &str,
        parameters: Value,
        force: bool,
        session_id: Option<&str>,
    ) -> Result<Value>;

    /// 带对话历史的多轮 chat。
    async fn chat(
        &self,
        preamble: &str,
        prompt: &str,
        history: &mut Vec<Message>,
        session_id: Option<&str>,
    ) -> Result<String>;

    /// 支持工具的单轮 prompt。
    /// 多轮工具执行由 Rig 的 Agent 内部负责。
    async fn prompt_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
    ) -> Result<TurnOutcome>;

    /// 支持工具的多轮 chat。
    /// Rig 在内部执行请求的工具调用，并把工具结果回灌进历史，直到模型停止。
    ///
    /// `history` 只读：Rig 自己维护本轮 transcript，调用方拿到
    /// [`TurnOutcome::messages`] 后自行决定如何合并。
    async fn chat_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        history: &[Message],
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
    ) -> Result<TurnOutcome>;

    /// 流式单轮 prompt（不带工具）。
    async fn stream_prompt(
        &self,
        preamble: &str,
        prompt: &str,
        session_id: Option<&str>,
    ) -> Result<BoxStream<'static, Result<String>>>;

    /// 支持工具的流式 prompt。产出原始 agent 流元素（文本增量、工具调用、工具
    /// 结果），并以最终响应或错误结束。
    async fn stream_with_tools(
        &self,
        preamble: &str,
        prompt: &str,
        history: &[Message],
        tools: ToolRuntime,
        max_turns: usize,
        session_id: Option<&str>,
    ) -> Result<StreamingResult>;
}

// ---------------------------------------------------------------------------
// ProviderRegistry
// ---------------------------------------------------------------------------

/// 已配置模型的注册表：`model.id` → 装箱的 [`ProviderBox`]。
///
/// 查找是**精确匹配且区分大小写**的：键就是 [`ModelConfig::id`] 原样，不做别名
/// 归一化，也不做大小写折叠。因此 `"GPT-4o"` 与 `"gpt-4o"` 是两个不同的键。
/// 未注册的 id 会得到 [`AppError::Provider`]，而不是 `None`。
pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn ProviderBox>>,
    default_model_id: Option<String>,
    /// 人工确认通道；所有 provider 共享同一份。
    approval: Option<Arc<dyn ApprovalGate>>,
}

impl ProviderRegistry {
    /// 用现成的 provider 映射构造注册表，供测试或自定义装配注入替身。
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

    /// 按配置批量创建供应商（不启用人工确认）。
    pub fn new(models: &[ModelConfig]) -> Self {
        Self::new_with_approval(models, None)
    }

    /// 按配置批量创建供应商，并注入共享的人工确认通道。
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

        // 不在构造时推断默认模型：默认模型由系统设置显式提供，
        // 未配置就保持为空，避免悄悄用「列表第一个」顶替。
        Self {
            providers,
            default_model_id: None,
            approval,
        }
    }

    /// 设置兜底默认模型（来自系统设置）；空值等同未设置。
    pub fn set_default_model_id(&mut self, model_id: Option<&str>) {
        self.default_model_id = model_id
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string);
    }

    /// 共享的人工确认通道。
    pub fn approval(&self) -> Option<Arc<dyn ApprovalGate>> {
        self.approval.clone()
    }

    /// 默认模型的 id；没有默认模型时返回空串。
    pub fn default_model_id(&self) -> &str {
        self.default_model_id.as_deref().unwrap_or("")
    }

    /// 按 `model_id` 精确查找供应商；未注册时返回 [`AppError::Provider`]。
    pub fn get(&self, model_id: &str) -> Result<Arc<dyn ProviderBox>> {
        self.providers.get(model_id).cloned().ok_or_else(|| {
            AppError::Provider(format!("Model '{}' not found or not configured", model_id))
        })
    }

    /// 按 `target.id` 惰性构建并缓存供应商；已存在则直接复用。
    ///
    /// 这是解耦后的主入口：模型不再于启动时预注册，而是在实际使用时按
    /// `(provider, model)` 构造一次，之后命中缓存。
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

    /// 用最新一批模型配置重建运行时客户端（provider 缓存变化时调用）。
    ///
    /// 整体替换，避免遗留已删除的模型；模型数量级很小，重建成本可接受。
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

    /// 按 `model_id` 解析供应商；`None` 时回退到默认模型。
    ///
    /// 默认模型也为空（即没有任何可用配置）时报错。
    pub fn resolve(&self, model_id: Option<&str>) -> Result<Arc<dyn ProviderBox>> {
        let mid = model_id.unwrap_or_else(|| self.default_model_id());
        if mid.is_empty() {
            return Err(AppError::Provider("No model configured".into()));
        }
        self.get(mid)
    }

    /// 解析指定模型，失败时告警并回退到默认模型。
    ///
    /// 默认模型也不可用时才返回错误。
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

    /// 列出已注册的模型 id（顺序不保证）。
    pub fn list_models(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }

    /// 注册一个新模型。`enabled == false` 时忽略；创建失败只记 warn。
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

    /// 按 `model_id` 注销模型；不存在时是空操作。
    pub fn remove_model(&mut self, model_id: &str) {
        self.providers.remove(model_id);
    }

    /// `model_id` 是否已注册（精确匹配）。
    pub fn is_registered(&self, model_id: &str) -> bool {
        self.providers.contains_key(model_id)
    }

    /// 与 [`Self::list_models`] 相同，保留旧名字供调用方使用。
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

        // 即便模型标了 `is_default`，注册表也不再自行挑默认；只认系统设置。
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

        // 用户把工具列入确认名单时，工作区信任不得绕过它。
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
        // 权限不足时跳过该测试。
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
    fn max_turns_error_is_recognized() {
        assert!(is_max_turns_error(
            "Rig agent error: reached the max turns limit of 10"
        ));
        assert!(!is_max_turns_error("connection refused"));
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

        // 配置了不存在的模型 id，仍解析到默认模型。
        assert!(registry.resolve_or_default(Some("missing-model")).is_ok());
        assert!(registry.resolve_or_default(None).is_ok());

        // 没有任何可用模型时，默认模型也失败才报错。
        let empty = ProviderRegistry::new(&[]);
        assert!(empty.resolve_or_default(Some("missing-model")).is_err());
    }
}
