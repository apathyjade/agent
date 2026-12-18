//! 意图管理域（tauri 无关实现）。
//!
//! 契约见设计文档 §7。每个写命令自己写 `updated_at`：repository 层不读时钟。
//!
//! 前端从不发送整条数据库记录。`IntentInput` 只携带可编辑字段，且每个字段
//! 都是可选的：**创建时缺省表示用 schema 默认值，更新时缺省表示「保留已
//! 存储的值」**。`id`、`domain_id`、`version` 与时间戳始终由后端持有。

use std::collections::BTreeMap;

use crate::state::AppState;
use agent_core::db::clarification_repo::ClarificationSession;
use agent_core::db::models::{IntentDomainRecord, IntentRecord, ToolPermission};
use agent_core::db::repository::Database;
use agent_core::db::scope_repo::OWNER_INTENT;
use agent_core::error::{AppError, Result};
use agent_features::intent_management::json::{
    parse_intent_array, to_json_array_with_bindings, to_records,
};
use agent_llm::intent::scope::{IntentScopeV1, ScopeMode, SkillScope};

// ── DTO（传输对象） ──

/// 领域的传输形状，逐字段镜像 [`IntentDomainRecord`]。
#[derive(serde::Serialize)]
pub struct IntentDomainInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_active: bool,
    pub source: String,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl From<IntentDomainRecord> for IntentDomainInfo {
    fn from(record: IntentDomainRecord) -> Self {
        Self {
            id: record.id,
            name: record.name,
            description: record.description,
            is_active: record.is_active,
            source: record.source,
            version: record.version,
            created_at: record.created_at,
            updated_at: record.updated_at,
        }
    }
}

/// 意图的传输形状，逐字段镜像 [`IntentRecord`] 的能力包字段。
///
/// `examples` 是真正的数组；`tool_permissions` 是工具 → 三态权限的映射。
/// `skills` / `mcp_servers` 来自 `resource_scopes(owner=intent)`，由 API 层拼装。
#[derive(serde::Serialize)]
pub struct IntentInfo {
    pub id: String,
    pub domain_id: String,
    pub name: String,
    pub description: String,
    pub examples: Vec<String>,
    /// 工具名到三态权限（allow / ask / deny）的映射。
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    /// 意图绑定的已安装 skill id；来自 `resource_scopes(owner=intent)`。
    pub skills: Vec<String>,
    /// 意图绑定的 MCP 服务器名；来自 `resource_scopes(owner=intent)`。
    pub mcp_servers: Vec<String>,
    pub enabled: bool,
    pub version: i64,
    pub prompt_appendix: Option<String>,
    pub default_subagent: Option<String>,
    pub model_override: Option<String>,
    pub max_turns: Option<usize>,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl From<IntentRecord> for IntentInfo {
    fn from(record: IntentRecord) -> Self {
        Self {
            id: record.id,
            domain_id: record.domain_id,
            name: record.name,
            description: record.description,
            examples: record.examples,
            tool_permissions: record.tool_permissions,
            skills: Vec::new(),
            mcp_servers: Vec::new(),
            enabled: record.enabled,
            version: record.version,
            prompt_appendix: record.prompt_appendix,
            default_subagent: record.default_subagent,
            model_override: record.model_override,
            max_turns: record.max_turns,
            sort_order: record.sort_order,
            created_at: record.created_at,
            updated_at: record.updated_at,
        }
    }
}

/// 会话领域绑定的传输形状，由聊天头部的领域选择器渲染。
///
/// 领域行被删除后仍保留 `domain_id`，让前端还能描述已存储的先验。
#[derive(Debug, serde::Serialize)]
pub struct SessionIntentState {
    pub domain_id: Option<String>,
    pub domain_name: Option<String>,
    /// `pinned`（硬绑定领域）或 `none`（未绑定，走普通聊天）。
    pub mode: String,
}

// ── 待答澄清 DTO ──

/// 会话当前待答澄清的传输形状。
#[derive(Debug, serde::Serialize)]
pub struct PendingClarificationInfo {
    pub question: String,
    pub round: u32,
    pub max_rounds: u32,
}

/// 从澄清记录提取待答问题：取 `answers_json` 最后一条的 `question`。
fn pending_clarification_info(session: &ClarificationSession) -> PendingClarificationInfo {
    let question = serde_json::from_str::<Vec<serde_json::Value>>(&session.answers_json)
        .ok()
        .and_then(|entries| {
            entries
                .last()
                .and_then(|entry| entry.get("question"))
                .and_then(|value| value.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    PendingClarificationInfo {
        question,
        round: session.round,
        max_rounds: session.max_rounds,
    }
}

/// 读取会话最近一条仍在澄清中的记录；没有时返回 `None`。
pub async fn get_pending_clarification(
    state: &AppState,
    session_id: String,
) -> Result<Option<PendingClarificationInfo>> {
    let db = state.db.lock().await;
    let pending = db.latest_pending_clarification(&session_id)?;
    Ok(pending.as_ref().map(pending_clarification_info))
}

fn default_true() -> bool {
    true
}

/// 前端提交的可编辑意图字段。
///
/// 每个字段都是可选的：创建时缺省字段取 schema 默认值，更新时缺省字段
/// 保留已存储值。`name` 是唯一在创建时必填、在更新时「存在才校验」的字段。
/// 可选字符串字段发送 `""` 表示清空。
#[derive(serde::Deserialize)]
pub struct IntentInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub examples: Option<Vec<String>>,
    /// 工具名到三态权限的映射；发送 `{}` 表示清空权限表。
    pub tool_permissions: Option<BTreeMap<String, ToolPermission>>,
    /// 意图绑定的已安装 skill id；发送 `[]` 表示清空绑定。
    pub skills: Option<Vec<String>>,
    /// 意图绑定的 MCP 服务器名；发送 `[]` 表示清空。
    pub mcp_servers: Option<Vec<String>>,
    pub enabled: Option<bool>,
    /// 提示词附录；发送 `""` 表示清空。
    pub prompt_appendix: Option<String>,
    /// 默认执行子代理；发送 `""` 表示清空。
    pub default_subagent: Option<String>,
    /// 模型覆盖；发送 `""` 表示清空。
    pub model_override: Option<String>,
    /// 轮数上限；`None` 表示保留已存储值。
    pub max_turns: Option<usize>,
    pub sort_order: Option<i64>,
}

impl IntentInput {
    /// 校验意图的字段。错误消息会点名出问题的字段，而不是让一条坏数据
    /// 写进 SQLite。
    ///
    /// `require_name` 在创建时为 true（无名称的意图非法），在更新时为
    /// false（缺省表示「保留已存储的名称」）。
    fn validate(&self, require_name: bool) -> Result<()> {
        match self.name.as_deref().map(str::trim) {
            Some("") => {
                return Err(AppError::InvalidInput("意图名称不能为空".to_string()));
            }
            None if require_name => {
                return Err(AppError::InvalidInput("意图名称不能为空".to_string()));
            }
            _ => {}
        }

        if matches!(self.max_turns, Some(0)) {
            return Err(AppError::InvalidInput("max_turns 必须大于 0".to_string()));
        }

        Ok(())
    }

    /// 把存在的字段拷贝到已有记录上；缺省字段保留已存储值。
    /// 身份、`version` 与 `created_at` 不动。
    fn apply_to(self, record: &mut IntentRecord) {
        if let Some(name) = self.name {
            record.name = name.trim().to_string();
        }
        if let Some(description) = self.description {
            record.description = description;
        }
        if let Some(examples) = self.examples {
            record.examples = examples;
        }
        if let Some(tool_permissions) = self.tool_permissions {
            record.tool_permissions = tool_permissions;
        }
        if let Some(enabled) = self.enabled {
            record.enabled = enabled;
        }
        if let Some(prompt_appendix) = self.prompt_appendix {
            let trimmed = prompt_appendix.trim();
            record.prompt_appendix = (!trimmed.is_empty()).then(|| trimmed.to_string());
        }
        if let Some(default_subagent) = self.default_subagent {
            let trimmed = default_subagent.trim();
            record.default_subagent = (!trimmed.is_empty()).then(|| trimmed.to_string());
        }
        if let Some(model_override) = self.model_override {
            let trimmed = model_override.trim();
            record.model_override = (!trimmed.is_empty()).then(|| trimmed.to_string());
        }
        if let Some(max_turns) = self.max_turns {
            record.max_turns = Some(max_turns);
        }
        if let Some(sort_order) = self.sort_order {
            record.sort_order = sort_order;
        }
    }

    /// 构造一条新记录：缺省字段回退到 schema 默认值，存在的字段优先。
    fn into_new_record(self, id: String, domain_id: String, timestamp: String) -> IntentRecord {
        let mut record = IntentRecord {
            id,
            domain_id,
            name: String::new(),
            description: String::new(),
            examples: Vec::new(),
            enabled: default_true(),
            version: 1,
            prompt_appendix: None,
            model_override: None,
            max_turns: None,
            tool_permissions: Default::default(),
            default_subagent: None,
            sort_order: 0,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        };
        self.apply_to(&mut record);
        record
    }
}

// ── 辅助函数 ──

/// `wanted` 未被占用时原样返回，否则追加第一个空闲的 ` (n)` 后缀（n 从 2
/// 开始）。尝试 20 次后改用 uuid 后缀，保证返回值永远是可用的唯一领域名。
pub(crate) fn unique_domain_name(existing: &[String], wanted: &str) -> String {
    if !existing.iter().any(|name| name == wanted) {
        return wanted.to_string();
    }

    for suffix in 2..=21 {
        let candidate = format!("{wanted} ({suffix})");
        if !existing.iter().any(|name| name == &candidate) {
            return candidate;
        }
    }

    format!("{wanted} ({})", uuid::Uuid::new_v4())
}

/// 拒绝被其他记录占用的名称。`items` 产出 `(id, name)` 对；
/// `except_id` 用于跳过正在更新的那条记录。
fn ensure_name_available<'a, I>(
    items: I,
    name: &str,
    except_id: Option<&str>,
    message: String,
) -> Result<()>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let taken = items
        .into_iter()
        .any(|(id, existing)| existing == name && except_id != Some(id));
    if taken {
        return Err(AppError::InvalidInput(message));
    }
    Ok(())
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn not_found_domain(id: &str) -> AppError {
    AppError::NotFound(format!("领域不存在: {id}"))
}

fn not_found_intent(id: &str) -> AppError {
    AppError::NotFound(format!("意图不存在: {id}"))
}

fn not_found_session(id: &str) -> AppError {
    AppError::NotFound(format!("会话不存在: {id}"))
}

// ── 会话领域绑定 ──

/// 会话领域绑定的两种模式值。
///
/// 这两个字符串会落库，也会经 IPC 回传前端，**取值不可更改**。`session.rs`
/// 里的路由逻辑同样使用它们，避免各处重复字面量。
pub(crate) use crate::session::{MODE_NONE, MODE_PINNED};

/// 前端请求的绑定模式。`None` 表示「清空领域绑定」，而不是保留先验。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionIntentMode {
    None,
    Pinned,
}

impl SessionIntentMode {
    fn from_domain_id(domain_id: Option<&str>) -> Self {
        match domain_id {
            Some(_) => Self::Pinned,
            None => Self::None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::None => MODE_NONE,
            Self::Pinned => MODE_PINNED,
        }
    }
}

/// 决策所需的已存储状态，全部用普通值表示，便于脱离数据库做单元测试。
#[derive(Debug, Clone, Copy)]
pub(crate) struct SessionIntentFacts<'a> {
    pub session_id: &'a str,
    pub session_exists: bool,
    /// 会话是否已经有消息；首条消息发出后领域锁定。
    pub has_messages: bool,
    /// **请求的**领域行是否存在。
    pub domain_exists: bool,
    /// **请求的**领域中已启用的意图数量。
    pub enabled_intent_count: i64,
}

/// 一次成功变更要持久化的内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SessionIntentDecision<'a> {
    pub mode: SessionIntentMode,
    /// `None` 会清空领域绑定。
    pub domain_id: Option<&'a str>,
}

/// 决定会话领域变更应该写什么。
///
/// - 会话不存在 → `NotFound`；
/// - 会话已有消息 → 领域锁定，任何变更都拒绝；
/// - `pinned` 要求领域存在且至少有一个启用意图，与
///   `set_active_intent_domain` 的不变量一致；
/// - `none` 永远成功，并清空已存储的领域绑定。
pub(crate) fn decide_session_intent_change<'a>(
    facts: SessionIntentFacts<'a>,
    mode: SessionIntentMode,
    requested_domain_id: Option<&'a str>,
) -> Result<SessionIntentDecision<'a>> {
    if !facts.session_exists {
        return Err(not_found_session(facts.session_id));
    }
    if facts.has_messages {
        return Err(AppError::InvalidInput(
            "intent domain is locked after the first message".to_string(),
        ));
    }

    match mode {
        SessionIntentMode::None => Ok(SessionIntentDecision {
            mode,
            domain_id: None,
        }),
        SessionIntentMode::Pinned => {
            let domain_id = requested_domain_id
                .ok_or_else(|| AppError::InvalidInput("pinned 模式必须指定领域".to_string()))?;
            if !facts.domain_exists {
                return Err(not_found_domain(domain_id));
            }
            if facts.enabled_intent_count <= 0 {
                return Err(AppError::InvalidInput(
                    "该领域没有启用的意图，无法设为会话领域".to_string(),
                ));
            }
            Ok(SessionIntentDecision {
                mode,
                domain_id: Some(domain_id),
            })
        }
    }
}

/// 删除领域前的业务保护：内置领域与当前活跃领域都不可删除。
pub(crate) fn ensure_domain_deletable(domain: &IntentDomainRecord) -> Result<()> {
    if domain.source == "builtin" {
        return Err(AppError::InvalidInput("内置领域不可删除".to_string()));
    }
    if domain.is_active {
        return Err(AppError::InvalidInput("不能删除当前活跃领域".to_string()));
    }
    Ok(())
}

/// 把已存储的列投影成传输状态。
///
/// 领域被删除后仍保留 id（选择器还能显示它），但解析不到名称；这不算错误。
fn session_intent_state_from(
    domain_id: Option<&str>,
    domain_name: Option<String>,
    mode: &str,
) -> SessionIntentState {
    SessionIntentState {
        domain_id: domain_id.map(str::to_string),
        domain_name,
        mode: mode.to_string(),
    }
}

fn domain_name_for(db: &Database, domain_id: Option<&str>) -> Result<Option<String>> {
    match domain_id {
        Some(id) => Ok(db.get_intent_domain(id)?.map(|domain| domain.name)),
        None => Ok(None),
    }
}

// ── 领域 ──

/// 列出全部意图领域，按 `sort_order` 排序，含内置领域。
pub async fn list_intent_domains(state: &AppState) -> Result<Vec<IntentDomainInfo>> {
    let db = state.db.lock().await;
    Ok(db
        .list_intent_domains()?
        .into_iter()
        .map(IntentDomainInfo::from)
        .collect())
}

/// 取当前激活的领域；没有激活项时返回 `Ok(None)`。
pub async fn get_active_intent_domain(state: &AppState) -> Result<Option<IntentDomainInfo>> {
    let db = state.db.lock().await;
    Ok(db.get_active_intent_domain()?.map(IntentDomainInfo::from))
}

/// 新建用户领域。新领域**不会**自动激活，`is_active` 恒为 false。
///
/// `name` 会 trim；空名或重名都会被拒绝。
pub async fn create_intent_domain(
    state: &AppState,
    name: String,
    description: String,
) -> Result<IntentDomainInfo> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::InvalidInput("领域名称不能为空".to_string()));
    }

    let timestamp = now();
    let db = state.db.lock().await;
    ensure_name_available(
        db.list_intent_domains()?
            .iter()
            .map(|domain| (domain.id.as_str(), domain.name.as_str())),
        &name,
        None,
        format!("领域名称已存在：{name}"),
    )?;

    let domain = IntentDomainRecord {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        description,
        is_active: false,
        source: "user".to_string(),
        version: 1,
        created_at: timestamp.clone(),
        updated_at: timestamp,
    };
    db.insert_intent_domain(&domain)?;
    Ok(domain.into())
}

/// 修改领域名称与描述。重名检查会跳过领域自身。
pub async fn update_intent_domain(
    state: &AppState,
    id: String,
    name: String,
    description: String,
) -> Result<IntentDomainInfo> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::InvalidInput("领域名称不能为空".to_string()));
    }

    let db = state.db.lock().await;
    let mut domain = db
        .get_intent_domain(&id)?
        .ok_or_else(|| not_found_domain(&id))?;

    ensure_name_available(
        db.list_intent_domains()?
            .iter()
            .map(|domain| (domain.id.as_str(), domain.name.as_str())),
        &name,
        Some(&id),
        format!("领域名称已存在：{name}"),
    )?;

    domain.name = name;
    domain.description = description;
    domain.updated_at = now();
    db.update_intent_domain(&domain)?;
    Ok(domain.into())
}

/// 删除领域及其意图；成功后重建内存索引。
///
/// 内置领域（`source = 'builtin'`）与当前活跃领域不可删除：前者是产品基线，
/// 后者被新会话默认继承。
pub async fn delete_intent_domain(state: &AppState, id: String) -> Result<()> {
    let result = {
        let db = state.db.lock().await;
        match db.get_intent_domain(&id)? {
            Some(domain) => {
                ensure_domain_deletable(&domain)?;
                db.delete_intent_domain(&id)
            }
            None => Err(not_found_domain(&id)),
        }
    };
    result
}

/// 设置全局激活领域（影响新建会话的默认领域继承）。
pub async fn set_active_intent_domain(state: &AppState, id: String) -> Result<()> {
    let db = state.db.lock().await;
    db.set_active_intent_domain(&id)
}

/// 读取会话当前的领域绑定状态，供聊天头部选择器渲染。
pub async fn get_session_intent_state(
    state: &AppState,
    session_id: String,
) -> Result<SessionIntentState> {
    let db = state.db.lock().await;
    let session = db
        .get_session(&session_id)?
        .ok_or_else(|| not_found_session(&session_id))?;
    let domain_name = domain_name_for(&db, session.intent_domain_id.as_deref())?;
    Ok(session_intent_state_from(
        session.intent_domain_id.as_deref(),
        domain_name,
        &session.intent_domain_mode,
    ))
}

/// 设置会话的领域绑定。
///
/// `domain_id` 的语义：
/// - `Some(id)` → `pinned`，要求领域存在且至少有一个启用意图；
/// - `None` → `none`，**清空**已存储的领域绑定，会话退化为普通聊天。
///
/// 返回写入后的绑定状态。
pub async fn set_session_intent_domain(
    state: &AppState,
    session_id: String,
    domain_id: Option<String>,
) -> Result<SessionIntentState> {
    let db = state.db.lock().await;
    let session = db.get_session(&session_id)?;

    let requested_domain_id = domain_id.as_deref();
    let mode = SessionIntentMode::from_domain_id(requested_domain_id);
    let domain_exists = match requested_domain_id {
        Some(id) => db.get_intent_domain(id)?.is_some(),
        None => false,
    };
    let enabled_intent_count = match requested_domain_id {
        Some(id) => db.count_enabled_intents(id)?,
        None => 0,
    };
    let has_messages = !db.get_messages(&session_id)?.is_empty();

    let decision = decide_session_intent_change(
        SessionIntentFacts {
            session_id: &session_id,
            session_exists: session.is_some(),
            has_messages,
            domain_exists,
            enabled_intent_count,
        },
        mode,
        requested_domain_id,
    )?;

    db.set_session_intent_domain(&session_id, decision.domain_id, decision.mode.as_str())?;
    let domain_name = domain_name_for(&db, decision.domain_id)?;
    Ok(session_intent_state_from(
        decision.domain_id,
        domain_name,
        decision.mode.as_str(),
    ))
}

// ── 意图 ──

/// 列出某个领域下的全部意图（含已禁用的），按 `sort_order` 排序。
pub async fn list_intents(state: &AppState, domain_id: String) -> Result<Vec<IntentInfo>> {
    let db = state.db.lock().await;
    Ok(db
        .list_intents(&domain_id)?
        .into_iter()
        .map(|record| info_with_bindings(&db, record))
        .collect())
}

/// 按 id 读取单个意图；不存在时返回 `NotFound`。
pub async fn get_intent(state: &AppState, id: String) -> Result<IntentInfo> {
    let db = state.db.lock().await;
    let intent = db.get_intent(&id)?.ok_or_else(|| not_found_intent(&id))?;
    Ok(info_with_bindings(&db, intent))
}

/// 把意图绑定的技能 / MCP 服务器写进 `resource_scopes(owner=intent)`。
///
/// 只覆盖本次发送的轴：`None` 表示保留已存储值。已存在的 scope 行先读后写，
/// 以免抹掉工具轴等其它字段；技能为空时清掉整个技能轴（回到「不按技能收窄」）。
/// 首次写入时用 `tools_seed`（即 `allowed_tools`）把工具轴一起固化成 `Allow`
/// 精确集合，避免新行以「不限制」覆盖旧列原有的收窄语义。
fn write_intent_bindings(
    db: &Database,
    intent_id: &str,
    tools_seed: &[String],
    skills: Option<&[String]>,
    mcp_servers: Option<&[String]>,
    timestamp: &str,
) -> Result<()> {
    let mut scope = db
        .get_scope(OWNER_INTENT, intent_id)?
        .and_then(|raw| serde_json::from_str::<IntentScopeV1>(&raw).ok())
        .unwrap_or_else(|| {
            if tools_seed.is_empty() {
                IntentScopeV1::default()
            } else {
                IntentScopeV1::allow_exact(tools_seed)
            }
        });

    if let Some(skills) = skills {
        scope.skills = (!skills.is_empty()).then(|| SkillScope {
            mode: ScopeMode::Allow,
            selectors: skills.to_vec(),
        });
    }
    if let Some(servers) = mcp_servers {
        scope.tools.mcp_servers = servers.to_vec();
    }

    db.set_scope(
        OWNER_INTENT,
        intent_id,
        &serde_json::to_string(&scope)?,
        timestamp,
    )
}

/// 从 `resource_scopes` 读回意图绑定；缺失或损坏时返回空绑定，不视为错误。
fn read_intent_bindings(db: &Database, intent_id: &str) -> (Vec<String>, Vec<String>) {
    let Some(raw) = db.get_scope(OWNER_INTENT, intent_id).ok().flatten() else {
        return (Vec::new(), Vec::new());
    };
    let Ok(scope) = serde_json::from_str::<IntentScopeV1>(&raw) else {
        log::warn!("intent scope of '{intent_id}' is unreadable; ignoring bindings");
        return (Vec::new(), Vec::new());
    };

    let skills = scope.skills.map(|axis| axis.selectors).unwrap_or_default();
    (skills, scope.tools.mcp_servers)
}

/// 从记录的三态权限表提取 Allow 工具名，供 resource_scopes 工具轴做初始种子。
fn allow_tools_of(record: &IntentRecord) -> Vec<String> {
    record
        .tool_permissions
        .iter()
        .filter(|(_, permission)| **permission == ToolPermission::Allow)
        .map(|(tool, _)| tool.clone())
        .collect()
}

/// 记录 + 绑定 → 传输对象。
fn info_with_bindings(db: &Database, record: IntentRecord) -> IntentInfo {
    let mut info = IntentInfo::from(record);
    let (skills, mcp_servers) = read_intent_bindings(db, &info.id);
    info.skills = skills;
    info.mcp_servers = mcp_servers;
    info
}

/// 在指定领域下新建意图。
///
/// `intent` 是稀疏输入：缺省字段取 schema 默认值。名称必填且领域内唯一；
/// `fallback_intent` 可以写 id 或名称，落库前统一解析成目标 id。
pub async fn create_intent(
    state: &AppState,
    domain_id: String,
    intent: IntentInput,
) -> Result<IntentInfo> {
    intent.validate(true)?;
    let name = intent
        .name
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_string();
    let bound_skills = intent.skills.clone().unwrap_or_default();
    let bound_servers = intent.mcp_servers.clone().unwrap_or_default();

    let timestamp = now();
    let db = state.db.lock().await;
    if db.get_intent_domain(&domain_id)?.is_none() {
        return Err(not_found_domain(&domain_id));
    }

    let intents = db.list_intents(&domain_id)?;
    ensure_name_available(
        intents
            .iter()
            .map(|existing| (existing.id.as_str(), existing.name.as_str())),
        &name,
        None,
        format!("该领域内已存在名为「{name}」的意图"),
    )?;

    let record = intent.into_new_record(uuid::Uuid::new_v4().to_string(), domain_id, timestamp);
    let allow_tools = allow_tools_of(&record);
    db.insert_intent(&record)?;
    write_intent_bindings(
        &db,
        &record.id,
        &allow_tools,
        Some(&bound_skills),
        Some(&bound_servers),
        &record.created_at,
    )?;
    let info = info_with_bindings(&db, record);
    drop(db);
    Ok(info)
}

/// 更新意图。
///
/// `intent` 是稀疏输入：缺省字段保留已存储值，`Some(None)` 才表示清空
/// `max_iterations`。名称存在时做唯一性校验（跳过自身）。
pub async fn update_intent(
    state: &AppState,
    id: String,
    intent: IntentInput,
) -> Result<IntentInfo> {
    intent.validate(false)?;
    let bound_skills = intent.skills.clone();
    let bound_servers = intent.mcp_servers.clone();

    let db = state.db.lock().await;
    let mut existing = db.get_intent(&id)?.ok_or_else(|| not_found_intent(&id))?;
    let intents = db.list_intents(&existing.domain_id)?;

    if let Some(name) = intent.name.as_deref().map(str::trim) {
        ensure_name_available(
            intents
                .iter()
                .map(|record| (record.id.as_str(), record.name.as_str())),
            name,
            Some(&id),
            format!("该领域内已存在名为「{name}」的意图"),
        )?;
    }

    intent.apply_to(&mut existing);
    existing.updated_at = now();
    let allow_tools = allow_tools_of(&existing);
    db.update_intent(&existing)?;
    // `apply_to` 消耗输入，绑定轴要在它之前取走。
    write_intent_bindings(
        &db,
        &id,
        &allow_tools,
        bound_skills.as_deref(),
        bound_servers.as_deref(),
        &existing.updated_at,
    )?;

    let updated = db.get_intent(&id)?.ok_or_else(|| not_found_intent(&id))?;
    let info = info_with_bindings(&db, updated);
    drop(db);
    Ok(info)
}

/// 删除意图；成功后重建内存索引。
pub async fn delete_intent(state: &AppState, id: String) -> Result<()> {
    let result = {
        let db = state.db.lock().await;
        db.delete_intent(&id)
    };
    result
}

/// 启用或禁用单个意图；禁用后它不参与路由召回。
pub async fn set_intent_enabled(state: &AppState, id: String, enabled: bool) -> Result<()> {
    let timestamp = now();
    let db = state.db.lock().await;
    let result = db.set_intent_enabled(&id, enabled, &timestamp);
    drop(db);
    result
}

// ── 导入 / 导出 ──

/// 从 JSON 导入一个意图领域。
///
/// `json` 是意图数组；`name` 是期望的领域名，重名时自动追加 ` (n)` 后缀。
/// 领域与意图在同一个事务里写入，导入内容不含启用意图时整批拒绝。
pub async fn import_intent_domain(
    state: &AppState,
    json: String,
    name: String,
) -> Result<IntentDomainInfo> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::InvalidInput("领域名称不能为空".to_string()));
    }

    let inputs = parse_intent_array(&json)?;
    let timestamp = now();
    let domain_id = uuid::Uuid::new_v4().to_string();
    let intents = to_records(&domain_id, &inputs, &timestamp)?;

    // 在碰数据库之前就拒绝：一个导入进来却无法激活的领域，比没有导入更糟。
    if !intents.iter().any(|intent| intent.enabled) {
        return Err(AppError::InvalidInput(
            "导入内容没有启用的意图，无法导入".to_string(),
        ));
    }

    let db = state.db.lock().await;
    let existing: Vec<String> = db
        .list_intent_domains()?
        .into_iter()
        .map(|domain| domain.name)
        .collect();

    let domain = IntentDomainRecord {
        id: domain_id,
        name: unique_domain_name(&existing, &name),
        description: String::new(),
        is_active: false,
        source: "user".to_string(),
        version: 1,
        created_at: timestamp.clone(),
        updated_at: timestamp,
    };
    db.insert_intent_domain_atomic(&domain, &intents)?;
    // 导入后按条目顺序恢复 skills / MCP 绑定（resource_scopes, owner=intent）。
    for (record, input) in intents.iter().zip(inputs.iter()) {
        if input.skills.is_empty() && input.mcp_servers.is_empty() {
            continue;
        }
        let allow_tools = allow_tools_of(record);
        write_intent_bindings(
            &db,
            &record.id,
            &allow_tools,
            Some(&input.skills),
            Some(&input.mcp_servers),
            &record.created_at,
        )?;
    }
    drop(db);
    Ok(domain.into())
}

/// 把一个领域及其意图导出为 JSON 数组字符串（不含领域元数据），
/// 并附带每条意图的 skills / MCP 绑定。
pub async fn export_intent_domain(state: &AppState, domain_id: String) -> Result<String> {
    let db = state.db.lock().await;
    if db.get_intent_domain(&domain_id)?.is_none() {
        return Err(not_found_domain(&domain_id));
    }
    let intents = db.list_intents(&domain_id)?;
    let bindings: Vec<(Vec<String>, Vec<String>)> = intents
        .iter()
        .map(|record| read_intent_bindings(&db, &record.id))
        .collect();
    to_json_array_with_bindings(&intents, &bindings)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_TS: &str = "2026-11-04T00:00:00Z";

    fn mk_record() -> IntentRecord {
        IntentRecord {
            id: "intent-a".to_string(),
            domain_id: "domain-a".to_string(),
            name: "意图甲".to_string(),
            description: "旧描述".to_string(),
            examples: vec!["旧示例".to_string()],
            enabled: false,
            version: 1,
            prompt_appendix: None,
            model_override: None,
            max_turns: Some(7),
            tool_permissions: [
                (
                    "read_file".to_string(),
                    agent_core::db::models::ToolPermission::Allow,
                ),
            ]
            .into_iter()
            .collect(),
            default_subagent: None,
            sort_order: 42,
            created_at: TEST_TS.to_string(),
            updated_at: TEST_TS.to_string(),
        }
    }

    fn blank_input() -> IntentInput {
        IntentInput {
            name: None,
            description: None,
            examples: None,
            tool_permissions: None,
            skills: None,
            mcp_servers: None,
            enabled: None,
            prompt_appendix: None,
            default_subagent: None,
            model_override: None,
            max_turns: None,
            sort_order: None,
        }
    }

    #[test]
    fn zero_max_turns_is_rejected() {
        assert!(IntentInput {
            max_turns: Some(0),
            ..blank_input()
        }
        .validate(false)
        .is_err());

        assert!(IntentInput {
            max_turns: Some(3),
            ..blank_input()
        }
        .validate(false)
        .is_ok());
    }

    #[test]
    fn unique_name_returns_base_when_free() {
        let existing = vec!["程序开发".to_string(), "写作".to_string()];
        assert_eq!(unique_domain_name(&existing, "翻译"), "翻译");
    }

    #[test]
    fn unique_name_appends_suffix() {
        let existing = vec!["导入领域".to_string(), "导入领域 (2)".to_string()];
        assert_eq!(unique_domain_name(&existing, "导入领域"), "导入领域 (3)");
    }

    #[test]
    fn unique_name_falls_back_to_a_real_uuid() {
        let mut existing = vec!["领域".to_string()];
        for n in 2..=21 {
            existing.push(format!("领域 ({n})"));
        }

        let name = unique_domain_name(&existing, "领域");
        assert!(!existing.contains(&name), "兜底名称不得与已有名称重复");

        let suffix = name
            .strip_prefix("领域 (")
            .and_then(|rest| rest.strip_suffix(')'))
            .expect("兜底名称必须保留「名称 (后缀)」形状");
        assert!(
            uuid::Uuid::parse_str(suffix).is_ok(),
            "兜底后缀必须是合法 uuid，实际：{suffix}"
        );
    }

    #[test]
    fn sparse_update_keeps_absent_fields() {
        let mut record = mk_record();
        let input = IntentInput {
            name: Some("新名字".to_string()),
            ..blank_input()
        };

        input.apply_to(&mut record);

        assert_eq!(record.name, "新名字");
        assert!(!record.enabled, "未提供 enabled 时不得重新启用");
        assert_eq!(
            record.description, "旧描述",
            "未提供 description 时不得清空"
        );
        assert_eq!(record.examples, vec!["旧示例".to_string()]);
        assert_eq!(record.max_turns, Some(7));
        assert_eq!(record.sort_order, 42);
    }

    #[test]
    fn create_fills_absent_fields_with_schema_defaults() {
        let input = IntentInput {
            name: Some("新意图".to_string()),
            ..blank_input()
        };

        let record = input.into_new_record(
            "new-id".to_string(),
            "domain-a".to_string(),
            TEST_TS.to_string(),
        );

        assert_eq!(record.name, "新意图");
        assert!(record.enabled);
        assert_eq!(record.version, 1);
        assert_eq!(record.sort_order, 0);
        assert!(record.max_turns.is_none());
        assert!(record.description.is_empty());
        assert!(record.examples.is_empty());
    }

    #[test]
    fn capability_fields_only_touch_the_record_when_present() {
        let mut record = mk_record();
        record.model_override = Some("old-model".to_string());
        record.max_turns = Some(2);

        // 缺省字段保留已存储值。
        let untouched: IntentInput = serde_json::from_str("{}").unwrap();
        untouched.apply_to(&mut record);
        assert_eq!(record.model_override.as_deref(), Some("old-model"));
        assert_eq!(record.max_turns, Some(2));

        // 显式值覆盖；空串清空可选字符串字段。
        let patch: IntentInput =
            serde_json::from_str(r#"{"model_override": "new-model", "max_turns": 5}"#).unwrap();
        patch.apply_to(&mut record);
        assert_eq!(record.model_override.as_deref(), Some("new-model"));
        assert_eq!(record.max_turns, Some(5));

        let clear: IntentInput = serde_json::from_str(r#"{"model_override": ""}"#).unwrap();
        clear.apply_to(&mut record);
        assert!(record.model_override.is_none());
    }

    #[test]
    fn tri_state_tool_permissions_and_default_subagent_round_trip() {
        let input: IntentInput = serde_json::from_str(
            r#"{
                "name": "评审",
                "tool_permissions": {
                    "read_file": "allow",
                    "shell": "ask",
                    "write_file": "deny"
                },
                "default_subagent": "reviewer"
            }"#,
        )
        .unwrap();

        let record = input.into_new_record(
            "new-id".to_string(),
            "domain-a".to_string(),
            TEST_TS.to_string(),
        );
        assert_eq!(record.default_subagent.as_deref(), Some("reviewer"));
        assert_eq!(
            record.tool_permissions,
            BTreeMap::from([
                ("read_file".to_string(), ToolPermission::Allow),
                ("shell".to_string(), ToolPermission::Ask),
                ("write_file".to_string(), ToolPermission::Deny),
            ])
        );

        let info = IntentInfo::from(record);
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["tool_permissions"]["read_file"], "allow");
        assert_eq!(json["tool_permissions"]["shell"], "ask");
        assert_eq!(json["tool_permissions"]["write_file"], "deny");
        assert_eq!(json["default_subagent"], "reviewer");
        assert!(json.get("allowed_tools").is_none(), "旧字段必须移除");
    }

    #[test]
    fn duplicate_name_check_skips_the_record_being_updated() {
        let record = mk_record();
        let items = [(record.id.as_str(), record.name.as_str())];

        assert!(
            ensure_name_available(items, "意图甲", Some("intent-a"), "重复".to_string()).is_ok()
        );
        assert!(ensure_name_available(items, "意图甲", None, "重复".to_string()).is_err());
    }

    // ── 会话领域绑定 ──

    fn facts(session_exists: bool) -> SessionIntentFacts<'static> {
        SessionIntentFacts {
            session_id: "session-a",
            session_exists,
            has_messages: false,
            domain_exists: true,
            enabled_intent_count: 2,
        }
    }

    #[test]
    fn change_is_rejected_after_the_first_message() {
        let mut facts = facts(true);
        facts.has_messages = true;

        let err =
            decide_session_intent_change(facts, SessionIntentMode::Pinned, Some("domain-b"))
                .unwrap_err();
        assert!(
            matches!(&err, AppError::InvalidInput(message) if message.contains("locked after the first message")),
            "首条消息后必须拒绝变更：{err:?}"
        );
    }

    #[test]
    fn missing_session_is_rejected_as_not_found() {
        let mut facts = facts(false);
        facts.domain_exists = false;
        facts.enabled_intent_count = 0;

        let err = decide_session_intent_change(facts, SessionIntentMode::None, None).unwrap_err();
        match err {
            AppError::NotFound(message) => {
                assert!(message.contains("session-a"), "错误必须点名会话：{message}");
            }
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn none_mode_clears_the_stored_binding() {
        let decision =
            decide_session_intent_change(facts(true), SessionIntentMode::None, None).unwrap();

        assert_eq!(decision.mode, SessionIntentMode::None);
        assert_eq!(decision.domain_id, None, "无领域模式必须清空绑定");
    }

    #[test]
    fn pinned_accepts_a_domain_with_enabled_intents() {
        let decision =
            decide_session_intent_change(facts(true), SessionIntentMode::Pinned, Some("domain-b"))
                .unwrap();

        assert_eq!(decision.mode, SessionIntentMode::Pinned);
        assert_eq!(
            decision.domain_id,
            Some("domain-b"),
            "pinned 必须写入用户选择的领域"
        );
    }

    #[test]
    fn pinned_unknown_domain_is_rejected_as_not_found() {
        let mut facts = facts(true);
        facts.domain_exists = false;

        let err =
            decide_session_intent_change(facts, SessionIntentMode::Pinned, Some("ghost-domain"))
                .unwrap_err();
        match err {
            AppError::NotFound(message) => {
                assert!(
                    message.contains("ghost-domain"),
                    "错误必须点名领域：{message}"
                );
            }
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn pinned_domain_without_enabled_intents_is_rejected() {
        let mut facts = facts(true);
        facts.enabled_intent_count = 0;

        let err =
            decide_session_intent_change(facts, SessionIntentMode::Pinned, Some("domain-empty"))
                .unwrap_err();
        match err {
            AppError::InvalidInput(message) => {
                assert!(message.contains("启用"), "错误必须说明原因：{message}");
            }
            other => panic!("expected InvalidInput, got {other:?}"),
        }
    }

    #[test]
    fn pinned_without_a_domain_id_is_rejected() {
        let err =
            decide_session_intent_change(facts(true), SessionIntentMode::Pinned, None).unwrap_err();

        assert!(
            matches!(err, AppError::InvalidInput(_)),
            "pinned 缺领域必须是校验错误，实际：{err:?}"
        );
    }

    fn domain_record(source: &str, is_active: bool) -> IntentDomainRecord {
        IntentDomainRecord {
            id: "domain-a".to_string(),
            name: "领域 A".to_string(),
            description: String::new(),
            is_active,
            source: source.to_string(),
            version: 1,
            created_at: "2026-11-05T00:00:00Z".to_string(),
            updated_at: "2026-11-05T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn builtin_domain_cannot_be_deleted() {
        let err = ensure_domain_deletable(&domain_record("builtin", false)).unwrap_err();
        assert!(
            matches!(err, AppError::InvalidInput(_)),
            "内置领域必须拒绝删除，实际：{err:?}"
        );
    }

    #[test]
    fn active_domain_cannot_be_deleted() {
        let err = ensure_domain_deletable(&domain_record("user", true)).unwrap_err();
        assert!(
            matches!(err, AppError::InvalidInput(_)),
            "活跃领域必须拒绝删除，实际：{err:?}"
        );
    }

    #[test]
    fn plain_user_domain_can_be_deleted() {
        assert!(ensure_domain_deletable(&domain_record("user", false)).is_ok());
    }

    #[test]
    fn state_serializes_snake_case_and_tolerates_a_deleted_domain() {
        let state = session_intent_state_from(Some("domain-a"), None, MODE_NONE);
        let json = serde_json::to_value(&state).unwrap();

        assert_eq!(json["domain_id"], "domain-a", "已删除领域仍要回传 id");
        assert!(
            json["domain_name"].is_null(),
            "已删除领域没有名称，且不得报错"
        );
        assert_eq!(json["mode"], "none");
        assert!(json.get("domainName").is_none(), "DTO 必须是 snake_case");
    }

    // ── 待答澄清 ──

    #[test]
    fn pending_clarification_extracts_latest_question() {
        let session = ClarificationSession {
            id: "c1".to_string(),
            session_id: "s1".to_string(),
            turn_id: "t1".to_string(),
            original_content: "改路由".to_string(),
            phase: "clarifying".to_string(),
            round: 2,
            max_rounds: 5,
            candidates_json: "[]".to_string(),
            answers_json: serde_json::json!([
                { "question": "第一问", "answer": "答一" },
                { "question": "第二问", "answer": "" }
            ])
            .to_string(),
            resolved_json: None,
            created_at: TEST_TS.to_string(),
            updated_at: TEST_TS.to_string(),
        };

        let info = pending_clarification_info(&session);
        assert_eq!(info.question, "第二问");
        assert_eq!(info.round, 2);
        assert_eq!(info.max_rounds, 5);
    }

    // ── 意图绑定（resource_scopes, owner=intent） ──

    fn bound_state(dir: &std::path::Path) -> std::sync::Arc<AppState> {
        let paths = crate::state::Paths {
            data_dir: dir.join("data"),
            config_dir: dir.join("config"),
            resource_dir: dir.join("resource"),
        };
        AppState::new_shared(
            std::sync::Arc::new(agent_core::events::RecordingSink::default()),
            paths,
        )
        .expect("AppState should build")
    }

    fn bound_input(skills: Option<Vec<String>>, mcp: Option<Vec<String>>) -> IntentInput {
        IntentInput {
            name: Some("评审".to_string()),
            tool_permissions: Some(BTreeMap::from([(
                "read_file".to_string(),
                ToolPermission::Allow,
            )])),
            skills,
            mcp_servers: mcp,
            ..blank_input()
        }
    }

    #[tokio::test]
    async fn intent_bindings_round_trip_through_resource_scopes() {
        let dir = tempfile::tempdir().unwrap();
        let state = bound_state(dir.path());
        let domain = create_intent_domain(&state, "绑定域".to_string(), String::new())
            .await
            .unwrap();

        let created = create_intent(
            &state,
            domain.id.clone(),
            bound_input(
                Some(vec!["review".to_string()]),
                Some(vec!["linear".to_string()]),
            ),
        )
        .await
        .unwrap();

        assert_eq!(created.skills, vec!["review".to_string()]);
        assert_eq!(created.mcp_servers, vec!["linear".to_string()]);

        let listed = list_intents(&state, domain.id.clone()).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].skills, vec!["review".to_string()]);
        assert_eq!(listed[0].mcp_servers, vec!["linear".to_string()]);

        let fetched = get_intent(&state, created.id.clone()).await.unwrap();
        assert_eq!(fetched.mcp_servers, vec!["linear".to_string()]);

        // 新行必须把旧工具列固化成 Allow 精确集合，避免日后读 scope 时放宽。
        let raw = {
            let db = state.db.lock().await;
            db.get_scope(OWNER_INTENT, &created.id)
                .unwrap()
                .expect("scope row")
        };
        let scope: IntentScopeV1 = serde_json::from_str(&raw).unwrap();
        assert_eq!(scope.tools.mode, ScopeMode::Allow);
        assert_eq!(scope.tools.selectors, vec!["read_file".to_string()]);
    }

    #[tokio::test]
    async fn update_clears_only_the_axis_that_was_sent() {
        let dir = tempfile::tempdir().unwrap();
        let state = bound_state(dir.path());
        let domain = create_intent_domain(&state, "绑定域".to_string(), String::new())
            .await
            .unwrap();
        let created = create_intent(
            &state,
            domain.id.clone(),
            bound_input(
                Some(vec!["review".to_string()]),
                Some(vec!["linear".to_string()]),
            ),
        )
        .await
        .unwrap();

        let updated = update_intent(
            &state,
            created.id.clone(),
            IntentInput {
                skills: Some(Vec::new()),
                ..blank_input()
            },
        )
        .await
        .unwrap();

        assert!(updated.skills.is_empty(), "发送空数组表示清空技能");
        assert_eq!(
            updated.mcp_servers,
            vec!["linear".to_string()],
            "未发送的轴必须保留"
        );
    }

    #[tokio::test]
    async fn legacy_intent_without_scope_row_reads_empty_bindings() {
        let dir = tempfile::tempdir().unwrap();
        let state = bound_state(dir.path());
        let domain = create_intent_domain(&state, "旧库".to_string(), String::new())
            .await
            .unwrap();
        let record = IntentRecord {
            id: "legacy-intent".to_string(),
            domain_id: domain.id.clone(),
            ..mk_record()
        };
        {
            let db = state.db.lock().await;
            db.insert_intent(&record).unwrap();
        }

        let listed = list_intents(&state, domain.id.clone()).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].skills.is_empty(), "无 scope 行时技能为空");
        assert!(listed[0].mcp_servers.is_empty(), "无 scope 行时 MCP 为空");
    }

    #[tokio::test]
    async fn export_then_import_preserves_bindings() {
        let dir = tempfile::tempdir().unwrap();
        let state = bound_state(dir.path());
        let domain = create_intent_domain(&state, "导出域".to_string(), String::new())
            .await
            .unwrap();
        let created = create_intent(
            &state,
            domain.id.clone(),
            bound_input(
                Some(vec!["review".to_string()]),
                Some(vec!["linear".to_string()]),
            ),
        )
        .await
        .unwrap();

        let json = export_intent_domain(&state, domain.id.clone()).await.unwrap();
        let imported = import_intent_domain(&state, json, "导入域".to_string())
            .await
            .unwrap();
        let listed = list_intents(&state, imported.id.clone()).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].skills, vec!["review".to_string()]);
        assert_eq!(listed[0].mcp_servers, vec!["linear".to_string()]);
        assert_eq!(
            listed[0].tool_permissions, created.tool_permissions,
            "三态权限必须无损往返"
        );
    }

    #[tokio::test]
    async fn deleting_intent_and_domain_cascades_resource_scopes() {
        let dir = tempfile::tempdir().unwrap();
        let state = bound_state(dir.path());
        let domain = create_intent_domain(&state, "删除域".to_string(), String::new())
            .await
            .unwrap();
        let first = create_intent(
            &state,
            domain.id.clone(),
            bound_input(Some(vec!["review".to_string()]), None),
        )
        .await
        .unwrap();
        let second = create_intent(
            &state,
            domain.id.clone(),
            IntentInput {
                name: Some("第二个".to_string()),
                skills: Some(vec!["other".to_string()]),
                ..blank_input()
            },
        )
        .await
        .unwrap();

        delete_intent(&state, first.id.clone()).await.unwrap();
        {
            let db = state.db.lock().await;
            assert!(
                db.get_scope(OWNER_INTENT, &first.id).unwrap().is_none(),
                "删除意图后不得留下 resource_scopes 孤儿行"
            );
        }

        delete_intent_domain(&state, domain.id.clone()).await.unwrap();
        {
            let db = state.db.lock().await;
            assert!(
                db.get_scope(OWNER_INTENT, &second.id).unwrap().is_none(),
                "删除领域后不得留下意图的 resource_scopes 孤儿行"
            );
        }
    }
}
